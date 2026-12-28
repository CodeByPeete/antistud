mod add;
mod clipboard;
mod edit;
mod file;
mod handles;
mod pictures;
mod select;
mod text;
mod view;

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
    /// Whether what it switches or chooses is so, if it does that.
    on: Option<fn(&Viewing) -> bool>,
}

/// What a [`Command`] belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Files.
    File,
    /// What is written. The keys of these count only while somebody writes in the text, and there before all others.
    Text,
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
    /// Asks first.
    Ask(Form),
    /// Does it at once, but can be told more.
    With(Form),
    Try(&'static Tool),
}

/// What a command can be told before it does something. The types come from [`tools::settings!`].
#[derive(Clone, Copy, Debug)]
struct Form {
    fields: &'static [Field],
    /// What the fields say at first.
    usual: fn(&Editor, &Viewing) -> Setup,
    /// Gets a value for every field.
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
    /// Let the user choose parts and open them.
    Open,
    /// Write a part to its file.
    Save(PartId),
    /// Give this text to other programs.
    Copy(String),
    /// Let the user choose a picture file and give it to [`Editor::use_picture`].
    ChoosePicture,
    /// Let the user see a length in every unit.
    ConvertUnits,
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

const fn always(_: &Editor) -> bool {
    true
}

fn has_part(editor: &Editor) -> bool {
    editor.part().is_some()
}

fn has_selection(editor: &Editor) -> bool {
    editor.part().is_some_and(|part| !part.selection().is_empty())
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
        on: None,
    };
    let groups = [
        file::COMMANDS,
        edit::COMMANDS,
        text::COMMANDS,
        clipboard::COMMANDS,
        select::COMMANDS,
        select::AIMS,
        select::SWITCHES,
        add::COMMANDS,
        add::SWITCHES,
        handles::COMMANDS,
        handles::SWITCHES,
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

    /// Whether what it switches or chooses is so, if it does that.
    pub fn is_on(&self, viewing: &Viewing) -> Option<bool> {
        self.on.map(|is_on| is_on(viewing))
    }

    /// Whether it wants to know something before it does anything.
    pub const fn asks(&self) -> bool {
        matches!(self.action, Action::Ask(_))
    }

    /// The values it can be given.
    pub const fn fields(&self) -> &'static [Field] {
        match &self.action {
            Action::Do(_) => &[],
            Action::Ask(form) | Action::With(form) => form.fields,
            Action::Try(tool) => tool.fields,
        }
    }

    /// The values it takes where it is given none.
    pub fn usual_setup(&self, editor: &Editor, viewing: &Viewing) -> Setup {
        match &self.action {
            Action::Do(_) => Setup::new(),
            Action::Ask(form) | Action::With(form) => (form.usual)(editor, viewing),
            Action::Try(tool) => editor.begin(viewing, tool),
        }
    }
}

impl Editor {
    /// Does what a command says, with its usual values. A tool only shows what it would do, see
    /// [`Editor::apply_tool`].
    pub fn run(&mut self, viewing: &mut Viewing, id: &str) -> Result<Done, Problem> {
        self.run_with(viewing, id, &Setup::new())
    }

    /// Like [`Editor::run`], with values for some of [`Command::fields`].
    pub fn run_with(&mut self, viewing: &mut Viewing, id: &str, values: &Setup) -> Result<Done, Problem> {
        tracing::debug!(id, "command");
        let command = commands().find(|command| command.id == id);
        let command = command.ok_or_else(|| Problem::UnknownCommand(id.to_owned()))?;
        if let Some(id) = values.keys().find(|id| !command.fields().iter().any(|field| field.id == *id)) {
            return Err(WrongSetting { id: id.clone() }.into());
        }
        match command.action {
            Action::Do(action) => action(self, viewing),
            Action::Ask(form) | Action::With(form) => {
                let mut setup = (form.usual)(self, viewing);
                setup.extend(values.clone());
                (form.run)(self, viewing, &setup)
            }
            Action::Try(tool) => {
                self.try_tool(viewing, tool)?;
                values.iter().try_for_each(|(field, value)| self.set(viewing, field, value))?;
                Ok(Done::default())
            }
        }
    }
}
