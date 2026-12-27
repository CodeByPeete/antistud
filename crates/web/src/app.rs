use dioxus::prelude::*;
use editor::{Editor, NarrowPlace, PartId, Problem, Request, Settings, Viewing};
use ldraw::Document;
use wasm_bindgen_futures::spawn_local;

use crate::popover::{Menu, Popover};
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
    /// How much of the work for a tool is done, from 0 to 1.
    pub progress: Signal<f64>,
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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Overlay {
    /// The search for commands.
    Search,
    /// A menu beside its button.
    Popover(Popover),
}

impl Overlay {
    /// The menu that is open, if this is one.
    pub const fn menu(self) -> Option<Menu> {
        match self {
            Self::Popover(popover) => Some(popover.menu),
            Self::Search => None,
        }
    }
}

impl App {
    /// Creates the state. Only for the outermost component.
    pub fn provide() -> Self {
        use_context_provider(|| {
            let mut settings = settings::load();
            Self {
                editor: Signal::new(Editor::new()),
                viewing: Signal::new(std::mem::take(&mut settings.viewing)),
                settings: Signal::new(settings),
                message: Signal::new(None),
                overlay: Signal::new(None),
                progress: Signal::new(0.0),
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
            viewing.places.narrow = NarrowPlace::Change;
        }
        self.viewing.set(viewing);
        match done.request {
            Some(Request::Open) => spawn_local(folder::open(self)),
            Some(Request::Save(part)) => spawn_local(folder::save(self, part)),
            Some(Request::SaveLayout) => {
                let viewing = self.viewing.peek().clone();
                self.settings.with_mut(|settings| settings.save_layout(&viewing));
            }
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
