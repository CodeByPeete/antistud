use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use super::{Pack, Store, StoreError, inflate};

/// The files of a [`Pack`], whose blocks are read from another place when they are needed.
#[derive(Debug)]
pub struct Packs<S> {
    pack: Rc<Pack>,
    folder: String,
    from: Rc<S>,
    /// The blocks that were read last. Files that are used together are mostly in the same ones.
    recent: RefCell<VecDeque<(u32, Rc<Vec<u8>>)>>,
}

/// How many blocks stay open.
const MOST_RECENT: usize = 48;
/// More than any block has.
const LIMIT: usize = 256 << 20;

impl<S: Store> Packs<S> {
    /// Opens the pack in a folder.
    pub async fn open(from: Rc<S>, folder: &str) -> Result<Self, StoreError> {
        let pack = Rc::new(Pack::read(&from.read(&format!("{folder}/index")).await?)?);
        Ok(Self { pack, folder: folder.to_owned(), from, recent: RefCell::default() })
    }

    /// What is in it.
    pub const fn pack(&self) -> &Rc<Pack> {
        &self.pack
    }

    async fn block(&self, number: u32) -> Result<Rc<Vec<u8>>, StoreError> {
        let known = self.recent.borrow().iter().find(|(known, _)| *known == number).map(|(_, block)| Rc::clone(block));
        if let Some(block) = known {
            return Ok(block);
        }
        let path = format!("{}/{number}", self.folder);
        let block = inflate(&self.from.read(&path).await?, LIMIT).ok_or(StoreError::Damaged(path))?;
        let block = Rc::new(block);
        let mut recent = self.recent.borrow_mut();
        if recent.len() == MOST_RECENT {
            recent.pop_front();
        }
        recent.push_back((number, Rc::clone(&block)));
        Ok(block)
    }
}

impl<S: Store> Store for Packs<S> {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        Ok(self.pack.files().iter().map(|file| file.path.to_string()).collect())
    }

    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        let file = self.pack.file(path).ok_or_else(|| StoreError::Missing(path.to_owned()))?;
        file.cut(&self.block(file.block).await?)
    }

    async fn write(&self, path: &str, _: &[u8]) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }

    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        Err(StoreError::Forbidden(path.to_owned()))
    }
}
