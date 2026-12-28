use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::Document;
use crate::outline::{Drawn, Outline};
use crate::texture::Pictures;

/// Where files come from. When several places have a file of the same name, the first of these wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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

    /// Whether it is a picture and not a part.
    pub fn is_picture(&self) -> bool {
        self.path.ends_with(".png")
    }
}

pub(crate) fn normalized(path: &str) -> String {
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
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct Library {
    files: BTreeMap<FileKey, Option<Arc<Definition>>>,
    /// The pictures that textures refer to. Jobs don't get them.
    pub pictures: Pictures,
}

/// A [`Library`] on its way to another program.
type Sent = Vec<(FileKey, Option<Document>)>;

impl From<Library> for Sent {
    fn from(library: Library) -> Self {
        let content = |file: Option<Arc<Definition>>| file.map(|definition| definition.document.clone());
        library.files.into_iter().map(|(file, definition)| (file, content(definition))).collect()
    }
}

impl From<Sent> for Library {
    fn from(sent: Sent) -> Self {
        let definition = |document: Option<Document>| document.map(|document| Arc::new(document.into()));
        Self {
            files: sent.into_iter().map(|(file, document)| (file, definition(document))).collect(),
            ..Self::default()
        }
    }
}

impl Library {
    /// The folders of a layer in which references are looked up.
    const FOLDERS: [&str; 3] = ["", "parts/", "p/"];

    /// Notes that a file or a picture exists.
    pub fn list(&mut self, file: FileKey) {
        if file.is_picture() {
            self.pictures.list(file);
        } else {
            self.files.entry(file).or_default();
        }
    }

    /// Adds or replaces a file or a picture as it was read.
    pub fn fill(&mut self, file: FileKey, content: &[u8]) {
        if file.is_picture() {
            self.pictures.fill(file, content);
        } else {
            self.insert(file, Document::read(content));
        }
    }

    /// Adds or replaces the content of a file.
    pub fn insert(&mut self, file: FileKey, document: Document) {
        self.files.insert(file, Some(Arc::new(document.into())));
    }

    /// Forgets a file.
    pub fn remove(&mut self, file: &FileKey) {
        self.files.remove(file);
        self.pictures.remove(file);
    }

    /// Forgets all files of a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.files.retain(|file, _| file.layer != layer);
        self.pictures.clear(layer);
    }

    /// The same with only those files that a part and its files refer to.
    pub fn used_by(&self, document: &Document) -> Self {
        let mut used = Self::default();
        let mut open = vec![document.clone()];
        while let Some(document) = open.pop() {
            for line in document.lines() {
                let Some(Drawn::Reference(reference)) = Drawn::of(line.meaning()) else { continue };
                match self.find(&reference.name) {
                    Found::Here(file, definition) if !used.files.contains_key(&file) => {
                        open.push(definition.document.clone());
                        used.files.insert(file, Some(definition));
                    }
                    Found::NotLoaded(file) => used.list(file),
                    _ => {}
                }
            }
        }
        used
    }

    /// The files whose content has to be loaded before a part is complete, as far as that is known already.
    pub fn wanted_by(&self, document: &Document) -> BTreeSet<FileKey> {
        let used = self.used_by(document);
        let inside = used.files.values().flatten();
        let inside = inside.flat_map(|file| self.pictures.wanted_by(file.document(), file.outline()));
        let mut pictures: BTreeSet<_> = inside.collect();
        pictures.extend(self.pictures.wanted_by(document, &Outline::new(document)));
        let files = used.files.into_iter().filter_map(|(file, content)| content.is_none().then_some(file));
        files.chain(pictures).collect()
    }

    /// All files that exist, by layer and path.
    pub fn files(&self) -> impl Iterator<Item = &FileKey> {
        self.files.keys()
    }

    /// What a file says, if that is loaded.
    pub fn content(&self, file: &FileKey) -> Option<&Document> {
        self.files.get(file)?.as_deref().map(Definition::document)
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
