use editor::{Memory, Packs, Store, StoreError, is_inside};
use web_sys::{FileSystemDirectoryHandle, FileSystemFileHandle};

use crate::device::{self, Failed};

/// A folder of the device that the user allowed, or one in the browser's own storage.
///
/// A file without content counts as missing: a browser makes one before it writes the first content.
#[derive(Clone, Debug)]
pub struct Folder(pub FileSystemDirectoryHandle);

impl Folder {
    /// A folder in the browser's own storage, which is made if it isn't there.
    pub async fn own(path: &str) -> Result<Self, StoreError> {
        Ok(Self(device::own(path, true).await?))
    }
}

impl Store for Folder {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(device::files(&self.0).await?)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        whole(path, device::read_in(&self.0, inside(path)?).await)
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        Ok(device::write_in(&self.0, inside(path)?, content.into()).await?)
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        Ok(device::remove_in(&self.0, inside(path)?).await?)
    }
}

fn inside(path: &str) -> Result<&str, StoreError> {
    if is_inside(path) { Ok(path) } else { Err(StoreError::Forbidden(path.to_owned())) }
}

fn whole(path: &str, content: Result<Vec<u8>, Failed>) -> Result<Vec<u8>, StoreError> {
    match content {
        Ok(content) if !content.is_empty() => Ok(content),
        Ok(_) | Err(Failed(StoreError::Missing(_))) => Err(StoreError::Missing(path.to_owned())),
        Err(Failed(error)) => Err(error),
    }
}

/// Single files that the user chose, wherever they are. The browser remembers them by their paths here, also for the
/// next time. A new one asks where it goes.
#[derive(Debug)]
pub struct Picked;

/// What the names begin with under which they are remembered.
const FILE: &str = "file:";

impl Picked {
    /// Adds a file. Gives its path here, which differs from its name if there is another one with that name.
    pub async fn add(name: &str, file: &FileSystemFileHandle) -> String {
        let mut path = name.to_owned();
        for number in 2.. {
            match Self::file(&path).await {
                Some(known) if !device::is_same(&known, file).await.unwrap_or(false) => {
                    path = format!("{number}/{name}");
                }
                _ => break,
            }
        }
        device::remember(&format!("{FILE}{path}"), file).await;
        path
    }

    pub async fn file(path: &str) -> Option<FileSystemFileHandle> {
        device::remembered_file(&format!("{FILE}{path}")).await
    }
}

impl Store for Picked {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(device::all_remembered(FILE).await)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        let file = Self::file(path).await.ok_or_else(|| StoreError::Missing(path.to_owned()))?;
        whole(path, device::read(&file).await)
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        let file = match Self::file(path).await {
            Some(file) => file,
            None => {
                let name = path.rsplit('/').next().unwrap_or(path);
                let file = device::pick_new(name).await?.ok_or_else(|| StoreError::Forbidden(path.to_owned()))?;
                device::remember(&format!("{FILE}{path}"), &file).await;
                file
            }
        };
        Ok(device::write(&file, content.into()).await?)
    }

    /// Only forgets it: what the user chose alone is theirs to remove.
    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        device::forget(&format!("{FILE}{path}")).await;
        Ok(())
    }
}

/// Files that come with the page. Those of a pack never change and stay on the device.
#[derive(Debug)]
pub struct Site;

/// Where packs are, seen from the page.
pub const PACKS: &str = "packs";

impl Store for Site {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Err(StoreError::Forbidden("A list of all files".into()))
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        whole(path, device::fetched(&format!("{PACKS}/{path}"), path.contains('/')).await)
    }
}

editor::stores! {
    /// Everywhere the page finds files.
    #[derive(Debug)]
    pub enum Place {
        Folder(Folder),
        Picked(Picked),
        Packs(Packs<Site>),
        /// Until the page is closed.
        Memory(Memory),
    }
}
