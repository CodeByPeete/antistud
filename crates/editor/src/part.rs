use std::cell::Cell;
use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Document, FileKey, LineId};
use mesh::{Placement, VertexKey};
use serde::{Deserialize, Serialize};
use tools::{Grip, Output, Refusal, Selection, Setup, Tool};

use crate::history::{History, Moment, Step};

/// Names an open part for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartId(pub(crate) u32);

/// A part that is open.
#[derive(Debug)]
pub struct Part {
    id: PartId,
    name: String,
    file: Option<FileKey>,
    saved: Document,
    pub(crate) history: History,
    /// Goes up with every change, so that late answers can be told from fitting ones.
    pub(crate) version: u64,
    /// The point that was selected last. It may not be selected any more.
    pub(crate) last_point: Option<VertexKey>,
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
    /// Where the handles are and which way they point, if they don't follow what is selected.
    pub(crate) pivot: Option<Placement<Decimal>>,
    /// Where the handles are otherwise, and for which version of the part that was calculated.
    pub(crate) middle: Cell<Option<(u64, Placement<Decimal>)>>,
}

/// A tool that shows what it would do.
#[derive(Clone, Debug)]
pub struct Trial {
    /// The tool.
    pub tool: &'static Tool,
    /// Its settings.
    pub setup: Setup,
    /// What it said, and about which version of the part.
    pub(crate) outcome: Option<(u64, Result<Answer, Refusal>)>,
}

/// What a tool would do with the part as it is.
#[derive(Clone, Debug)]
pub struct Answer {
    /// What the tool says.
    pub output: Output,
    /// The part as it would be.
    pub document: Document,
    /// The lines that would be new or say something else.
    pub changed: BTreeSet<LineId>,
    /// The new ones among them.
    pub added: Vec<LineId>,
}

/// Something that is being moved.
#[derive(Clone, Debug)]
pub(crate) struct Drag {
    pub grip: Grip,
    pub start: Moment,
    /// Where the handles were.
    pub pivot: Placement<Decimal>,
    /// [`Part::pivot`] at that time.
    pub own_pivot: Option<Placement<Decimal>>,
    /// The lines that aren't selected and move along.
    pub followers: BTreeSet<LineId>,
    /// Whether it is somewhere else already, so that all of it is one step for undo.
    pub has_moved: bool,
}

impl Part {
    pub(crate) fn new(id: PartId, name: String, file: Option<FileKey>, document: Document) -> Self {
        Self {
            id,
            name,
            file,
            saved: document.clone(),
            history: History::new(document),
            version: 0,
            last_point: None,
            trial: None,
            drag: None,
            pivot: None,
            middle: Cell::new(None),
        }
    }

    /// Its lasting name in the program.
    pub const fn id(&self) -> PartId {
        self.id
    }

    /// The name of its file.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where it is in the library, if it has a place there.
    pub const fn file(&self) -> Option<&FileKey> {
        self.file.as_ref()
    }

    /// The part as it is now.
    pub const fn document(&self) -> &Document {
        &self.history.now().document
    }

    /// What is selected.
    pub const fn selection(&self) -> &Selection {
        &self.history.now().selection
    }

    /// What isn't shown and can't be selected in the views.
    pub const fn hidden(&self) -> &Selection {
        &self.history.now().hidden
    }

    /// Whether there are changes that aren't in the file yet.
    pub fn is_changed(&self) -> bool {
        !self.document().is_same(&self.saved) && *self.document() != self.saved
    }

    /// The tool that shows what it would do, if one does.
    pub const fn trial(&self) -> Option<&Trial> {
        self.trial.as_ref()
    }

    /// The answer of that tool, if it fits the part as it is now.
    pub fn answer(&self) -> Option<&Answer> {
        self.outcome()?.as_ref().ok()
    }

    /// Why that tool can't do anything with the part as it is now.
    pub fn refusal(&self) -> Option<&Refusal> {
        self.outcome()?.as_ref().err()
    }

    pub(crate) fn outcome(&self) -> Option<&Result<Answer, Refusal>> {
        let (version, outcome) = self.trial.as_ref()?.outcome.as_ref()?;
        (*version == self.version).then_some(outcome)
    }

    /// The lines that would be different if the user let go or accepted what a tool shows.
    pub fn preview(&self) -> Option<&BTreeSet<LineId>> {
        let dragged = self.drag.as_ref().filter(|drag| drag.has_moved).map(|drag| &drag.followers);
        dragged.or_else(|| self.answer().map(|answer| &answer.changed))
    }

    pub(crate) fn note_saved(&mut self, document: Document) {
        self.saved = document;
    }

    /// The one way in which a part changes.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        next.selection.keep_to(&next.document);
        next.hidden.keep_to(&next.document);
        self.history.change(next, step);
        self.version += 1;
    }

    /// Goes to another moment that was there before.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        self.drag = None;
        let went = go(&mut self.history);
        self.version += u64::from(went);
        went
    }
}
