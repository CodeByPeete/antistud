use dioxus::prelude::*;
use editor::{Aim, Display, Editor, PartId, Problem, Request};
use ldraw::Document;
use viewport::Camera;
use wasm_bindgen_futures::spawn_local;

use crate::{folder, library};

/// What all parts of the page share.
#[derive(Clone, Copy)]
pub struct App {
    /// The open parts and all that can be done with them.
    pub editor: Signal<Editor>,
    /// What is shown of a part.
    pub display: Signal<Display>,
    /// From where the part is seen, for each view.
    pub cameras: Signal<Vec<Camera>>,
    /// What the pointer selects.
    pub aim: Signal<Aim>,
    /// How far a drag jumps, in units of a part.
    pub snap: Signal<f64>,
    /// How the places of the page are arranged.
    pub places: Signal<Places>,
    /// The last message.
    pub message: Signal<Option<Message>>,
    /// What lies over the page.
    pub overlay: Signal<Option<Overlay>>,
}

/// How the places of the page are arranged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Places {
    /// Whether the left side is there.
    pub left: bool,
    /// Whether the right side is there.
    pub right: bool,
    /// Whether the text is open.
    pub text: bool,
    /// Whether the right side shows the tools.
    pub tools: bool,
}

/// Something to tell the user for a moment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// The words.
    pub text: String,
    /// Whether what it tells can be undone.
    pub can_undo: bool,
}

/// What can lie over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlay {
    /// The search for commands.
    Search,
}

impl App {
    /// Creates the state. Only for the outermost component.
    pub fn provide() -> Self {
        use_context_provider(|| Self {
            editor: Signal::new(Editor::new()),
            display: Signal::new(Display::default()),
            cameras: Signal::new(vec![Camera::turned(30.0, 25.0)]),
            aim: Signal::new(Aim::Faces),
            snap: Signal::new(1.0),
            places: Signal::new(Places { left: true, right: true, text: true, tools: false }),
            message: Signal::new(None),
            overlay: Signal::new(None),
        })
    }

    /// Changes the editor, and tells the user if that isn't possible.
    pub fn change<T>(mut self, change: impl FnOnce(&mut Editor) -> Result<T, Problem>) -> Option<T> {
        let result = change(&mut self.editor.write());
        result.map_err(|problem| self.say(problem.to_string())).ok()
    }

    /// Tells the user something.
    pub fn say(mut self, text: impl Into<String>) {
        self.message.set(Some(Message { text: text.into(), can_undo: false }));
    }

    /// Tells the user what was done, with a way back.
    pub fn say_done(mut self, text: impl Into<String>) {
        self.message.set(Some(Message { text: text.into(), can_undo: true }));
    }

    /// Does what a command says, and what it asks the page for.
    pub fn run(mut self, id: &str) {
        let Some(done) = self.change(|editor| editor.run(id)) else { return };
        if let Some(message) = done.message {
            self.say(message);
        }
        if self.editor.peek().part().is_some_and(|part| part.trial().is_some()) {
            self.places.with_mut(|places| (places.right, places.tools) = (true, true));
        }
        match done.request {
            Some(Request::Open) => spawn_local(folder::open(self)),
            Some(Request::Save(part)) => spawn_local(folder::save(self, part)),
            None => {}
        }
    }

    /// Opens a file of the library.
    pub fn open_from_library(self, path: String) {
        spawn_local(async move {
            match library::read(&path).await {
                Ok(document) => {
                    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                    self.open(name, Some(ldraw::FileKey::new(ldraw::Layer::Official, &path)), document);
                }
                Err(error) => self.say(error.to_string()),
            }
        });
    }

    /// Opens a part.
    pub fn open(mut self, name: String, file: Option<ldraw::FileKey>, document: Document) -> PartId {
        self.editor.write().open(name, file, document)
    }
}

/// The shared state.
pub fn use_app() -> App {
    use_context()
}
