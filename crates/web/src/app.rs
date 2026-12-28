use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use dioxus::html::input_data::MouseButton;
use dioxus::prelude::*;
use editor::{
    Appearance, Command, Done, Editor, Home, NarrowPlace, PartId, Problem, Request, Screen, Settings, Shelves, Viewing,
    When, command,
};
use futures_channel::oneshot;
use ldraw::{Colour, FileKey, Layer, Picture};
use tools::Setup;
use wasm_bindgen_futures::{JsFuture, spawn_local};

use crate::device;
use crate::folder::Place;
use crate::popover::{Menu, Popover};
use crate::review::Review;
use crate::views::theme_in_use;
use crate::{page, safety, settings, window};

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
    /// How much of the work for a tool is done, from 0 to 1.
    pub progress: Signal<f64>,
    /// What the left side shows.
    pub shelf: Signal<Shelf>,
    /// Where files are.
    pub shelves: Signal<Shelves<Place>>,
    /// Who waits until the places of files are there. Nothing once they are.
    pub starting: Signal<Option<Vec<oneshot::Sender<()>>>>,
    /// Files of the library that are on their way.
    pub asked: Signal<BTreeSet<FileKey>>,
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

/// What can be taken from the left side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shelf {
    /// Files.
    #[default]
    Parts,
    /// Files that parts are made of.
    Primitives,
    /// Colours.
    Colours,
}

/// Something to tell the user for a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// When it was told, in milliseconds.
    pub at: f64,
    /// The words.
    pub text: String,
    /// What helps as long as the shown part is what it was then: a command and the words on its button.
    pub offer: Option<Offer>,
    /// What was shown when it was told.
    pub when: Option<(PartId, When)>,
}

/// A command and the words on its button.
pub type Offer = (Command, &'static str);

/// The way to change a file that can only be looked at.
pub const SAVE_A_COPY: Offer = (command!("save-as"), "Save a copy");

/// What can lie over the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    /// The search for commands.
    Search,
    /// A menu beside its button.
    Popover(Popover),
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
    Form(Command, Reply<Done>),
}

impl Overlay {
    /// The menu beside a button that is open, if this is one.
    pub const fn menu(&self) -> Option<Menu> {
        match self {
            Self::Popover(popover) => Some(popover.menu),
            _ => None,
        }
    }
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
    /// Which of them it is.
    pub reply: Reply<usize>,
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

impl App {
    /// Creates the state. Only for the outermost component.
    pub fn provide() -> Self {
        use_context_provider(|| {
            let settings = settings::load();
            let mut editor = Editor::new();
            let first = window::first();
            (editor.today, editor.project) = (device::today, settings.project.clone());
            Self {
                editor: Signal::new(editor),
                viewing: Signal::new(settings.viewing.clone()),
                settings: Signal::new(settings),
                message: Signal::new(None),
                failures: Signal::new(settings::load_failures()),
                overlay: Signal::new(None),
                progress: Signal::new(0.0),
                shelf: Signal::new(Shelf::default()),
                shelves: Signal::new(Shelves::default()),
                starting: Signal::new(Some(Vec::new())),
                asked: Signal::new(BTreeSet::new()),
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
        self.told(result)
    }

    /// Changes the editor and tells the user what was done, with a way back if the part is different now.
    pub fn change_saying<T>(
        self,
        words: impl FnOnce(&T) -> String,
        change: impl FnOnce(&mut Editor) -> Result<T, Problem>,
    ) {
        let now = || self.editor.peek().now();
        let before = now();
        if let Some(done) = self.change(change) {
            self.tell(words(&done), (now() != before).then_some((command!("undo"), "Undo")));
        }
    }

    /// Tells the user something, with something that helps.
    fn tell(mut self, text: String, offer: Option<Offer>) {
        let when = self.editor.peek().now();
        self.message.set(Some(Message { at: js_sys::Date::now(), text, offer, when }));
    }

    /// Tells the user why something isn't possible.
    pub fn told<T>(self, result: Result<T, Problem>) -> Option<T> {
        let tell = |problem: Problem| {
            let offer = (problem == Problem::ReadOnly).then_some(SAVE_A_COPY);
            self.tell(problem.to_string(), offer);
        };
        result.map_err(tell).ok()
    }

    /// Tells the user something.
    pub fn say(self, text: impl Into<String>) {
        self.tell(text.into(), None);
    }

    /// Tells the user what went wrong, and keeps it to be read again.
    pub fn fail(mut self, text: impl ToString) {
        let text = text.to_string();
        tracing::warn!(text, "failed");
        self.failures.write().push(text.clone());
        self.say(text);
    }

    /// The same for something that may have worked.
    pub fn report<T>(self, result: Result<T, impl ToString>) -> Option<T> {
        result.map_err(|error| self.fail(error)).ok()
    }

    /// The same with what the failure means for the user.
    pub fn report_as<T>(self, meaning: &str, result: Result<T, impl fmt::Display>) -> Option<T> {
        result.map_err(|error| self.fail(format!("{meaning}: {error}"))).ok()
    }

    /// Begins to carry a file. The next view under the pointer shows it.
    pub fn pick_up(mut self, name: String, event: &PointerEvent) {
        if event.trigger_button() == Some(MouseButton::Primary) {
            // A finger would stay bound to where it began.
            page::release(event);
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
            self.viewing.write().main = colour;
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
    pub async fn fill(mut self, command: Command) -> Option<Done> {
        let (reply, told) = Reply::new();
        self.overlay.set(Some(Overlay::Form(command, reply)));
        told.await.ok()
    }

    /// Does what a command says, after asking for what it wants to know.
    pub fn run(self, command: Command) {
        if let Some(done) = self.begin(command) {
            soon(self.finish(done));
        }
    }

    /// The same for what is chosen in something that lies over the page, which goes.
    pub fn choose_command(mut self, command: Command) {
        self.overlay.set(None);
        self.run(command);
    }

    /// Does a command, and gives what the page has to do for it. Nothing if it can't be done here.
    pub fn begin(self, command: Command) -> Option<Done> {
        if window::asks_for(self, command) {
            return None;
        }
        let mut viewing = self.viewing.peek().clone();
        let done = self.change(|editor| editor.run(&mut viewing, command.id))?;
        self.look(viewing);
        Some(done)
    }

    /// The same with what the command has to know. Says why it couldn't be done.
    pub fn run_with(mut self, command: Command, setup: &Setup) -> Result<Done, Problem> {
        if window::asks_with(self, command, setup) {
            return Ok(Done::default());
        }
        let mut viewing = self.viewing.peek().clone();
        let done = self.editor.write().run_with(&mut viewing, command.id, setup)?;
        self.look(viewing);
        Ok(done)
    }

    /// The same for what is known already. Tells the user why it couldn't be done.
    pub fn run_at_once(self, command: Command, setup: &Setup) {
        if let Some(done) = self.told(self.run_with(command, setup)) {
            soon(self.finish(done));
        }
    }

    /// Looks at the parts like this after a command. A tool that waits for its settings is shown.
    fn look(mut self, mut viewing: Viewing) {
        if self.editor.peek().part().is_some_and(|part| part.trial().is_some()) {
            (viewing.places.right, viewing.places.tools) = (true, true);
            viewing.places.narrow = NarrowPlace::Change;
        }
        self.viewing.set(viewing);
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
            Request::Copy(text) => self.give(&text).await,
            Request::ChoosePicture => self.choose_picture().await,
            Request::EmbedPicture => self.embed_picture().await,
            Request::SavePictures(pictures) => {
                pictures.iter().for_each(|(name, content)| device::download(name, content))
            }
            Request::ChooseTones => {
                self.overlay.set(Popover::over(Menu::Tones, ".view-tools").map(Overlay::Popover));
            }
            Request::ConvertUnits => self.overlay.set(Popover::over(Menu::Units, ".status").map(Overlay::Popover)),
            Request::SaveLayout => {
                let viewing = self.viewing.peek().clone();
                self.settings.write().save_layout(&viewing);
            }
            Request::Export { part, name } => self.export(part, name).await,
            Request::CopyToUnofficial(part, with) => self.copy_to_unofficial(part, with).await,
            Request::NewProject(name) => self.new_project(name).await,
            Request::RenameProject(name) => self.rename_project(name).await,
            Request::Refer(renaming) => self.refer(&renaming).await,
            Request::Synchronise => {
                if let Some(found) = self.synchronise(true).await {
                    self.say(found);
                }
            }
            Request::Review { name, is_kept } => self.review(name, is_kept).await,
            Request::EndReview => self.end_review().await,
            Request::SaveSettings => settings::save_file(self),
            Request::LoadSettings => settings::load_file(self).await,
            Request::SavePalette => settings::save_palette(self),
            Request::LoadPalette => settings::load_palette(self).await,
            Request::ChooseColours => self.choose_colours().await,
            Request::UsualColours => self.usual_colours().await,
            Request::ChooseFolder(layer) => self.choose_folder(layer).await,
            Request::UsualLibraries => self.usual_libraries().await,
            Request::KeepLibrary => self.keep_library().await,
            Request::SecondWindow => window::open(self).await,
            Request::SwitchLight => {
                let appearance = if theme_in_use(self) == 0 { Appearance::Dark } else { Appearance::Light };
                self.settings.write().appearance = appearance;
            }
            Request::ResetSettings => settings::reset(self).await,
            Request::Set(..) | Request::ResizePalette(_) => {
                let answered = self.settings.write().answer(&request);
                if let Err(wrong) = answered {
                    self.say(wrong.to_string());
                }
            }
        }
        true
    }

    /// Gives a text to other programs.
    async fn give(self, text: &str) {
        let Some(window) = web_sys::window() else { return };
        if JsFuture::from(window.navigator().clipboard().write_text(text)).await.is_err() {
            self.say("Copied here, but the browser keeps it from other programs.");
        }
    }

    /// Gives a text to other programs, and says so.
    pub fn copy(self, text: String) {
        self.say("Copied");
        soon(async move { self.give(&text).await });
    }

    /// Lets the user choose a picture and shows it behind the part. The project gets a copy, so that it is there again
    /// the next time.
    async fn choose_picture(self) {
        let Some(file) = self.choose(".png").await else { return };
        let Some(picture) = Picture::read(&file.content) else {
            return self.fail(format!("{} can't be shown. Only simple PNG files can", file.name));
        };
        let home = Home::picture(Layer::Project, &file.name);
        let written = self.write_files(&[(home.clone(), file.content)], "The project").await;
        if self.report_as("The picture can't be kept", written) == Some(true) {
            self.change(|editor| editor.use_picture(&home, picture));
        }
    }

    /// Lets the user choose a picture and puts it into the text of the part.
    async fn embed_picture(self) {
        if let Some(file) = self.choose(".png").await {
            let mut viewing = self.viewing.peek().clone();
            let done = self.change(|editor| editor.embed_picture(&mut viewing, &file.name, &file.content));
            self.look(viewing);
            if let Some(message) = done.and_then(|done| done.message) {
                self.say(message);
            }
        }
    }
}

/// A part of how the user looks at parts. The component is made again only if this part changes, and not whenever a
/// camera moves.
pub fn use_viewing<T: Clone + PartialEq + 'static>(part: impl Fn(&Viewing) -> T + 'static) -> Memo<T> {
    let app = use_app();
    use_memo(move || part(&app.viewing.read()))
}

/// Goes on with something while the page is used. Whatever went wrong is told already.
pub fn soon<T>(work: impl Future<Output = T> + 'static) {
    spawn_local(async move { drop(work.await) });
}

/// The shared state.
pub fn use_app() -> App {
    use_context()
}
