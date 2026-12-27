use std::path::{Path, PathBuf};
use std::rc::Rc;

use editor::{
    Editor, Home, News, PartId, Saved, Settings, Shelves, Store, StoreError, file_content, read_stl, shortcut_target,
};
use ldraw::{Document, FileKey, Kind, Layer, Palette};

use crate::disk::{Disk, Place};
use crate::{Failure, Request};

/// An editor and the files it works with.
pub struct Desk {
    pub editor: Editor,
    pub settings: Settings,
    pub shelves: Shelves<Place>,
    pub project: Option<PathBuf>,
}

impl Desk {
    /// Finds out which files there are.
    pub async fn new(request: &Request<'_>) -> Result<Self, Failure> {
        let settings = read_settings(&request.settings()?)?;
        let mut editor = Editor::new();
        editor.author = settings.author.clone();
        let project = request.option("project").map(PathBuf::from);
        let mut desk = Self { editor, settings, shelves: Shelves::default(), project };
        let library = request.option("library").map(PathBuf::from);
        let library = library.or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
        let unofficial = request.option("unofficial").map(PathBuf::from);
        for (layer, folder) in [(Layer::Official, library), (Layer::Unofficial, unofficial)] {
            let Some(folder) = folder else { continue };
            for (own, place) in Place::all(&folder).await? {
                // A folder with packs may have both libraries.
                desk.put(own.unwrap_or(layer), place, layer == Layer::Unofficial && own.is_none()).await?;
            }
        }
        if let Some(project) = &desk.project.clone() {
            desk.put(Layer::Project, Place::Disk(Disk::new(project)), true).await?;
            let files: Vec<FileKey> = desk.editor.library().files().cloned().collect();
            let files = files.into_iter().filter(|file| file.layer == Layer::Project && file.path.ends_with(".dat"));
            let documents = desk.shelves.documents(files).await;
            desk.editor.update_library(|library| library.complete(documents));
        }
        let colours = desk.shelves.read(&FileKey::new(Layer::Official, "ldconfig.ldr")).await;
        if let Ok(colours) = colours {
            desk.editor.set_palette(Palette::read(&String::from_utf8_lossy(&colours)));
        }
        Ok(desk)
    }

    async fn put(&mut self, layer: Layer, place: Place, is_writable: bool) -> Result<(), StoreError> {
        let files = place.list().await?;
        if let Place::Packs(packs) = &place {
            let known = packs.pack().files().iter();
            let known = known.map(|file| (FileKey::new(layer, &file.path), file.title.clone()));
            self.editor.update_library(|library| known.for_each(|(file, title)| library.list_titled(file, title)));
        }
        let news = self.shelves.put(layer, &Rc::new(place), is_writable, files);
        self.note(&news);
        Ok(())
    }

    fn note(&mut self, news: &News) {
        self.editor.update_library(|library| news.new.iter().for_each(|file| library.list(file.clone())));
    }

    /// Opens a part with everything it needs. A shortcut leads to its file, and an STL file becomes a new part.
    pub async fn open(&mut self, path: &Path) -> Result<PartId, Failure> {
        let ending = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ending == "lnk" {
            let target = shortcut_target(&std::fs::read(path)?).ok_or("The shortcut leads nowhere")?;
            return Box::pin(self.open(Path::new(&target))).await;
        }
        let known = self.project.as_deref().and_then(|project| inside(project, path));
        let home = match known {
            Some(path) => Home { layer: Layer::Project, path },
            None => {
                let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
                let disk = Disk::new(folder);
                let files = disk.top()?;
                let news = self.shelves.put(Layer::Beside, &Rc::new(Place::Disk(disk)), true, files);
                self.note(&news);
                let name = path.file_name().ok_or("Name a part file")?.to_string_lossy();
                Home { layer: Layer::Beside, path: name.into_owned() }
            }
        };
        let content = self.shelves.read(&home.key()).await?;
        let part = if ending == "stl" {
            let name = Path::new(&home.path).with_extension("dat").to_string_lossy().into_owned();
            let imported = read_stl(&content, &name, &self.editor.author);
            if imported.facets == 0 {
                return Err(format!("There is no surface in {}", path.display()).into());
            }
            let home = if home.layer == Layer::Project {
                Home::new(Layer::Project, Kind::Part, &name)
            } else {
                Home { path: name, ..home }
            };
            self.editor.create(home, imported.document)?
        } else {
            self.editor.open_at(home, Document::read(&content))
        };
        self.load().await;
        Ok(part)
    }

    /// Gets all files that the shown part needs.
    pub async fn load(&mut self) {
        let Some(document) = self.editor.part().map(|part| part.document().clone()) else { return };
        let library = self.editor.library();
        let loaded = self.shelves.load(library, library.wanted_by(&document)).await;
        self.editor.update_library(|library| library.complete(loaded));
    }

    /// Writes every changed part to its file, or the shown one to `out`. Gives the paths.
    pub async fn save(&mut self, out: Option<&Path>) -> Result<Vec<String>, Failure> {
        let shown = self.editor.part().map(|part| part.id());
        let mut written = Vec::new();
        if let (Some(out), Some(part)) = (out, self.editor.part()) {
            write(out, &file_content(part.document())).await?;
            written.push(out.display().to_string());
        }
        let changed: Vec<PartId> =
            self.editor.parts().iter().filter(|part| part.is_changed()).map(|part| part.id()).collect();
        for part in changed.into_iter().filter(|part| out.is_none() || Some(*part) != shown) {
            let Some(saving) = self.editor.saving(part) else { continue };
            let to =
                self.shelves.writable(saving.home.layer).ok_or("Name the folder of the project: --project FOLDER")?;
            if let Saved::Changed(_) = saving.run(&*to, Some(&*to)).await? {
                return Err(format!("There is another {} already", saving.home.path).into());
            }
            if let Some(old) = &saving.old {
                self.shelves.note_removed(old);
            }
            self.shelves.note_written(&saving.home);
            self.editor.note_written(&saving);
            written.push(saving.home.path);
        }
        Ok(written)
    }
}

/// The path of a file as seen from a folder, if it is in there.
fn inside(folder: &Path, path: &Path) -> Option<String> {
    let direct = folder.join(path);
    let path = if path.is_relative() && direct.is_file() { direct } else { path.to_owned() };
    let (folder, path) = (folder.canonicalize().ok()?, path.canonicalize().ok()?);
    Some(path.strip_prefix(folder).ok()?.to_string_lossy().replace('\\', "/"))
}

/// Writes a file anywhere, whole or not at all.
pub async fn write(path: &Path, content: &[u8]) -> Result<(), Failure> {
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().ok_or("Name a file")?.to_string_lossy();
    Ok(Disk::new(folder).write(&name, content).await?)
}

/// The stored settings, or the usual ones if there are none.
pub fn read_settings(path: &Path) -> Result<Settings, Failure> {
    match std::fs::read(path) {
        Ok(bytes) => Settings::read(&bytes).ok_or_else(|| format!("{} holds no settings", path.display()).into()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(error) => Err(error.into()),
    }
}
