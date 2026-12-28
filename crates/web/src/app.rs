use dioxus::prelude::*;
use editor::{Command, Editor, NarrowPlace, PartId, Problem, Request, Settings, Viewing};
use ldraw::{Document, Found};
use tools::Setup;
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
    /// What the left side shows.
    pub shelf: Signal<Shelf>,
}

/// What can be taken from the left side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    /// Files.
    #[default]
    Parts,
    /// Colours.
    Colours,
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
#[derive(Clone, Copy, Debug)]
pub enum Overlay {
    /// The search for commands.
    Search,
    /// What a command wants to know before it does something.
    Ask(Command),
    /// A menu beside its button.
    Popover(Popover),
}

impl Overlay {
    /// The menu that is open, if this is one.
    pub const fn menu(self) -> Option<Menu> {
        match self {
            Self::Popover(popover) => Some(popover.menu),
            Self::Search | Self::Ask(_) => None,
        }
    }
}

impl App {
    /// Creates the state. Only for the outermost component.
    pub fn provide() -> Self {
        use_context_provider(|| {
            let mut settings = settings::load();
            let mut editor = Editor::new();
            editor.today = settings::today;
            Self {
                editor: Signal::new(editor),
                viewing: Signal::new(std::mem::take(&mut settings.viewing)),
                settings: Signal::new(settings),
                message: Signal::new(None),
                overlay: Signal::new(None),
                progress: Signal::new(0.0),
                shelf: Signal::new(Shelf::default()),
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

    /// Does what a command says, after asking for what it wants to know.
    pub fn run(mut self, id: &str) {
        let asks = editor::commands().find(|command| command.id == id && command.asks());
        match asks {
            Some(command) => self.overlay.set(Some(Overlay::Ask(command))),
            None => self.run_with(id, &Setup::new()),
        }
    }

    /// Does what a command says with some values, and what it asks the page for.
    pub fn run_with(mut self, id: &str, values: &Setup) {
        let mut viewing = self.viewing.peek().clone();
        let Some(done) = self.change(|editor| editor.run_with(&mut viewing, id, values)) else { return };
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
            Some(Request::Copy(text)) => spawn_local(give(self, text)),
            Some(Request::ChoosePicture) => spawn_local(folder::choose_picture(self)),
            Some(Request::ConvertUnits) => {
                self.overlay.set(Popover::over(Menu::Units, ".status").map(Overlay::Popover));
            }
            Some(Request::SaveLayout) => {
                let viewing = self.viewing.peek().clone();
                self.settings.with_mut(|settings| settings.save_layout(&viewing));
            }
            None => {}
        }
    }

    /// Gives a text to other programs, and says so.
    pub fn copy(self, text: String) {
        self.say("Copied");
        spawn_local(give(self, text));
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

/// Gives a text to other programs.
async fn give(app: App, text: String) {
    let Some(window) = web_sys::window() else { return };
    if wasm_bindgen_futures::JsFuture::from(window.navigator().clipboard().write_text(&text)).await.is_err() {
        app.say("Copied here, but the browser keeps it from other programs.");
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
