use std::path::{Path, PathBuf};

use editor::{
    Editor, Home, Packs, PartId, Saved, Settings, Shelf, Shelves, Store, StoreError, file_content, read_stl,
    shortcut_target,
};
use ldraw::{Document, FileKey, Kind, Layer, Palette};

use crate::disk::{Disk, PACKS, Place};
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
        let place = |name: &str| request.option(name).map(PathBuf::from);
        let mut desk = Self { editor, settings, shelves: Shelves::default(), project: place("project") };
        let library = place("library").or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
        for (layer, folder) in [(Layer::Official, library), (Layer::Unofficial, place("unofficial"))] {
            let Some(disk) = folder.map(Disk::new) else { continue };
            let Ok(list) = disk.read(PACKS).await else {
                desk.put(layer, Place::Disk(disk), layer == Layer::Unofficial).await?;
                continue;
            };
            // A folder with packs may have both libraries.
            let list: Vec<Shelf> = serde_json::from_slice(&list).map_err(|_| StoreError::Damaged(PACKS.into()))?;
            for (layer, packs) in Packs::all(disk, list).await? {
                desk.put(layer, Place::Packs(packs), false).await?;
            }
        }
        if let Some(project) = desk.project.clone() {
            desk.put(Layer::Project, Place::Disk(Disk::new(project)), true).await?;
            let parts = desk.shelves.unread(desk.editor.library(), Layer::Project).await;
            desk.editor.update_library(|library| library.complete(parts));
        }
        let colours = desk.shelves.read(&FileKey::new(Layer::Official, "ldconfig.ldr")).await;
        if let Ok(colours) = colours {
            desk.editor.set_palette(Palette::read(&String::from_utf8_lossy(&colours)));
        }
        Ok(desk)
    }

    async fn put(&mut self, layer: Layer, place: Place, is_writable: bool) -> Result<(), StoreError> {
        let news = self.shelves.append(&Shelves::with(layer, place, is_writable).await?);
        self.editor.note_news(&news);
        Ok(())
    }

    /// Opens a part with everything it needs. A shortcut leads to its file, and an STL file becomes a new part.
    pub async fn open(&mut self, path: &Path) -> Result<PartId, Failure> {
        let mut path = path.to_owned();
        if has_ending(&path, "lnk") {
            let target = shortcut_target(&std::fs::read(&path)?).ok_or("The shortcut leads nowhere")?;
            path.set_file_name(target.replace('\\', "/"));
        }
        let home = match self.project.as_deref().and_then(|project| inside(project, &path)) {
            Some(path) => Home { layer: Layer::Project, path },
            None => {
                let (folder, name) = split(&path)?;
                self.put(Layer::Beside, Place::Disk(Disk::flat(folder)), true).await?;
                Home { layer: Layer::Beside, path: name }
            }
        };
        let content = self.shelves.read(&home.key()).await?;
        let part = if has_ending(&path, "stl") {
            let name = Path::new(home.name()).with_extension("dat").to_string_lossy().into_owned();
            let imported = read_stl(&content, &name, &self.editor.author);
            if imported.facets == 0 {
                return Err(format!("There is no surface in {}", path.display()).into());
            }
            let is_beside = home.layer == Layer::Beside;
            let home = if is_beside { Home { path: name, ..home } } else { Home::new(home.layer, Kind::Part, &name) };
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
            self.shelves.writable(saving.home.layer).ok_or("Name the folder of the project: --project FOLDER")?;
            if let Saved::Changed(home, _) = self.shelves.save(&saving).await? {
                return Err(format!("There is another {} already", home.path).into());
            }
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

fn has_ending(path: &Path, ending: &str) -> bool {
    path.extension().is_some_and(|known| known.eq_ignore_ascii_case(ending))
}

/// The folder and the name of a file.
fn split(path: &Path) -> Result<(&Path, String), Failure> {
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Ok((folder, path.file_name().ok_or("Name a file")?.to_string_lossy().into_owned()))
}

/// Writes a file anywhere, whole or not at all.
pub async fn write(path: &Path, content: &[u8]) -> Result<(), Failure> {
    let (folder, name) = split(path)?;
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
