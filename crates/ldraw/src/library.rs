use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use crate::Document;
use crate::outline::Outline;

/// Where files come from. When several places have a file of the same name, the first of these wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Layer {
    /// The folder of the part itself, if that is outside of all the others.
    Beside,
    /// The project that is open.
    Project,
    /// Parts that wait for their release.
    Unofficial,
    /// The released library.
    Official,
}

/// A file that others can refer to.
#[derive(Debug)]
pub struct Definition {
    document: Document,
    outline: OnceLock<Outline>,
}

impl Definition {
    /// Its text.
    pub const fn document(&self) -> &Document {
        &self.document
    }

    /// What it draws.
    pub fn outline(&self) -> &Outline {
        self.outline.get_or_init(|| Outline::new(&self.document))
    }
}

impl From<Document> for Definition {
    fn from(document: Document) -> Self {
        Self { document, outline: OnceLock::new() }
    }
}

/// A file name in one [`Layer`], in lower case and with `/` between folders.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileKey {
    /// Where it is.
    pub layer: Layer,
    /// The path from there.
    pub path: Arc<str>,
}

impl FileKey {
    /// Names a file by its path in any spelling.
    pub fn new(layer: Layer, path: &str) -> Self {
        Self { layer, path: normalized(path).into() }
    }
}

fn normalized(path: &str) -> String {
    path.trim().to_lowercase().replace('\\', "/")
}

/// What a search for a file found.
#[derive(Clone, Debug)]
pub enum Found {
    /// The file.
    Here(FileKey, Arc<Definition>),
    /// It exists, but its content has to be loaded first.
    NotLoaded(FileKey),
    /// No layer has it.
    Missing,
}

/// All files that a part can refer to. It knows which files exist; their contents arrive when somebody needs them.
#[derive(Clone, Debug, Default)]
pub struct Library {
    files: BTreeMap<FileKey, Option<Arc<Definition>>>,
}

impl Library {
    /// The folders of a layer in which references are looked up.
    const FOLDERS: [&str; 3] = ["", "parts/", "p/"];

    /// Notes that a file exists.
    pub fn list(&mut self, file: FileKey) {
        self.files.entry(file).or_default();
    }

    /// Adds or replaces the content of a file.
    pub fn insert(&mut self, file: FileKey, document: Document) {
        self.files.insert(file, Some(Arc::new(document.into())));
    }

    /// Forgets a file.
    pub fn remove(&mut self, file: &FileKey) {
        self.files.remove(file);
    }

    /// Forgets all files of a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.files.retain(|file, _| file.layer != layer);
    }

    /// All files that exist, by layer and path.
    pub fn files(&self) -> impl Iterator<Item = &FileKey> {
        self.files.keys()
    }

    /// Finds the file that a reference names.
    pub fn find(&self, name: &str) -> Found {
        let name = normalized(name);
        for layer in [Layer::Beside, Layer::Project, Layer::Unofficial, Layer::Official] {
            for folder in Self::FOLDERS {
                // Authors also keep a subpart right beside its part, without the folder `s`.
                for name in std::iter::once(&*name).chain(name.strip_prefix("s/")) {
                    let file = FileKey { layer, path: format!("{folder}{name}").into() };
                    match self.files.get(&file) {
                        Some(Some(definition)) => return Found::Here(file, definition.clone()),
                        Some(None) => return Found::NotLoaded(file),
                        None => {}
                    }
                }
            }
        }
        Found::Missing
    }
}
