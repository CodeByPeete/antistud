use dioxus::prelude::*;
use editor::{Editor, PartId, Problem, Request, Settings, Viewing};
use ldraw::{Document, Found};
use wasm_bindgen_futures::spawn_local;

use crate::{folder, library, settings};

/// What all parts of the page share.
#[derive(Clone, Copy)]
pub struct App {
    /// The open parts and all that can be done with them.
    pub editor: Signal<Editor>,
    /// How the user looks at them.
    pub viewing: Signal<Viewing>,
    /// What the user has chosen for good.
    pub settings: Signal<Settings>,
    /// The last message.
    pub message: Signal<Option<Message>>,
    /// What lies over the page.
    pub overlay: Signal<Option<Overlay>>,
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
        use_context_provider(|| {
            let settings = settings::load();
            let mut editor = Editor::new();
            editor.today = settings::today;
            Self {
                editor: Signal::new(editor),
                viewing: Signal::new(Viewing { places: settings.places, ..Viewing::default() }),
                settings: Signal::new(settings),
                message: Signal::new(None),
                overlay: Signal::new(None),
            }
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
        let mut viewing = self.viewing.peek().clone();
        let Some(done) = self.change(|editor| editor.run(&mut viewing, id)) else { return };
        if let Some(message) = done.message {
            self.say(message);
        }
        if self.editor.peek().part().is_some_and(|part| part.trial().is_some()) {
            (viewing.places.right, viewing.places.tools) = (true, true);
        }
        self.viewing.set(viewing);
        match done.request {
            Some(Request::Open) => spawn_local(folder::open(self)),
            Some(Request::Save(part)) => spawn_local(folder::save(self, part)),
            None => {}
        }
    }

    /// Opens the file that a reference names.
    pub fn open_by_name(mut self, name: &str) {
        let found = self.editor.peek().library().find(name);
        match found {
            Found::Here(file, _) | Found::NotLoaded(file) => {
                let is_it = |part: &&editor::Part| part.file() == Some(&file);
                let open = self.editor.peek().parts().iter().find(is_it).map(|part| part.id());
                match open {
                    Some(part) => self.editor.write().show(part),
                    None => self.open_from_library(file.path.to_string()),
                }
            }
            Found::Missing => self.say("This file doesn't exist"),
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

/// A part of how the user looks at parts. The component is made again only if this part changes, and not whenever a
/// camera moves.
pub fn use_viewing<T: Clone + PartialEq + 'static>(part: impl Fn(&Viewing) -> T + 'static) -> Memo<T> {
    let app = use_app();
    use_memo(move || part(&app.viewing.read()))
}

/// The shared state.
pub fn use_app() -> App {
    use_context()
}
