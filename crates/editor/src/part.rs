use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Document, FileKey, LineId, Point};
use mesh::Placement;
use serde::{Deserialize, Serialize};
use tools::{Grip, Output, Selection, Setup, Tool, pivot};

use crate::Contents;
use crate::carrying::{Carried, Carry};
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
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
    /// Where the handles are and which way they point, if they don't follow what is selected.
    pub(crate) pivot: Option<Placement<Decimal>>,
    /// The middle of what is selected, and for which version of the part that was calculated.
    pub(crate) middle: Cell<Option<(u64, Point)>>,
    /// What it is made of, and the lines where that was found.
    contents: RefCell<(Document, Rc<Contents>)>,
}

/// A tool that shows what it would do.
#[derive(Clone, Debug)]
pub struct Trial {
    /// The tool.
    pub tool: &'static Tool,
    /// Its settings.
    pub setup: Setup,
    /// Its answer, once it is there.
    pub answer: Option<Answer>,
}

/// What a tool would do with the part as it is.
#[derive(Clone, Debug)]
pub struct Answer {
    /// Which version of the part it fits.
    pub(crate) version: u64,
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
    /// The middle of what is selected at that time, if it was known and all of it moves.
    pub middle: Option<Point>,
    /// The lines that aren't selected and move along.
    pub followers: BTreeSet<LineId>,
    /// What only changes its place.
    pub carried: Arc<Carried>,
    /// Where it is now, seen from where it was.
    pub by: Placement<Decimal>,
    /// Whether it was somewhere else since it was grabbed.
    pub has_moved: bool,
}

impl Drag {
    /// Where the handles are now.
    pub fn pivot(&self) -> Placement<Decimal> {
        pivot::carried(&self.pivot, &self.by)
    }

    /// How that is drawn which only changes its place. Nothing before it moves, as then all is there already, and nothing
    /// if it is mirrored or flat, as that changes the form.
    pub fn carry(&self) -> Option<Carry<'_>> {
        let by: Placement = self.by.to();
        let is_form_kept = self.has_moved && by.matrix.determinant() > 0.0;
        is_form_kept.then_some(Carry {
            what: &self.carried,
            start: &self.start.document,
            selection: &self.start.selection,
            by,
        })
    }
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
            trial: None,
            drag: None,
            pivot: None,
            middle: Cell::new(None),
            contents: RefCell::default(),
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

    /// The middle of what is selected, if it was calculated since the part changed last.
    pub(crate) fn known_middle(&self) -> Option<Point> {
        self.middle.get().filter(|(version, _)| *version == self.version).map(|(_, middle)| middle)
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
        self.trial.as_ref()?.answer.as_ref().filter(|answer| answer.version == self.version)
    }

    /// The part as the user sees it: as it is now, or as the tool would make it.
    pub fn shown(&self) -> &Document {
        self.answer().map_or(self.document(), |answer| &answer.document)
    }

    /// What the shown part is made of.
    pub fn contents(&self) -> Rc<Contents> {
        let mut known = self.contents.borrow_mut();
        if !known.0.is_same(self.shown()) {
            *known = (self.shown().clone(), Contents::of(self.shown()).into());
        }
        Rc::clone(&known.1)
    }

    /// Whether it is on its way to another place, and more changes will follow at once.
    pub fn is_moving(&self) -> bool {
        self.drag.is_some()
    }

    /// The lines that would be different if the user let go or accepted what a tool shows.
    pub fn preview(&self) -> Option<&BTreeSet<LineId>> {
        let dragged = self.drag.as_ref().filter(|drag| drag.by != Placement::IDENTITY).map(|drag| &drag.followers);
        dragged.or_else(|| self.answer().map(|answer| &answer.changed))
    }

    pub(crate) fn note_saved(&mut self, document: Document) {
        self.saved = document;
    }

    /// The one way in which a part changes.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        self.let_go();
        next.selection.keep_to(&next.document, self.document());
        next.hidden.keep_to(&next.document, self.document());
        self.history.change(next, step);
        self.version += 1;
    }

    /// Ends a movement: what is held stays where it is now, in one step for undo. Nothing else may change the part while
    /// something is held, as going on to move it would undo that.
    pub(crate) fn let_go(&mut self) {
        if let Some(drag) = self.drag.take().filter(|drag| drag.by != Placement::IDENTITY) {
            self.pivot = self.pivot.map(|_| drag.pivot());
            self.history.remember(drag.start);
        }
    }

    /// Goes to another moment that was there before.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        self.let_go();
        let went = go(&mut self.history);
        self.version += u64::from(went);
        went
    }
}
