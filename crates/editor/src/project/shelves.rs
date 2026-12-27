use std::rc::Rc;

use imbl::OrdMap;

use ldraw::{FileKey, Layer};

use super::Home;

/// Which [`Store`](crate::Store) has the files of which [`Layer`], and how their names are spelled there. A layer may
/// have several, for example an own folder in front of a pack. A copy costs nothing, so that whoever waits for files
/// takes one along.
#[derive(Debug)]
pub struct Shelves<S> {
    shelves: Vec<Shelf<S>>,
}

#[derive(Debug)]
struct Shelf<S> {
    layer: Layer,
    store: Rc<S>,
    is_writable: bool,
    /// The path as others name it, and as it is spelled.
    files: OrdMap<FileKey, String>,
}

/// What is different after looking again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct News {
    /// Files that weren't there before.
    pub new: Vec<FileKey>,
    /// Files that are gone.
    pub gone: Vec<FileKey>,
}

impl<S> Clone for Shelves<S> {
    fn clone(&self) -> Self {
        Self { shelves: self.shelves.clone() }
    }
}

impl<S> Clone for Shelf<S> {
    fn clone(&self) -> Self {
        Self { store: Rc::clone(&self.store), files: self.files.clone(), ..*self }
    }
}

impl<S> Default for Shelves<S> {
    fn default() -> Self {
        Self { shelves: Vec::new() }
    }
}

impl<S> Shelves<S> {
    /// Adds a store behind those that a layer has already, or says again which files one has. When two names differ
    /// only in capitals, the first one counts.
    pub fn put(&mut self, layer: Layer, store: &Rc<S>, is_writable: bool, paths: Vec<String>) -> News {
        let mut files = OrdMap::new();
        for path in paths {
            files.entry(FileKey::new(layer, &path)).or_insert(path);
        }
        let known = self.shelves.iter_mut().find(|shelf| shelf.layer == layer && Rc::ptr_eq(&shelf.store, store));
        let before = known.map(|shelf| std::mem::replace(&mut shelf.files, files.clone()));
        let only_in = |some: &OrdMap<FileKey, String>, others: &OrdMap<FileKey, String>| {
            some.keys().filter(|file| !others.contains_key(*file)).cloned().collect()
        };
        match before {
            Some(before) => News { new: only_in(&files, &before), gone: only_in(&before, &files) },
            None => {
                let news = News { new: files.keys().cloned().collect(), gone: Vec::new() };
                self.shelves.push(Shelf { layer, store: Rc::clone(store), is_writable, files });
                news
            }
        }
    }

    /// Takes all stores away from a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.shelves.retain(|shelf| shelf.layer != layer);
    }

    /// Where a file is, and its path there.
    pub fn find(&self, file: &FileKey) -> Option<(Rc<S>, &str)> {
        let shelves = self.shelves.iter().filter(|shelf| shelf.layer == file.layer);
        shelves.into_iter().find_map(|shelf| Some((Rc::clone(&shelf.store), shelf.files.get(file)?.as_str())))
    }

    /// Where files of a layer can be written.
    pub fn writable(&self, layer: Layer) -> Option<Rc<S>> {
        let mut shelves = self.shelves.iter().filter(|shelf| shelf.layer == layer && shelf.is_writable);
        shelves.next().map(|shelf| Rc::clone(&shelf.store))
    }

    /// All stores with their layers.
    pub fn all(&self) -> impl Iterator<Item = (Layer, Rc<S>)> {
        self.shelves.iter().map(|shelf| (shelf.layer, Rc::clone(&shelf.store)))
    }

    /// All stores that can be written, whose files may change at any time.
    pub fn changing(&self) -> Vec<(Layer, Rc<S>)> {
        let shelves = self.shelves.iter().filter(|shelf| shelf.is_writable);
        shelves.map(|shelf| (shelf.layer, Rc::clone(&shelf.store))).collect()
    }

    /// Notes that a file was written.
    pub fn note_written(&mut self, home: &Home) {
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.layer == home.layer && shelf.is_writable) {
            shelf.files.insert(home.key(), home.path.clone());
        }
    }

    /// Notes that a file was removed.
    pub fn note_removed(&mut self, home: &Home) {
        if let Some(shelf) = self.shelves.iter_mut().find(|shelf| shelf.layer == home.layer && shelf.is_writable) {
            shelf.files.remove(&home.key());
        }
    }
}
