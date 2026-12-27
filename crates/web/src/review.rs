//! Looking at a part of somebody else that waits for its release.

use std::collections::BTreeMap;

use dioxus::prelude::{ReadableExt, WritableExt};
use editor::{Home, Memory, PartId, StoreError, Viewing, file_content};
use js_sys::Uint8Array;
use ldraw::{Document, Drawn, FileKey, Found, Kind, Layer};

use crate::app::App;
use crate::device;
use crate::folder::Place;

/// What comes back after a review.
#[derive(Clone, Debug)]
pub struct Review {
    /// The project from before.
    project: String,
    /// How the user looked at parts.
    viewing: Viewing,
}

/// Where the relay to LDraw.org is, seen from the page. Whoever serves the page may have none.
const RELAY: &str = "relay";
/// No part needs more files.
const MOST_FILES: usize = 2000;

/// What is at LDraw.org under a path, or else what the unofficial library of the page has there.
async fn fetch(app: App, path: &str) -> Option<Vec<u8>> {
    if let Ok(content) = device::fetched(&format!("{RELAY}/{path}"), false).await {
        return Some(Uint8Array::new(&content).to_vec());
    }
    let shelves = app.shelves.peek().clone();
    shelves.read(&FileKey::new(Layer::Unofficial, path)).await.ok()
}

impl App {
    /// Takes a part with everything it needs that isn't released, and shows it alone.
    pub async fn review(mut self, name: String, is_kept: bool) {
        self.say(format!("Looking for {name}"));
        let mut main = None;
        for kind in Kind::ALL {
            let path = kind.path(&name);
            if let Some(content) = fetch(self, &path).await {
                main = Some((path, content));
                break;
            }
        }
        let Some((path, content)) = main else {
            return self.fail(format!(
                "{name} isn't among the parts that wait for their release, or LDraw.org can't be reached"
            ));
        };
        let files = self.with_needed(path.clone(), Document::read(&content)).await;
        let open: Vec<PartId> = self.editor.peek().parts().iter().map(editor::Part::id).collect();
        if !self.settle(open.clone()).await {
            return;
        }
        // A review of a part in a review ends the first one.
        let before = self.review.peek().clone().unwrap_or_else(|| Review {
            project: self.settings.peek().project.clone(),
            viewing: self.viewing.peek().clone(),
        });
        self.review.set(None);
        self.editor.with_mut(|editor| open.into_iter().for_each(|part| editor.close(part)));
        if is_kept {
            let project = format!("Review of {}", name.trim_end_matches(".dat"));
            if !self.use_project(&project).await {
                return self.fail("The files can't be kept on this device");
            }
        } else {
            self.show_project("review", Place::Memory(Memory::default())).await;
        }
        let shelves = self.shelves.peek().clone();
        for (path, document) in &files {
            let home = Home { layer: Layer::Project, path: path.clone() };
            if let Err(error) = shelves.write(&home, &file_content(document)).await {
                return self.fail(StoreError::Failed(format!("{path} can't be kept: {error}")));
            }
            self.shelves.write().note_written(&home);
        }
        let mut editor = self.editor.write();
        editor.update_library(|library| {
            for (path, document) in &files {
                library.insert(FileKey::new(Layer::Project, path), document.clone());
            }
        });
        let count = files.len();
        // What is opened last is shown.
        let (main, others): (Vec<_>, Vec<_>) = files.into_iter().partition(|(file, _)| *file == path);
        for (path, document) in others.into_iter().chain(main) {
            editor.open_at(Home { layer: Layer::Project, path }, document);
        }
        drop(editor);
        self.review.set(Some(before));
        let others = count - 1;
        self.say(format!("{name} with {others} other file{}", if others == 1 { "" } else { "s" }));
    }

    /// A part and all files that it needs and that aren't released.
    async fn with_needed(self, path: String, part: Document) -> BTreeMap<String, Document> {
        let mut files = BTreeMap::from([(path, part.clone())]);
        let mut open = vec![part];
        let mut asked = std::collections::BTreeSet::new();
        while let Some(part) = open.pop() {
            for line in part.lines() {
                let Some(Drawn::Reference(reference)) = Drawn::of(line.meaning()) else { continue };
                let name = reference.name.to_lowercase().replace('\\', "/");
                let is_official = match self.editor.peek().library().find(&name) {
                    Found::Here(file, _) | Found::NotLoaded(file) => file.layer == Layer::Official,
                    Found::Missing => false,
                };
                if is_official || files.len() >= MOST_FILES || !asked.insert(name.clone()) {
                    continue;
                }
                for folder in ["parts", "p"] {
                    let path = format!("{folder}/{name}");
                    if let Some(content) = fetch(self, &path).await {
                        let document = Document::read(&content);
                        open.push(document.clone());
                        files.insert(path, document);
                        break;
                    }
                }
            }
        }
        files
    }

    /// Closes everything of the review without a question. Gives the project from before, if there was a review.
    pub fn leave_review(mut self) -> Option<String> {
        let Review { project, viewing } = self.review.take()?;
        self.editor.with_mut(|editor| {
            let open: Vec<PartId> = editor.parts().iter().map(editor::Part::id).collect();
            open.into_iter().for_each(|part| editor.close(part));
        });
        self.viewing.set(viewing);
        Some(project)
    }

    /// Goes back to the project from before the review.
    pub async fn end_review(self) {
        let Some(project) = self.leave_review() else { return self.say("There is no review") };
        self.use_project(&project).await;
        self.say(format!("Back in the project {project}"));
    }
}
