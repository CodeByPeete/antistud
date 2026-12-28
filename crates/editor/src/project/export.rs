use std::collections::{BTreeMap, BTreeSet};

use ldraw::{Document, FileKey, Found, Layer, Library};

/// What a part needs besides itself.
#[derive(Clone, Debug, Default)]
pub struct Needed {
    /// The files it refers to, and those that they refer to.
    pub files: BTreeMap<FileKey, Document>,
    /// The names of all picture files, on surfaces and to draw over.
    pub pictures: BTreeSet<String>,
    /// Files that don't exist or aren't loaded, each with one that needs it.
    pub missing: BTreeMap<String, String>,
}

/// Finds everything that a part needs and that `wanted` accepts. What isn't wanted isn't searched either: a released
/// file never needs one that isn't.
pub fn needed_files(name: &str, part: &Document, library: &Library, wanted: impl Fn(Layer) -> bool) -> Needed {
    let mut needed = Needed::default();
    let mut open = vec![(name.to_owned(), part.clone())];
    while let Some((name, document)) = open.pop() {
        needed.pictures.extend(document.picture_files().into_iter().map(str::to_owned));
        for reference in document.references() {
            match library.find(&reference.name) {
                Found::Here(file, definition) if wanted(file.layer) && !needed.files.contains_key(&file) => {
                    open.push((file.path.to_string(), definition.document().clone()));
                    needed.files.insert(file, definition.document().clone());
                }
                Found::Here(..) => {}
                Found::NotLoaded(file) if !wanted(file.layer) => {}
                Found::NotLoaded(_) | Found::Missing => {
                    needed.missing.entry(reference.name.clone()).or_insert_with(|| name.clone());
                }
            }
        }
    }
    needed
}

/// The files that a part refers to and that exist.
pub fn uses(library: &Library, part: &Document) -> impl Iterator<Item = FileKey> {
    part.references().filter_map(|reference| match library.find(&reference.name) {
        Found::Here(file, _) | Found::NotLoaded(file) => Some(file),
        Found::Missing => None,
    })
}

/// The loaded files of a layer that refer to one.
pub fn users(library: &Library, layer: Layer, used: &FileKey) -> Vec<(FileKey, Document)> {
    let in_layer = library.contents().filter(|(file, _)| file.layer == layer && *file != used);
    let users = in_layer.filter(|(_, definition)| uses(library, definition.document()).any(|file| file == *used));
    users.map(|(file, definition)| (file.clone(), definition.document().clone())).collect()
}
