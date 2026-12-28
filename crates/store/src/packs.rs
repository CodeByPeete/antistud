use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use futures_channel::oneshot;
use ldraw::Layer;

use crate::{Pack, Shelf, Store, StoreError, all, inflate};

/// The files of a [`Pack`], whose blocks are read from another place when they are needed.
#[derive(Debug)]
pub struct Packs<S> {
    pack: Rc<Pack>,
    folder: String,
    from: Rc<S>,
    /// The blocks that were read last. Files that are used together are mostly in the same ones.
    recent: RefCell<VecDeque<(u32, Block)>>,
    /// Who else waits for a block that is on its way. It is gone as soon as nobody fetches the block any more.
    fetched: RefCell<HashMap<u32, Weak<Waiting>>>,
}

type Block = Rc<Vec<u8>>;
type Waiting = RefCell<Vec<oneshot::Sender<Block>>>;

/// How many blocks stay open.
const MOST_RECENT: usize = 48;
/// More than any block has.
const LIMIT: usize = 256 << 20;

impl<S: Store> Packs<S> {
    /// Opens some packs at once. The first one that can't be opened ends it.
    pub async fn all(from: S, shelves: impl IntoIterator<Item = Shelf>) -> Result<Vec<(Layer, Self)>, StoreError> {
        let from = Rc::new(from);
        let open = async |shelf: Shelf| Ok((shelf.layer, Self::open(Rc::clone(&from), &shelf.folder).await?));
        all(shelves.into_iter().map(open)).await.into_iter().collect()
    }

    /// Opens the pack in a folder.
    pub async fn open(from: Rc<S>, folder: &str) -> Result<Self, StoreError> {
        let pack = Rc::new(Pack::read(&from.read(&format!("{folder}/index")).await?)?);
        Ok(Self { pack, folder: folder.to_owned(), from, recent: RefCell::default(), fetched: RefCell::default() })
    }

    /// What is in it.
    pub const fn pack(&self) -> &Rc<Pack> {
        &self.pack
    }

    /// A block, which is fetched only once however many files are wanted from it at the same time.
    async fn block(&self, number: u32) -> Result<Block, StoreError> {
        loop {
            let known = self.recent.borrow().iter().find(|(known, _)| *known == number).map(|(_, block)| block.clone());
            if let Some(block) = known {
                return Ok(block);
            }
            let Some(waiting) = self.fetched.borrow().get(&number).and_then(Weak::upgrade) else { break };
            let (tell, told) = oneshot::channel();
            waiting.borrow_mut().push(tell);
            drop(waiting);
            if let Ok(block) = told.await {
                return Ok(block);
            }
            // Whoever fetched it has failed or given up.
        }
        let waiting = Rc::new(Waiting::default());
        self.fetched.borrow_mut().insert(number, Rc::downgrade(&waiting));
        let path = format!("{}/{number}", self.folder);
        let block = inflate(&self.from.read(&path).await?, LIMIT).ok_or(StoreError::Damaged(path))?;
        let block = Rc::new(block);
        let mut recent = self.recent.borrow_mut();
        if recent.len() == MOST_RECENT {
            recent.pop_front();
        }
        recent.push_back((number, Rc::clone(&block)));
        // Those that gave up don't hear it.
        waiting.take().into_iter().for_each(|other| drop(other.send(Rc::clone(&block))));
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

    fn title(&self, path: &str) -> Option<Arc<str>> {
        self.pack.file(path).map(|file| Arc::clone(&file.title))
    }
}
