use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use editor::{Packs, Shelf, Store, StoreError, is_inside};

/// A folder on the disk.
pub struct Disk {
    folder: PathBuf,
}

impl Disk {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// The files right in the folder, without those in folders below it.
    pub fn top(&self) -> Result<Vec<String>, StoreError> {
        let mut files = Vec::new();
        self.walk(Path::new(""), false, &mut files)?;
        Ok(files)
    }

    fn walk(&self, below: &Path, deep: bool, files: &mut Vec<String>) -> Result<(), StoreError> {
        let name = below.to_string_lossy();
        for entry in fs::read_dir(self.folder.join(below)).map_err(|error| failure(&name, &error))? {
            let entry = entry.map_err(|error| failure(&name, &error))?;
            let path = below.join(entry.file_name());
            let kind = entry.file_type().map_err(|error| failure(&name, &error))?;
            // A link may lead to a file elsewhere, but not to a folder, which could be one above.
            if kind.is_dir() {
                if deep {
                    self.walk(&path, deep, files)?;
                }
            } else if entry.path().is_file() {
                files.push(path.to_string_lossy().replace('\\', "/"));
            }
        }
        Ok(())
    }

    fn inside(&self, path: &str) -> Result<PathBuf, StoreError> {
        if is_inside(path) { Ok(self.folder.join(path)) } else { Err(StoreError::Forbidden(path.to_owned())) }
    }
}

impl Store for Disk {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let mut files = Vec::new();
        self.walk(Path::new(""), true, &mut files)?;
        files.sort_unstable();
        Ok(files)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        fs::read(self.inside(path)?).map_err(|error| failure(path, &error))
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        // A link stays one, and what it leads to is replaced.
        let target = self.inside(path)?;
        let target = fs::canonicalize(&target).unwrap_or(target);
        replace(&target, content).map_err(|error| failure(path, &error))
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        fs::remove_file(self.inside(path)?).map_err(|error| failure(path, &error))
    }
}

/// Puts all of the content beside the file, waits until it is on the disk, and only then gives it the name.
fn replace(target: &Path, content: &[u8]) -> io::Result<()> {
    let folder = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder)?;
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.new", std::process::id()));
    let beside = target.with_file_name(name);
    let written = (|| {
        let mut file = File::create(&beside)?;
        file.write_all(content)?;
        if let Ok(known) = fs::metadata(target) {
            file.set_permissions(known.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&beside, target)
    })();
    if written.is_err() {
        // What failed before matters more.
        let _ = fs::remove_file(&beside);
    }
    written
}

fn failure(path: &str, error: &io::Error) -> StoreError {
    match error.kind() {
        ErrorKind::NotFound => StoreError::Missing(path.to_owned()),
        ErrorKind::PermissionDenied => StoreError::Forbidden(path.to_owned()),
        _ => StoreError::Failed(format!("{path}: {error}")),
    }
}

/// Where the command line finds files: a folder with them, or one with packs.
pub enum Place {
    Disk(Disk),
    Packs(Packs<Disk>),
}

/// The name of the list of packs in their folder.
pub const PACKS: &str = "packs.json";

impl Place {
    /// All places of a folder. It has several if it holds packs.
    pub async fn all(folder: &Path) -> Result<Vec<(Option<ldraw::Layer>, Self)>, StoreError> {
        let disk = Disk::new(folder);
        let Ok(list) = disk.read(PACKS).await else { return Ok(vec![(None, Self::Disk(disk))]) };
        let shelves: Vec<Shelf> = serde_json::from_slice(&list).map_err(|_| StoreError::Damaged(PACKS.into()))?;
        let disk = std::rc::Rc::new(disk);
        let mut places = Vec::new();
        for shelf in shelves {
            places.push((Some(shelf.layer), Self::Packs(Packs::open(disk.clone(), &shelf.folder).await?)));
        }
        Ok(places)
    }
}

impl Store for Place {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        match self {
            Self::Disk(disk) => disk.list().await,
            Self::Packs(packs) => packs.list().await,
        }
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        match self {
            Self::Disk(disk) => disk.read(path).await,
            Self::Packs(packs) => packs.read(path).await,
        }
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        match self {
            Self::Disk(disk) => disk.write(path, content).await,
            Self::Packs(packs) => packs.write(path, content).await,
        }
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        match self {
            Self::Disk(disk) => disk.remove(path).await,
            Self::Packs(packs) => packs.remove(path).await,
        }
    }
}
