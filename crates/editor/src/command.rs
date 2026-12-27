mod add;
mod clipboard;
mod edit;
mod file;
mod handles;
mod pictures;
mod select;
mod view;

use tools::{TOOLS, Tool};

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
    /// Files.
    File,
    /// Changes in general.
    Edit,
    /// What is selected.
    Select,
    /// New shapes.
    Add,
    /// The handles, and moving with them.
    Handles,
    /// What is shown, and how.
    View,
    /// Tools that change the part.
    Tool,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Do(fn(&mut Editor, &mut Viewing) -> Result<Done, Problem>),
    Try(&'static Tool),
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
    /// Let the user choose parts and open them.
    Open,
    /// Write a part to its file.
    Save(PartId),
    /// Keep the arrangement of the page under a name.
    SaveLayout,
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
    let tool = |tool: &'static Tool| Command {
        id: tool.id,
        title: tool.title,
        formerly: tool.formerly,
        group: Group::Tool,
        keys: &[],
        ready: |editor| editor.part().is_some(),
        action: Action::Try(tool),
    };
    let groups = [
        file::COMMANDS,
        edit::COMMANDS,
        clipboard::COMMANDS,
        select::COMMANDS,
        add::COMMANDS,
        handles::COMMANDS,
        pictures::COMMANDS,
        view::COMMANDS,
        view::SWITCHES,
    ];
    groups.into_iter().flatten().copied().chain(TOOLS.iter().map(tool))
}

impl Command {
    /// Whether it would do something now.
    pub fn is_ready(&self, editor: &Editor) -> bool {
        (self.ready)(editor)
    }

    /// Whether what it switches is on, if it switches something.
    pub fn is_on(&self, editor: &Editor, viewing: &Viewing) -> Option<bool> {
        view::is_on(self.id, viewing).or_else(|| handles::is_on(self.id, editor, viewing))
    }
}

impl Editor {
    /// Does what a command says. A tool only shows what it would do, see [`Editor::apply_tool`].
    pub fn run(&mut self, viewing: &mut Viewing, id: &str) -> Result<Done, Problem> {
        tracing::debug!(id, "command");
        let command = commands().find(|command| command.id == id);
        match command.ok_or_else(|| Problem::UnknownCommand(id.to_owned()))?.action {
            Action::Do(action) => action(self, viewing),
            Action::Try(tool) => self.try_tool(tool).map(|()| Done::default()),
        }
    }
}
