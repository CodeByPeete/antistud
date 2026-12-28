use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use editor::{Editor, Store};
use ldraw::{Document, FileKey, Layer, Palette};

use crate::disk::Disk;
use crate::{Failure, Request};

/// An editor with the files that parts on the disk can use: the library, and what is beside each part.
pub struct Desk {
    pub editor: Editor,
    library: Disk,
    root: PathBuf,
    /// The folder that parts are opened from.
    folder: Option<PathBuf>,
    beside: Disk,
    /// The spelling of every known file on the disk.
    paths: HashMap<FileKey, String>,
}

impl Desk {
    pub async fn new(request: &Request<'_>) -> Result<Self, Failure> {
        let folder = request.option("library").map(PathBuf::from);
        let folder = folder.or_else(|| std::env::var_os("LDRAWDIR").map(Into::into));
        let root = folder.ok_or("Say where the library is: --library FOLDER")?;
        let library = Disk::new(&root);
        let mut editor = Editor::new();
        editor.today = today;
        editor.set_palette(Palette::read(&String::from_utf8_lossy(&library.read("LDConfig.ldr").await?)));
        let files = library.list().await?;
        let mut desk = Self { editor, library, root, folder: None, beside: Disk::new("."), paths: HashMap::new() };
        desk.list(Layer::Official, files);
        Ok(desk)
    }

    fn list(&mut self, layer: Layer, files: Vec<String>) {
        self.paths.retain(|file, _| file.layer != layer);
        let is_used = |path: &String| [".dat", ".png"].iter().any(|end| path.to_ascii_lowercase().ends_with(end));
        self.paths.extend(files.into_iter().filter(is_used).map(|path| (FileKey::new(layer, &path), path)));
        let own = self.paths.keys().filter(|file| file.layer == layer);
        self.editor.update_library(|known| {
            known.clear(layer);
            own.for_each(|file| known.list(file.clone()));
        });
    }

    /// Opens a part with all files it needs. It can use those in its folder, and one of the library can't be changed.
    pub async fn open(&mut self, path: &Path) -> Result<(), Failure> {
        let (folder, name) = split(path)?;
        if self.folder.as_deref() != Some(folder) {
            self.beside = Disk::new(folder);
            let files = self.beside.top().await?;
            self.list(Layer::Beside, files);
            self.folder = Some(folder.to_owned());
        }
        let document = Document::read(&self.beside.read(&name).await?);
        loop {
            let wanted = self.editor.library().wanted_by(&document);
            if wanted.is_empty() {
                break;
            }
            self.load(wanted).await?;
        }
        self.editor.open(name, self.place(path), document);
        Ok(())
    }

    /// Brings files into the editor.
    pub async fn load(&mut self, wanted: BTreeSet<FileKey>) -> Result<(), Failure> {
        for file in wanted {
            let path = self.paths.get(&file).ok_or_else(|| format!("{} is gone", file.path))?;
            let store = if file.layer == Layer::Official { &self.library } else { &self.beside };
            let content = store.read(path).await?;
            self.editor.update_library(|known| known.fill(file, &content));
        }
        Ok(())
    }

    /// The place of a file in the library, if it is there.
    fn place(&self, path: &Path) -> Option<FileKey> {
        let (root, path) = (self.root.canonicalize().ok()?, path.canonicalize().ok()?);
        Some(FileKey::new(Layer::Official, &path.strip_prefix(root).ok()?.to_string_lossy()))
    }
}

/// The folder and the name of a file.
pub fn split(path: &Path) -> Result<(&Path, String), Failure> {
    let folder = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
    Ok((folder, path.file_name().ok_or("Name a file")?.to_string_lossy().into_owned()))
}

/// The date of today in Greenwich, as `2024-12-31`.
fn today() -> String {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs() / 86_400);
    date(days)
}

/// The date so many days after 1970-01-01. Years begin in March here, so that a leap day is their last.
fn date(days: u64) -> String {
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (day, month) = (day - (153 * month + 2) / 5 + 1, (month + 2) % 12 + 1);
    format!("{:04}-{month:02}-{day:02}", year + era * 400 + u64::from(month < 3))
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_know_leap_years() {
        let dates = [0, 11_016, 11_017, 19_782, 20_088, 20_089].map(super::date);
        assert_eq!(dates, ["1970-01-01", "2000-02-29", "2000-03-01", "2024-02-29", "2024-12-31", "2025-01-01"]);
    }
}
