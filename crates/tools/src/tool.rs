use std::fmt;

use ldraw::{Document, Edit, FileKey, Flattened, Library, LineId, Palette, Place, flatten};

use crate::settings::{Field, Settings, Setup, WrongSetting};
use crate::{Scope, Selection};

/// What a tool works on.
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// The part.
    pub document: &'a Document,
    /// Where the part itself is in the library, if it is there.
    pub file: Option<&'a FileKey>,
    /// The files it uses.
    pub library: &'a Library,
    /// The colours.
    pub palette: &'a Palette,
    /// What is selected.
    pub selection: &'a Selection,
    /// Where new lines go.
    pub place: Place,
    /// Told how much is done, from 0 to 1.
    pub progress: &'a dyn Fn(f32),
}

impl Input<'_> {
    /// Everything the part and its files draw.
    pub fn flattened(&self) -> Flattened {
        flatten(self.document, self.file, self.library)
    }

    /// Whether a scope includes something that comes with a line, or is `inside` the file the line refers to.
    pub fn is_in(&self, scope: Scope, line: LineId, inside: bool) -> bool {
        match scope {
            Scope::Everything => true,
            Scope::OwnLines => !inside,
            Scope::Selection => !inside && self.selection.lines.contains(&line),
        }
    }
}

/// How many of something a tool made or found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    /// How many.
    pub number: usize,
    /// The words for one and for several of them, for example `["edge", "edges"]`.
    pub words: [&'static str; 2],
}

impl fmt::Display for Count {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{} {}", self.number, self.words[usize::from(self.number != 1)])
    }
}

/// What is selected afterwards.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Select {
    /// The same as before, as far as it still exists.
    #[default]
    Same,
    /// All lines the tool added.
    Added,
    /// This.
    These(Selection),
}

/// What a tool answers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Output {
    /// The changes. They fit the part the tool was given.
    pub edit: Edit,
    /// What is selected afterwards.
    pub select: Select,
    /// What was made or found, the most important first.
    pub counts: Vec<Count>,
}

/// Why a tool can't do anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something has to be selected first; this says what.
    NeedsSelection(&'static str),
    /// A setting is wrong.
    Setting(WrongSetting),
}

impl fmt::Display for Refusal {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedsSelection(what) => write!(out, "Select {what} first"),
            Self::Setting(wrong) => wrong.fmt(out),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<WrongSetting> for Refusal {
    fn from(wrong: WrongSetting) -> Self {
        Self::Setting(wrong)
    }
}

/// The settings of a tool, which know how to do its work.
pub trait Operation: Settings {
    /// The lasting name of the tool.
    const ID: &'static str;
    /// What people read.
    const TITLE: &'static str;
    /// What it was called in the original program, to find it by.
    const FORMERLY: &'static [&'static str];

    /// Does the work.
    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal>;
}

/// An [`Operation`] of any type.
#[derive(Clone, Copy, Debug)]
pub struct Tool {
    /// Its lasting name.
    pub id: &'static str,
    /// What people read.
    pub title: &'static str,
    /// What it was called in the original program.
    pub formerly: &'static [&'static str],
    /// What can be set.
    pub fields: &'static [Field],
    usual: fn() -> Setup,
    run: fn(&Input<'_>, &Setup) -> Result<Output, Refusal>,
}

impl Tool {
    pub(crate) const fn of<O: Operation>() -> Self {
        Self {
            id: O::ID,
            title: O::TITLE,
            formerly: O::FORMERLY,
            fields: O::FIELDS,
            usual: || O::default().write(),
            run: |input, setup| O::read(setup)?.run(input),
        }
    }

    /// The usual value of every setting.
    pub fn usual_setup(&self) -> Setup {
        (self.usual)()
    }

    /// Does the work.
    pub fn run(&self, input: &Input<'_>, setup: &Setup) -> Result<Output, Refusal> {
        (self.run)(input, setup)
    }
}
