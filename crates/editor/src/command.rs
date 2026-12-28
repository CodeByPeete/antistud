mod edit;
mod file;
mod select;
mod text;
mod view;

use ldraw::Layer;
pub use text::counted;
use tools::{Field, Setup, TOOLS, Tool, WrongSetting};

use crate::{Editor, PartId, Problem, Viewing};

/// Something the user can do. Menus, buttons, search, keys, the command line and agents all use this one list, see
/// [`commands`].
#[derive(Clone, Copy, Debug)]
pub struct Command {
    /// Its lasting name.
    pub id: &'static str,
    /// What people read.
    pub title: &'static str,
    /// What it was called in the original program, to find it by.
    pub formerly: &'static [&'static str],
    /// What it belongs to.
    pub group: Group,
    /// The usual keys, for example `Ctrl+Shift+Z`.
    pub keys: &'static [&'static str],
    ready: fn(&Editor) -> bool,
    action: Action,
}

/// What a [`Command`] belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Parts, projects and their files.
    File,
    /// The program itself: its windows, settings, colours and help.
    Program,
    /// What is written. The keys of these count only while somebody writes in the text, and there before all others.
    Text,
    /// Changes in general.
    Edit,
    /// What is selected.
    Select,
    /// What is shown, and how.
    View,
    /// Tools that change the part.
    Tool,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Do(fn(&mut Editor, &mut Viewing) -> Result<Done, Problem>),
    /// Something that only the program around the editor can do.
    Page(&'static Request),
    Ask(Form),
    Try(&'static Tool),
}

/// A command that needs to know something first.
#[derive(Clone, Copy, Debug)]
struct Form {
    fields: &'static [Field],
    /// What is filled in for the user.
    usual: fn(&Editor) -> Setup,
    run: fn(&mut Editor, &mut Viewing, &Setup) -> Result<Done, Problem>,
}

/// What came of a [`Command`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// What to tell the user, if it can't be seen anyway.
    pub message: Option<String>,
    /// What only the program around the editor can do.
    pub request: Option<Request>,
}

/// Something that needs files, a clipboard or another part of the system around the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Ask for the settings of a command, see [`Command::fields`], and give them to [`Editor::run_with`].
    Ask(&'static str),
    /// Show something that lies over the page.
    Show(Screen),
    /// Let the user choose files and open them.
    Open,
    /// Write parts to their files.
    Save(Vec<PartId>),
    /// Close a part, after asking about what isn't saved.
    Close(PartId),
    /// Give away a part with all files it needs, as an archive.
    Export {
        /// The part.
        part: PartId,
        /// How the archive is called, if somebody chose that.
        name: Option<String>,
    },
    /// Copy a part to the unofficial library.
    CopyToUnofficial(PartId, Copying),
    /// Begin a project with this name.
    NewProject(String),
    /// Give the project another name.
    RenameProject(String),
    /// Look again what is in the folders.
    Synchronise,
    /// Take a part that waits for its release, with all its files, to look at it.
    Review {
        /// Its file name.
        name: String,
        /// Whether its files are kept as a project.
        is_kept: bool,
    },
    /// Go back to the project from before the review.
    EndReview,
    /// Give a preference this value.
    Set(&'static str, String),
    /// Give a preference its next value.
    Toggle(&'static str),
    /// Give all preferences their usual values.
    ResetSettings,
    /// Write all settings to a file.
    SaveSettings,
    /// Read settings from a file, also from one of the original program.
    LoadSettings,
    /// Write the own colours to a file.
    SavePalette,
    /// Read own colours from a file.
    LoadPalette,
    /// Have so many own colours.
    ResizePalette(u8),
    /// Let the user choose a file with the definitions of all colours.
    ChooseColours,
    /// Use the colours of the library again.
    UsualColours,
    /// Let the user choose a folder for a layer, in place of what is there usually.
    ChooseFolder(Layer),
    /// Use the libraries that are there usually again.
    UsualLibraries,
    /// Keep the whole library on the device.
    KeepLibrary,
    /// Show the same parts in a second window.
    SecondWindow,
}

/// What can lie over the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// All settings.
    Settings,
    /// All commands with their keys, which can be changed.
    Keys,
    /// The most important keys on one page.
    Help,
    /// What this program is and who made it.
    About,
    /// What went wrong until now.
    Messages,
    /// Files and projects that were open before.
    Recent,
    /// All colours as a table.
    Colours,
}

tools::choice! {
    /// What goes to the unofficial library together with a part.
    pub enum Copying {
        /// Nothing.
        Alone = "nothing", "nothing else";
        /// All files it needs.
        WithNeeded = "needed", "the files it needs";
        /// All files it needs, and all that need it.
        WithRelated = "related", "the files it needs and those that need it";
    }
}

impl Done {
    fn said(message: impl Into<String>) -> Self {
        Self { message: Some(message.into()), request: None }
    }

    const fn asked(request: Request) -> Self {
        Self { message: None, request: Some(request) }
    }
}

/// Everything the user can do.
pub fn commands() -> impl Iterator<Item = Command> {
    let tool = |tool: &'static Tool| {
        let command = Command::new(Group::Tool, tool.id, tool.title, Action::Try(tool));
        command.was(tool.formerly).when(|editor| editor.part().is_some())
    };
    let groups = [file::COMMANDS, edit::COMMANDS, text::COMMANDS, select::COMMANDS, view::COMMANDS];
    groups.into_iter().flatten().copied().chain(TOOLS.iter().map(tool))
}

impl Command {
    const fn new(group: Group, id: &'static str, title: &'static str, action: Action) -> Self {
        Self { id, title, formerly: &[], group, keys: &[], ready: |_| true, action }
    }

    const fn was(self, formerly: &'static [&'static str]) -> Self {
        Self { formerly, ..self }
    }

    const fn on(self, keys: &'static [&'static str]) -> Self {
        Self { keys, ..self }
    }

    const fn when(self, ready: fn(&Editor) -> bool) -> Self {
        Self { ready, ..self }
    }

    /// What it needs to know: the settings of a tool, or a few questions.
    pub const fn fields(&self) -> &'static [Field] {
        match self.action {
            Action::Do(_) | Action::Page(_) => &[],
            Action::Ask(form) => form.fields,
            Action::Try(tool) => tool.fields,
        }
    }

    /// What is filled in for the user.
    pub fn usual_setup(&self, editor: &Editor) -> Setup {
        match self.action {
            Action::Do(_) | Action::Page(_) => Setup::default(),
            Action::Ask(form) => (form.usual)(editor),
            Action::Try(tool) => tool.usual_setup(),
        }
    }

    /// Whether only the window that has the files and the past can do it, see [`Mirror`](crate::Mirror).
    pub fn needs_first_window(&self) -> bool {
        self.group == Group::File || matches!(self.id, "undo" | "redo")
    }

    /// Whether it would do something now.
    pub fn is_ready(&self, editor: &Editor) -> bool {
        (self.ready)(editor)
    }
}

impl Editor {
    /// Does what a command says. A tool only shows what it would do, see [`Editor::apply_tool`]. A command that has to
    /// know something asks for it, see [`Request::Ask`].
    pub fn run(&mut self, viewing: &mut Viewing, id: &str) -> Result<Done, Problem> {
        tracing::debug!(id, "command");
        match named(id)?.action {
            Action::Do(action) => action(self, viewing),
            Action::Page(request) => Ok(Done::asked(request.clone())),
            Action::Ask(_) => Ok(Done::asked(Request::Ask(named(id)?.id))),
            Action::Try(tool) => self.try_tool(tool).map(|()| Done::default()),
        }
    }

    /// Does what a command says, with everything it has to know. What is missing in `setup` has its usual value.
    pub fn run_with(&mut self, viewing: &mut Viewing, id: &str, setup: &Setup) -> Result<Done, Problem> {
        let command = named(id)?;
        if let Some(unknown) = setup.keys().find(|id| !command.fields().iter().any(|field| field.id == **id)) {
            return Err(WrongSetting { id: unknown.clone() }.into());
        }
        if let Action::Ask(form) = command.action {
            let mut all = (form.usual)(self);
            all.extend(setup.clone());
            return (form.run)(self, viewing, &all);
        }
        let done = self.run(viewing, id)?;
        setup.iter().try_for_each(|(field, value)| self.set(field, value))?;
        Ok(done)
    }
}

fn named(id: &str) -> Result<Command, Problem> {
    commands().find(|command| command.id == id).ok_or_else(|| Problem::UnknownCommand(id.to_owned()))
}
