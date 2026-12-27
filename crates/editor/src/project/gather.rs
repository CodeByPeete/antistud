use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ldraw::{Document, FileKey, Layer, Library, title};

use super::{Home, Needed, Shelves, file_content, needed_files, users};
use crate::{Copying, Store, StoreError, all, zip};

/// A part and all files it needs in one file.
#[derive(Clone, Debug)]
pub struct Archive {
    /// A ZIP archive.
    pub content: Vec<u8>,
    /// How many files are in it.
    pub files: usize,
    /// Files that nobody has, each with one that needs it.
    pub missing: BTreeMap<String, String>,
}

/// A file that is about to be copied to another place.
#[derive(Clone, Debug)]
pub struct Copied {
    /// Where it goes.
    pub home: Home,
    /// What it says.
    pub document: Document,
    /// Whether there is a file with other content already.
    pub replaces: bool,
}

/// Where pictures are in a layer.
const PICTURES: [&str; 4] = ["parts/textures", "p/textures", "textures", ""];

impl<S: Store> Shelves<S> {
    /// The content of a file.
    pub async fn read(&self, file: &FileKey) -> Result<Vec<u8>, StoreError> {
        let (store, path) = self.find(file).ok_or_else(|| StoreError::Missing(file.path.to_string()))?;
        store.read(path).await
    }

    /// Creates or replaces a file of a layer.
    pub async fn write(&self, home: &Home, content: &[u8]) -> Result<(), StoreError> {
        let store = self.writable(home.layer).ok_or_else(|| StoreError::Forbidden(home.path.clone()))?;
        store.write(&home.path, content).await
    }

    /// Reads many files at once. One that can't be read comes without a content.
    pub async fn documents(&self, files: impl IntoIterator<Item = FileKey>) -> Vec<(FileKey, Option<Document>)> {
        all(files.into_iter().map(async |file| {
            let content = self.read(&file).await;
            let content = content.inspect_err(|error| tracing::warn!(%error, path = %file.path, "can't read a file"));
            (file, content.ok().map(|content| Document::read(&content)))
        }))
        .await
    }

    /// The titles of many files, for [`Library::list_titled`]. One that can't be read has an empty one.
    pub async fn titles(&self, files: impl IntoIterator<Item = FileKey>) -> Vec<(FileKey, Arc<str>)> {
        all(files.into_iter().map(async |file| {
            let content = self.read(&file).await.unwrap_or_default();
            let end = content.iter().position(|byte| matches!(byte, b'\r' | b'\n')).unwrap_or(content.len());
            let title = title(&Document::read(&content[..end])).into();
            (file, title)
        }))
        .await
    }

    /// Reads files, and all that they need and a library doesn't have yet, for [`Library::complete`].
    pub async fn load(&self, library: &Library, mut wanted: BTreeSet<FileKey>) -> Vec<(FileKey, Option<Document>)> {
        let mut library = library.clone();
        let mut loaded = Vec::new();
        while !wanted.is_empty() {
            let new = self.documents(wanted).await;
            library.complete(new.iter().cloned());
            wanted = new.iter().filter_map(|(_, part)| Some(library.wanted_by(part.as_ref()?))).flatten().collect();
            loaded.extend(new);
        }
        loaded
    }

    /// A library with everything that a part needs.
    async fn completed(&self, library: &Library, part: &Document) -> Library {
        let mut completed = library.clone();
        completed.complete(self.load(library, library.wanted_by(part)).await);
        completed
    }

    /// Packs a part with everything it needs that isn't released. `library` knows the files that exist.
    pub async fn archive(&self, library: &Library, home: &Home, part: &Document) -> Archive {
        let library = self.completed(library, part).await;
        let mut needed = needed_files(home.name(), part, &library, |layer| layer != Layer::Official);
        let mut files = BTreeMap::from([(home.usual_path(), file_content(part))]);
        for (file, document) in &needed.files {
            let home = Home { layer: file.layer, path: self.spelled(file).into() };
            files.entry(home.usual_path()).or_insert_with(|| file_content(document));
        }
        for picture in needed.textures.iter().chain(&needed.backdrops) {
            match self.picture(picture).await {
                Some((path, content)) => drop(files.insert(path, content)),
                None => drop(needed.missing.insert(picture.clone(), home.name().to_owned())),
            }
        }
        Archive { files: files.len(), content: zip(&files.into_iter().collect::<Vec<_>>()), missing: needed.missing }
    }

    /// A picture by its name, which may have folders of somebody's computer in front, and where it goes in an archive.
    async fn picture(&self, name: &str) -> Option<(String, Vec<u8>)> {
        let name = name.rsplit(['/', '\\']).next()?;
        for layer in [Layer::Beside, Layer::Project, Layer::Unofficial] {
            for folder in PICTURES {
                let file = FileKey::new(layer, format!("{folder}/{name}").trim_start_matches('/'));
                if let Ok(content) = self.read(&file).await {
                    return Some((format!("parts/textures/{name}"), content));
                }
            }
        }
        None
    }

    /// What has to be written to copy a part of the project to the unofficial library.
    pub async fn copies(&self, library: &Library, home: &Home, part: &Document, with: Copying) -> Vec<Copied> {
        let library = self.completed(library, part).await;
        let in_project = |layer| matches!(layer, Layer::Project | Layer::Beside);
        let mut files = BTreeMap::from([(home.key(), part.clone())]);
        if with != Copying::Alone {
            let Needed { files: needed, .. } = needed_files(home.name(), part, &library, in_project);
            files.extend(needed);
        }
        if with == Copying::WithRelated {
            files.extend(users(&library, home.layer, &home.key()));
        }
        all(files.into_iter().map(async |(file, document)| {
            let from = if file == home.key() { home.path.as_str() } else { self.spelled(&file) };
            let home =
                Home { layer: Layer::Unofficial, path: Home { layer: file.layer, path: from.into() }.usual_path() };
            let there = self.read(&home.key()).await;
            let replaces = there.is_ok_and(|there| there != file_content(&document));
            Copied { home, document, replaces }
        }))
        .await
    }

    fn spelled<'a>(&'a self, file: &'a FileKey) -> &'a str {
        self.find(file).map_or(&file.path, |(_, path)| path)
    }
}
