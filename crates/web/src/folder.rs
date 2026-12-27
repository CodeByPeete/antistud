use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use editor::{Memory, Packs, Store, StoreError, is_inside};
use js_sys::{Array, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{FileSystemDirectoryHandle, FileSystemFileHandle, FileSystemGetFileOptions};

use crate::device::{self, failure};

/// A folder of the device that the user allowed, or one in the browser's own storage.
///
/// A file without content counts as missing: a browser makes one before it writes the first content.
#[derive(Clone, Debug)]
pub struct Folder {
    handle: FileSystemDirectoryHandle,
}

impl Folder {
    pub const fn new(handle: FileSystemDirectoryHandle) -> Self {
        Self { handle }
    }

    /// A folder in the browser's own storage, which is made if it isn't there.
    pub async fn own(path: &str) -> Result<Self, StoreError> {
        let own = device::own().await.map_err(|error| failure(&error))?;
        let folder = device::folder_in(own.unchecked_ref(), path, true).await.map_err(|error| failure(&error))?;
        Ok(Self::new(folder.unchecked_into()))
    }

    pub const fn handle(&self) -> &FileSystemDirectoryHandle {
        &self.handle
    }

    /// The names of all folders right in it.
    pub async fn folders(&self) -> Result<Vec<String>, StoreError> {
        let mut names = Vec::new();
        let entries = self.handle.keys();
        while let Ok(next) = entries.next() {
            let next = wasm_bindgen_futures::JsFuture::from(next).await.map_err(|error| failure(&error))?;
            let next: js_sys::IteratorNext = next.unchecked_into();
            if next.done() {
                break;
            }
            let Some(name) = next.value().as_string() else { continue };
            if device::folder_in(&self.handle, &name, false).await.is_ok() {
                names.push(name);
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// Removes a folder right in it with everything in there.
    pub async fn remove_folder(&self, name: &str) -> Result<(), StoreError> {
        device::remove_folder(&self.handle, name).await.map(drop).map_err(|error| failure(&error))
    }

    async fn file(&self, path: &str, create: bool) -> Result<FileSystemFileHandle, StoreError> {
        if !is_inside(path) {
            return Err(StoreError::Forbidden(path.to_owned()));
        }
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let file = async {
            let folder = device::folder_in(&self.handle, folders, create).await?;
            let options = FileSystemGetFileOptions::new();
            options.set_create(create);
            let folder: &FileSystemDirectoryHandle = folder.unchecked_ref();
            wasm_bindgen_futures::JsFuture::from(folder.get_file_handle_with_options(name, &options)).await
        };
        let file: Result<JsValue, JsValue> = file.await;
        file.map(JsCast::unchecked_into).map_err(|error| failure(&error))
    }
}

impl Store for Folder {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        let files = device::files(&self.handle).await.map_err(|error| failure(&error))?;
        let paths = files.unchecked_ref::<Array>().iter();
        let paths = paths.filter_map(|file| file.unchecked_ref::<Array>().get(0).as_string());
        // Chrome keeps what it is writing under such a name.
        let mut paths: Vec<String> = paths.filter(|path| !path.ends_with(".crswap")).collect();
        paths.sort_unstable();
        Ok(paths)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        read(&self.file(path, false).await?, path).await
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        write(&self.file(path, true).await?, content).await
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let folder = device::folder_in(&self.handle, folders, false).await.map_err(|error| failure(&error))?;
        let folder: &FileSystemDirectoryHandle = folder.unchecked_ref();
        let removed = wasm_bindgen_futures::JsFuture::from(folder.remove_entry(name)).await;
        removed.map(drop).map_err(|error| failure(&error))
    }
}

async fn read(file: &FileSystemFileHandle, path: &str) -> Result<Vec<u8>, StoreError> {
    let content = Uint8Array::new(&device::read(file).await.map_err(|error| failure(&error))?).to_vec();
    if content.is_empty() { Err(StoreError::Missing(path.to_owned())) } else { Ok(content) }
}

async fn write(file: &FileSystemFileHandle, content: &[u8]) -> Result<(), StoreError> {
    device::write(file, Uint8Array::from(content)).await.map(drop).map_err(|error| failure(&error))
}

/// Single files that the user chose, wherever they are. A new one asks where it goes.
#[derive(Debug, Default)]
pub struct Picked {
    files: RefCell<BTreeMap<String, FileSystemFileHandle>>,
}

impl Picked {
    /// Adds a file. Gives the path by which it is found here, which differs from its name if there is another one with
    /// that name.
    pub async fn add(&self, name: &str, handle: FileSystemFileHandle) -> String {
        for number in 1.. {
            let path = if number == 1 { name.to_owned() } else { format!("{number}/{name}") };
            let known = self.files.borrow().get(&path).cloned();
            let is_free = match known {
                None => true,
                Some(known) => {
                    let same = wasm_bindgen_futures::JsFuture::from(known.is_same_entry(&handle)).await;
                    same.is_ok_and(|same| same.is_truthy())
                }
            };
            if is_free {
                self.files.borrow_mut().insert(path.clone(), handle);
                return path;
            }
        }
        name.to_owned()
    }

    /// Adds a file that had this path before.
    pub fn put(&self, path: &str, handle: FileSystemFileHandle) {
        self.files.borrow_mut().insert(path.to_owned(), handle);
    }

    pub fn handle(&self, path: &str) -> Option<FileSystemFileHandle> {
        self.files.borrow().get(path).cloned()
    }
}

impl Store for Picked {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.files.borrow().keys().cloned().collect())
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        let file = self.handle(path).ok_or_else(|| StoreError::Missing(path.to_owned()))?;
        read(&file, path).await
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        let file = match self.handle(path) {
            Some(file) => file,
            None => {
                let name = path.rsplit('/').next().unwrap_or(path);
                let file = device::pick_new(name).await.map_err(|error| failure(&error))?;
                let file: FileSystemFileHandle = file.dyn_into().map_err(|_| StoreError::Forbidden(path.to_owned()))?;
                self.files.borrow_mut().insert(path.to_owned(), file.clone());
                file
            }
        };
        write(&file, content).await
    }

    /// Only forgets it: what the user chose alone is theirs to remove.
    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        self.files.borrow_mut().remove(path);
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
        let content = device::fetched(&format!("{PACKS}/{path}"), path.contains('/')).await;
        content.map(|content| Uint8Array::new(&content).to_vec()).map_err(|error| failure(&error))
    }

    async fn write(&self, path: &str, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }
}

/// Everywhere the page finds files.
#[derive(Debug)]
pub enum Place {
    Folder(Folder),
    Picked(Rc<Picked>),
    Packs(Packs<Site>),
    /// Until the page is closed.
    Memory(Memory),
}

/// The same for whatever it is.
macro_rules! each {
    ($place:expr, $store:ident => $do:expr) => {
        match $place {
            Self::Folder($store) => $do,
            Self::Picked($store) => $do,
            Self::Packs($store) => $do,
            Self::Memory($store) => $do,
        }
    };
}

impl Store for Place {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        each!(self, store => store.list().await)
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        each!(self, store => store.read(path).await)
    }

    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        each!(self, store => store.write(path, content).await)
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        each!(self, store => store.remove(path).await)
    }
}
