/// Commands of a group. Each one is a row: its name, its title, what it was called in the original program, its keys,
/// when it can be used, and its [`Action`].
macro_rules! table {
    ($group:ident; $($id:literal $title:literal $formerly:tt $keys:tt $ready:expr, $action:expr;)*) => {
        pub(super) const COMMANDS: &[Command] = &[$(Command {
            id: $id,
            title: $title,
            formerly: &$formerly,
            group: Group::$group,
            keys: &$keys,
            ready: $ready,
            action: $action,
        },)*];
    };
}

/// Chooses one of several things: `|viewing| place => value`. Without a value it changes whether something is so.
macro_rules! choose {
    (|$viewing:ident| $place:expr) => {
        choose!(@ |$viewing| $place, $place = !$place)
    };
    (|$viewing:ident| $place:expr => $value:expr) => {
        choose!(@ |$viewing| $place == $value, $place = $value)
    };
    (@ |$viewing:ident| $is_on:expr, $change:expr) => {
        Choose {
            is_on: |$viewing| $is_on,
            choose: |_, $viewing| {
                $change;
                Ok(())
            },
        }
    };
}

/// What a command can be told, as settings of some type: what they say at first, and what is done with them.
macro_rules! form {
    ($settings:ty, $usual:expr, $run:expr) => {
        Form {
            fields: <$settings>::FIELDS,
            usual: |viewing| {
                let usual: fn(&Viewing) -> $settings = $usual;
                usual(viewing).write()
            },
            run: |editor, viewing, setup| {
                let run: fn(&mut Editor, &mut Viewing, $settings) -> Result<Done, Problem> = $run;
                run(editor, viewing, <$settings>::read(setup)?)
            },
        }
    };
}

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
    /// Has nothing to tell, as one sees what it did.
    Edit(fn(&mut Editor, &mut Viewing) -> Result<(), Problem>),
    /// Only changes how the user looks at parts.
    Look(fn(&mut Viewing)),
    /// Chooses or switches something. See [`choose!`].
    Choose {
        is_on: fn(&Viewing) -> bool,
        choose: fn(&mut Editor, &mut Viewing) -> Result<(), Problem>,
    },
    /// Asks first.
    Ask(Form),
    /// Does it at once, but can be told more.
    With(Form),
    Try(&'static Tool),
}

/// What a command can be told before it does something. Made by [`form!`] from [`tools::settings!`].
#[derive(Clone, Copy, Debug)]
struct Form {
    fields: &'static [Field],
    /// What the fields say at first.
    usual: fn(&Viewing) -> Setup,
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
    };
    let groups = [
        file::COMMANDS,
        edit::COMMANDS,
        text::COMMANDS,
        clipboard::COMMANDS,
        select::COMMANDS,
        add::COMMANDS,
        handles::COMMANDS,
        pictures::COMMANDS,
        view::COMMANDS,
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
        if let Action::Choose { is_on, .. } = self.action { Some(is_on(viewing)) } else { None }
    }

    /// Whether it wants to know something before it does anything.
    pub const fn asks(&self) -> bool {
        matches!(self.action, Action::Ask(_))
    }

    /// The values it can be given.
    pub const fn fields(&self) -> &'static [Field] {
        match &self.action {
            Action::Do(_) | Action::Edit(_) | Action::Look(_) | Action::Choose { .. } => &[],
            Action::Ask(form) | Action::With(form) => form.fields,
            Action::Try(tool) => tool.fields,
        }
    }

    /// The values it takes where it is given none.
    pub fn usual_setup(&self, viewing: &Viewing) -> Setup {
        match &self.action {
            Action::Ask(form) | Action::With(form) => (form.usual)(viewing),
            Action::Try(tool) => tool.usual_setup(),
            _ => Setup::new(),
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
            Action::Do(run) => run(self, viewing),
            Action::Edit(run) | Action::Choose { choose: run, .. } => run(self, viewing).map(|()| Done::default()),
            Action::Look(look) => {
                look(viewing);
                Ok(Done::default())
            }
            Action::Ask(form) | Action::With(form) => {
                let mut setup = (form.usual)(viewing);
                setup.extend(values.clone());
                (form.run)(self, viewing, &setup)
            }
            Action::Try(tool) => {
                self.try_tool(tool)?;
                values.iter().try_for_each(|(field, value)| self.set(field, value))?;
                Ok(Done::default())
            }
        }
    }
}
