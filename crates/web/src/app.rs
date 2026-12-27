use std::cell::Cell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{Done, Editor, Problem, Request, Screen, Settings, Shelves, Viewing};
use futures_channel::oneshot;
use ldraw::Colour;
use tools::Setup;
use wasm_bindgen_futures::spawn_local;

use crate::folder::{Picked, Place};
use crate::review::Review;
use crate::{safety, settings, window};

/// Shared content that counts as different only if it is another one.
#[derive(Clone)]
pub struct Same<T>(pub Arc<T>);

impl<T> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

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
    /// What went wrong since the page was opened, and the last time.
    pub failures: Signal<Vec<String>>,
    /// What lies over the page.
    pub overlay: Signal<Option<Overlay>>,
    /// Where files are.
    pub shelves: Signal<Shelves<Place>>,
    /// The files that were opened alone.
    pub picked: Signal<Rc<Picked>>,
    /// The part of somebody else that is looked at.
    pub review: Signal<Option<Review>>,
    /// A file that somebody carries from the left side to a view.
    pub carried: Signal<Option<String>>,
    /// Keeps copies of what isn't saved.
    pub keeper: Signal<safety::Shared>,
    /// The name of this window, or for a second window that of the first one.
    pub session: Signal<String>,
    /// Whether another window has the files and the past of the parts.
    pub is_second: bool,
    /// Whether there is no graphics chip to draw with.
    pub is_blind: Signal<bool>,
    /// The way to the other window.
    pub link: Signal<window::Shared>,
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
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    /// The search for commands.
    Search,
    /// What can be done with files.
    Menu,
    /// One of the screens that commands show.
    Screen(Screen),
    /// One setting, by its name.
    Setting(&'static str),
    /// A text of the library: its heading and its file.
    Text(&'static str, &'static str),
    /// Something that has to be answered first.
    Question(Question),
    /// The settings of a command that has to know something first.
    Form(&'static str, Reply<Done>),
}

/// Something that only the user can decide.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// What it is about.
    pub title: String,
    /// What happens with each answer.
    pub text: String,
    /// The answers. The first one is what most people want.
    pub answers: Vec<&'static str>,
    reply: Reply<usize>,
}

/// Where an answer goes. It can be given once; without one, whoever asked knows that nobody wants to answer.
#[derive(Clone)]
pub struct Reply<T>(Rc<Cell<Option<oneshot::Sender<T>>>>);

impl<T> fmt::Debug for Reply<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Reply")
    }
}

impl<T> Reply<T> {
    fn new() -> (Self, oneshot::Receiver<T>) {
        let (tell, told) = oneshot::channel();
        (Self(Rc::new(Cell::new(Some(tell)))), told)
    }

    pub fn give(&self, answer: T) {
        if let Some(tell) = self.0.take() {
            drop(tell.send(answer));
        }
    }
}

impl<T> PartialEq for Reply<T> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Question {
    pub fn answer(&self, at: usize) {
        self.reply.give(at);
    }
}

impl App {
    /// Creates the state. Only for the outermost component.
    pub fn provide() -> Self {
        use_context_provider(|| {
            let settings = settings::load();
            let mut editor = Editor::new();
            let first = window::first();
            editor.author = settings.author.clone();
            Self {
                editor: Signal::new(editor),
                viewing: Signal::new(Viewing { places: settings.places, ..Viewing::default() }),
                settings: Signal::new(settings),
                message: Signal::new(None),
                failures: Signal::new(settings::load_failures()),
                overlay: Signal::new(None),
                shelves: Signal::new(Shelves::default()),
                picked: Signal::new(Rc::default()),
                review: Signal::new(None),
                carried: Signal::new(None),
                keeper: Signal::new(Rc::default()),
                is_second: first.is_some(),
                session: Signal::new(first.unwrap_or_else(safety::new_session)),
                is_blind: Signal::new(false),
                link: Signal::new(Rc::default()),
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

    /// Tells the user what went wrong, and keeps it to be read again.
    pub fn fail(mut self, text: impl ToString) {
        let text = text.to_string();
        tracing::warn!(text, "failed");
        self.failures.write().push(text.clone());
        self.say(text);
    }

    /// Begins to carry a file. The next view under the pointer shows it.
    pub fn pick_up(mut self, name: String, event: &PointerEvent) {
        if event.trigger_button() == Some(MouseButton::Primary) {
            // A finger would stay bound to where it began.
            crate::controls::release_pointer(event);
            self.carried.set(Some(name));
        }
    }

    /// Uses a colour: for what is selected, or else to show the part in.
    pub fn take_colour(mut self, colour: Colour) {
        self.editor.write().colour = colour;
        let is_held = self.editor.peek().part().is_some_and(|part| !part.selection().lines.is_empty());
        if is_held {
            self.change(|editor| editor.colour_selection(colour));
        } else {
            self.viewing.with_mut(|viewing| viewing.display.main = colour);
        }
    }

    /// Lets the user decide. Nothing if they don't want to.
    pub async fn ask(mut self, title: &str, text: impl Into<String>, answers: &[&'static str]) -> Option<usize> {
        let (reply, told) = Reply::new();
        let question = Question { title: title.to_owned(), text: text.into(), answers: answers.to_vec(), reply };
        self.overlay.set(Some(Overlay::Question(question)));
        told.await.ok()
    }

    /// Asks for what a command has to know and does it. Nothing if the user doesn't want to.
    pub async fn fill(mut self, command: &'static str) -> Option<Done> {
        let (reply, told) = Reply::new();
        self.overlay.set(Some(Overlay::Form(command, reply)));
        told.await.ok()
    }

    /// Does what a command says, and what it asks the page for.
    pub fn run(self, id: &str) {
        if window::asks_for(self, id) {
            return;
        }
        self.run_as(|editor, viewing| editor.run(viewing, id));
    }

    /// The same with what the command has to know. Says why it couldn't be done.
    pub fn run_with(mut self, id: &str, setup: &Setup) -> Result<Done, Problem> {
        if window::asks_with(self, id, setup) {
            return Ok(Done::default());
        }
        let mut viewing = self.viewing.peek().clone();
        let done = self.editor.write().run_with(&mut viewing, id, setup)?;
        self.viewing.set(viewing);
        Ok(done)
    }

    fn run_as(mut self, run: impl FnOnce(&mut Editor, &mut Viewing) -> Result<Done, Problem>) {
        let mut viewing = self.viewing.peek().clone();
        let Some(done) = self.change(|editor| run(editor, &mut viewing)) else { return };
        if self.editor.peek().part().is_some_and(|part| part.trial().is_some()) {
            (viewing.places.right, viewing.places.tools) = (true, true);
        }
        self.viewing.set(viewing);
        spawn_local(async move {
            // Whoever refused knows it.
            self.finish(done).await;
        });
    }

    /// Does what a command asks the page for. Says whether that was possible.
    pub async fn finish(mut self, done: Done) -> bool {
        if let Some(message) = done.message {
            self.say(message);
        }
        let Some(request) = done.request else { return true };
        match request {
            Request::Ask(command) => match self.fill(command).await {
                Some(done) => return Box::pin(self.finish(done)).await,
                None => return false,
            },
            Request::Show(screen) => self.overlay.set(Some(Overlay::Screen(screen))),
            Request::Open => self.open().await,
            Request::Save(parts) => return self.save(parts).await,
            Request::Close(part) => return self.close(part).await,
            Request::Export { part, name } => self.export(part, name).await,
            Request::CopyToUnofficial(part, with) => self.copy_to_unofficial(part, with).await,
            Request::NewProject(name) => self.new_project(name).await,
            Request::RenameProject(name) => self.rename_project(name).await,
            Request::OpenProject => self.overlay.set(Some(Overlay::Screen(Screen::Recent))),
            Request::Synchronise => self.synchronise(true).await,
            Request::Review { name, is_kept } => self.review(name, is_kept).await,
            Request::EndReview => self.end_review().await,
            Request::SaveSettings => settings::save_file(self),
            Request::LoadSettings => settings::load_file(self).await,
            Request::SavePalette => settings::save_palette(self),
            Request::LoadPalette => settings::load_palette(self).await,
            Request::ChooseColours => self.choose_colours().await,
            Request::UsualColours => self.usual_colours().await,
            Request::ChooseFolder(layer) => self.choose_folder(layer).await,
            Request::UsualFolder(layer) => self.usual_folder(layer).await,
            Request::KeepLibrary => self.keep_library().await,
            Request::SecondWindow => window::open(self).await,
            Request::ResetSettings => settings::reset(self).await,
            Request::Set(..) | Request::Toggle(_) | Request::ResizePalette(_) => {
                let answered = self.settings.write().answer(&request);
                if let Err(wrong) = answered {
                    self.say(wrong.to_string());
                }
            }
        }
        true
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
