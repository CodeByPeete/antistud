mod categories;
mod kind;
mod pattern;

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

use imbl::OrdMap;
use serde::{Deserialize, Serialize};

use crate::Document;
use crate::outline::{Drawn, Outline};

pub use categories::{Category, categories, reference_name};
pub use kind::Kind;
pub use pattern::Pattern;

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

/// All files that a part can refer to. It knows which files exist and their titles; their contents arrive when
/// somebody needs them. A copy costs nothing, as both share what is equal.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct Library {
    files: OrdMap<FileKey, File>,
}

/// What is known about a file.
#[derive(Clone, Debug, Default)]
struct File {
    title: Arc<str>,
    content: Option<Arc<Definition>>,
}

impl From<Document> for File {
    fn from(document: Document) -> Self {
        Self { title: title(&document).into(), content: Some(Arc::new(document.into())) }
    }
}

/// What the first line of a part says it is.
pub fn title(document: &Document) -> &str {
    let first = document.line_at(0).map_or("", |line| line.text().trim());
    first.strip_prefix('0').filter(|rest| rest.starts_with(char::is_whitespace)).map_or("", str::trim)
}

/// A [`Library`] on its way to another program.
type Sent = Vec<(FileKey, Option<Document>)>;

impl From<Library> for Sent {
    fn from(library: Library) -> Self {
        let content = |file: File| file.content.map(|definition| definition.document.clone());
        library.files.into_iter().map(|(key, file)| (key, content(file))).collect()
    }
}

impl From<Sent> for Library {
    fn from(sent: Sent) -> Self {
        let file = |document: Option<Document>| document.map(File::from).unwrap_or_default();
        Self { files: sent.into_iter().map(|(key, document)| (key, file(document))).collect() }
    }
}

impl Library {
    /// The folders of a layer in which references are looked up.
    const FOLDERS: [&str; 3] = ["", "parts/", "p/"];

    /// Notes that a file exists.
    pub fn list(&mut self, file: FileKey) {
        self.files.entry(file).or_default();
    }

    /// Notes that a file exists and what its title is. Content that is there already stays.
    pub fn list_titled(&mut self, file: FileKey, title: Arc<str>) {
        self.files.entry(file).or_default().title = title;
    }

    /// The title of a file, empty if it isn't known. Nothing if there is no such file.
    pub fn title(&self, file: &FileKey) -> Option<&str> {
        self.files.get(file).map(|file| &*file.title)
    }

    /// What a file says, if its content is loaded.
    pub fn document(&self, file: &FileKey) -> Option<&Document> {
        self.files.get(file)?.content.as_ref().map(|definition| &definition.document)
    }

    /// Forgets the content of a file, but not that it exists, so that it is loaded again when somebody needs it.
    pub fn unload(&mut self, file: &FileKey) {
        if let Some(file) = self.files.get_mut(file) {
            file.content = None;
        }
    }

    /// Adds or replaces the content of a file.
    pub fn insert(&mut self, file: FileKey, document: Document) {
        self.files.insert(file, document.into());
    }

    /// Adds the contents of files that were only listed until now, and forgets those that have none. Whatever else
    /// happened to a file meanwhile stays.
    pub fn complete(&mut self, loaded: impl IntoIterator<Item = (FileKey, Option<Document>)>) {
        for (file, document) in loaded {
            if self.files.get(&file).is_some_and(|known| known.content.is_none()) {
                match document {
                    Some(document) => self.insert(file, document),
                    None => self.remove(&file),
                }
            }
        }
    }

    /// Forgets a file.
    pub fn remove(&mut self, file: &FileKey) {
        self.files.remove(file);
    }

    /// Forgets all files of a layer.
    pub fn clear(&mut self, layer: Layer) {
        self.files = std::mem::take(&mut self.files).into_iter().filter(|(file, _)| file.layer != layer).collect();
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
                        used.files.insert(file, File { title: Arc::default(), content: Some(definition) });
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
        let used = self.used_by(document).files.into_iter();
        used.filter_map(|(file, known)| known.content.is_none().then_some(file)).collect()
    }

    /// All files that exist, by layer and path.
    pub fn files(&self) -> impl Iterator<Item = &FileKey> {
        self.files.keys()
    }

    /// The files with their titles in whose name or title all words occur, in any spelling. The best fits come first:
    /// files whose name or title is or begins with what was typed, and at the end what only others use.
    pub fn search(&self, wanted: &str) -> Vec<(&FileKey, &str)> {
        let wanted = wanted.to_lowercase();
        let words: Vec<&str> = wanted.split_whitespace().collect();
        let fits = |file: &FileKey, title: &str| {
            let mut lower = None;
            words.iter().all(|word| {
                file.path.contains(word) || lower.get_or_insert_with(|| title.to_lowercase()).contains(word)
            })
        };
        let mut found: Vec<(&FileKey, &str)> = self
            .files
            .iter()
            .map(|(file, known)| (file, &*known.title))
            .filter(|(file, title)| fits(file, title))
            .collect();
        let phrase = words.join(" ");
        found.sort_by_cached_key(|(file, title)| {
            let name = file.path.rsplit('/').next().unwrap_or_default();
            let words: Vec<&str> = title.split_whitespace().collect();
            let title = words.join(" ").to_lowercase();
            let begins = [name.strip_suffix(".dat").unwrap_or(name), &title].map(|text| text.strip_prefix(&*phrase));
            let rest = begins.iter().flatten().map(|rest| if rest.is_empty() { 0 } else { 1 }).min();
            (title.starts_with(['~', '=', '_']), rest.unwrap_or(2))
        });
        found
    }

    /// The files whose content is loaded.
    pub fn contents(&self) -> impl Iterator<Item = (&FileKey, &Arc<Definition>)> {
        self.files.iter().filter_map(|(file, known)| Some((file, known.content.as_ref()?)))
    }

    /// Finds the file that a reference names.
    pub fn find(&self, name: &str) -> Found {
        let name = normalized(name);
        for layer in [Layer::Beside, Layer::Project, Layer::Unofficial, Layer::Official] {
            for folder in Self::FOLDERS {
                // Authors also keep a subpart right beside its part, without the folder `s`.
                for name in std::iter::once(&*name).chain(name.strip_prefix("s/")) {
                    let file = FileKey { layer, path: format!("{folder}{name}").into() };
                    match self.files.get(&file).map(|known| &known.content) {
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
