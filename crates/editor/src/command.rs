use std::collections::BTreeSet;

use ldraw::{Change, Drawn};
use tools::{Select, Selection, TOOLS, Tool};

use crate::{Editor, Part, PartId, Problem, Step};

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
    /// Tools that change the part.
    Tool,
}

#[derive(Clone, Copy, Debug)]
enum Action {
    Do(fn(&mut Editor) -> Result<Done, Problem>),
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
}

impl Done {
    fn said(message: impl Into<String>) -> Self {
        Self { message: Some(message.into()), request: None }
    }

    const fn asked(request: Request) -> Self {
        Self { message: None, request: Some(request) }
    }
}

const COMMANDS: &[Command] = &[
    Command {
        id: "open",
        title: "Open",
        formerly: &["Open DAT File"],
        group: Group::File,
        keys: &["Ctrl+O"],
        ready: |_| true,
        action: Action::Do(|_| Ok(Done::asked(Request::Open))),
    },
    Command {
        id: "save",
        title: "Save",
        formerly: &[],
        group: Group::File,
        keys: &["Ctrl+S"],
        ready: |editor| editor.part().is_some_and(Part::is_changed),
        action: Action::Do(|editor| Ok(Done::asked(Request::Save(editor.part().ok_or(Problem::NoPart)?.id())))),
    },
    Command {
        id: "undo",
        title: "Undo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_undo()),
        action: Action::Do(|editor| travel(editor, true)),
    },
    Command {
        id: "redo",
        title: "Redo",
        formerly: &[],
        group: Group::Edit,
        keys: &["Ctrl+Y", "Ctrl+Shift+Z"],
        ready: |editor| editor.part().is_some_and(|part| part.history.can_redo()),
        action: Action::Do(|editor| travel(editor, false)),
    },
    Command {
        id: "delete",
        title: "Delete",
        formerly: &["Delete Selection"],
        group: Group::Edit,
        keys: &["Delete"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().lines.is_empty()),
        action: Action::Do(delete),
    },
    Command {
        id: "select-all",
        title: "Select everything",
        formerly: &["Select All"],
        group: Group::Select,
        keys: &["Ctrl+A"],
        ready: |editor| editor.part().is_some(),
        action: Action::Do(select_all),
    },
    Command {
        id: "select-nothing",
        title: "Select nothing",
        formerly: &["Deselect All"],
        group: Group::Select,
        keys: &["Escape"],
        ready: |editor| editor.part().is_some_and(|part| !part.selection().is_empty()),
        action: Action::Do(|editor| editor.select(Selection::default()).map(|()| Done::default())),
    },
];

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
    COMMANDS.iter().copied().chain(TOOLS.iter().map(tool))
}

impl Command {
    /// Whether it would do something now.
    pub fn is_ready(&self, editor: &Editor) -> bool {
        (self.ready)(editor)
    }
}

impl Editor {
    /// Does what a command says. A tool only shows what it would do, see [`Editor::apply_tool`].
    pub fn run(&mut self, id: &str) -> Result<Done, Problem> {
        tracing::debug!(id, "command");
        let command = commands().find(|command| command.id == id);
        match command.ok_or_else(|| Problem::UnknownCommand(id.to_owned()))?.action {
            Action::Do(action) => action(self),
            Action::Try(tool) => self.try_tool(tool).map(|()| Done::default()),
        }
    }
}

fn travel(editor: &mut Editor, back: bool) -> Result<Done, Problem> {
    let went = editor.part_mut()?.travel(|history| if back { history.undo() } else { history.redo() });
    let nothing = if back { "Nothing to undo" } else { "Nothing to redo" };
    Ok(if went { Done::default() } else { Done::said(nothing) })
}

fn delete(editor: &mut Editor) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let lines = &part.selection().lines;
    if lines.is_empty() {
        return Err(Problem::NothingSelected);
    }
    let edit = lines.iter().map(|id| Change::Remove(*id)).collect();
    editor.edit(&edit, Select::These(Selection::default()), Step::New)?;
    Ok(Done::default())
}

fn select_all(editor: &mut Editor) -> Result<Done, Problem> {
    let part = editor.part().ok_or(Problem::NoPart)?;
    let drawn = part.document().lines().filter(|line| Drawn::of(line.meaning()).is_some());
    let lines: BTreeSet<_> = drawn.map(|line| line.id()).collect();
    editor.select(Selection { lines, ..Selection::default() })?;
    Ok(Done::default())
}
