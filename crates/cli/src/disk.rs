use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use editor::{Store, StoreError};

/// A folder on the disk.
pub struct Disk {
    folder: PathBuf,
}

impl Disk {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// The files right in the folder and its pictures, without those in other folders below it.
    pub async fn top(&self) -> Result<Vec<String>, StoreError> {
        let mut files = Vec::new();
        self.walk(Path::new(""), false, &mut files)?;
        for folder in ["textures", "TEXTURES"] {
            // Most folders have none.
            match self.walk(Path::new(folder), false, &mut files) {
                Ok(()) | Err(StoreError::Missing(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(files)
    }

    fn walk(&self, below: &Path, deep: bool, files: &mut Vec<String>) -> Result<(), StoreError> {
        let name = below.to_string_lossy();
        for entry in fs::read_dir(self.folder.join(below)).map_err(|error| failure(&name, &error))? {
            let entry = entry.map_err(|error| failure(&name, &error))?;
            let path = below.join(entry.file_name());
            match entry.path().is_dir() {
                true if deep => self.walk(&path, deep, files)?,
                true => {}
                false => files.push(path.to_string_lossy().replace('\\', "/")),
            }
        }
        Ok(())
    }

    fn inside(&self, path: &str) -> Result<PathBuf, StoreError> {
        let is_inside = Path::new(path).components().all(|part| matches!(part, Component::Normal(_)));
        if is_inside { Ok(self.folder.join(path)) } else { Err(StoreError::Forbidden(path.to_owned())) }
    }
}

impl Store for Disk {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let mut files = Vec::new();
        self.walk(Path::new(""), true, &mut files)?;
        Ok(files)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        fs::read(self.inside(path)?).map_err(|error| failure(path, &error))
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        let target = self.inside(path)?;
        let mut beside = target.clone().into_os_string();
        beside.push(".new");
        let written = fs::write(&beside, content).and_then(|()| fs::rename(&beside, &target));
        written.map_err(|error| failure(path, &error))
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        fs::remove_file(self.inside(path)?).map_err(|error| failure(path, &error))
    }
}

fn failure(path: &str, error: &io::Error) -> StoreError {
    match error.kind() {
        ErrorKind::NotFound => StoreError::Missing(path.to_owned()),
        ErrorKind::PermissionDenied => StoreError::Forbidden(path.to_owned()),
        _ => StoreError::Failed(error.to_string()),
    }
}
