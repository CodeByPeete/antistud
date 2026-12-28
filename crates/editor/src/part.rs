use std::cell::{Cell, Ref, RefCell};
use std::collections::BTreeSet;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Checks, Document, FileKey, Item, Layer, LineId, Point};
use mesh::Placement;
use serde::{Deserialize, Serialize};
use tools::{Carried, Grip, Output, Select, Selection, Setup, Tool, pivot};

use crate::history::{History, Moment, Step};
use crate::text::uses;
use crate::{Contents, Handle};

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
    contents: RefCell<(Document, Contents)>,
    /// What is selected in words, and for which version of the part.
    selected: RefCell<(Option<u64>, Option<String>)>,
    /// The lines that commands for lines work on.
    pub(crate) marked: Vec<LineId>,
    /// The line with the text cursor, and the byte in it.
    pub(crate) cursor: Option<(LineId, usize)>,
    /// Where the point is written that changes in all lines together: in which line, as which point of its shape.
    pub(crate) together: Vec<(LineId, usize)>,
    /// The selected line that the text showed last.
    pub(crate) shown: Option<LineId>,
    /// They follow the part whenever somebody asks for its issues.
    pub(crate) checks: RefCell<Checks>,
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
    /// The last version of the part for which it refused to give one.
    pub(crate) refused: Option<u64>,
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
pub struct Drag {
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
    /// The version of the part when it was grabbed.
    pub version: u64,
    /// Where it is now, seen from where it was.
    pub by: Placement<Decimal>,
    /// Whether it was somewhere else since it was grabbed.
    pub has_moved: bool,
    /// The handle by which it follows the pointer without a pressed button.
    pub instant: Option<Handle>,
}

impl Drag {
    /// Where the handles are now.
    pub fn pivot(&self) -> Placement<Decimal> {
        pivot::carried(&self.pivot, &self.by)
    }

    /// The same if what only changes its place can be drawn as it was before, but there. Not before it moves, as then
    /// all is there already, and not if it is mirrored or flat, as that changes the form.
    pub fn carries(&self) -> Option<&Self> {
        let is_form_kept = self.has_moved && self.by.to::<f64>().matrix.determinant() > 0.0;
        is_form_kept.then_some(self)
    }

    /// Whether this line only changes its place. A picture that stays where it is moves over a file, so that both can't
    /// be drawn as one.
    pub fn takes(&self, item: &Item) -> bool {
        self.carried.lines.contains(&item.line) && (item.texture.is_none() || !self.carried.files.contains(&item.line))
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
            selected: RefCell::default(),
            marked: Vec::new(),
            cursor: None,
            together: Vec::new(),
            shown: None,
            checks: RefCell::default(),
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

    /// Whether it can only be looked at, like all files of the official library.
    pub fn is_read_only(&self) -> bool {
        self.file.as_ref().is_some_and(|file| file.layer == Layer::Official)
    }

    /// The lines that commands for lines work on: those of the text cursor, or what was selected after that.
    pub fn marked(&self) -> &[LineId] {
        &self.marked
    }

    /// Whether a point changes in all lines together, see [`Editor::tie_point`](crate::Editor::tie_point).
    pub fn ties_point(&self) -> bool {
        !self.together.is_empty()
    }

    /// The lines with that point, and as which point of their shape.
    pub fn tied_points(&self) -> &[(LineId, usize)] {
        &self.together
    }

    /// The position of the first line that is selected, or that has something that is.
    pub fn first_selected(&self) -> Option<usize> {
        let lines = self.marked.iter().chain(self.together.iter().map(|(line, _)| line));
        let lines = lines.chain(self.selection().inside.iter().map(|(line, _)| line));
        lines.filter_map(|line| self.document().position(*line)).min()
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
    pub fn contents(&self) -> Ref<'_, Contents> {
        // Nothing that moves becomes something else.
        let now = self.drag.as_ref().map_or_else(|| self.shown(), |drag| &drag.start.document);
        if !self.contents.borrow().0.is_same(now) {
            let (before, contents) = &mut *self.contents.borrow_mut();
            contents.follow(before, now);
            *before = now.clone();
        }
        Ref::map(self.contents.borrow(), |(_, contents)| contents)
    }

    /// What is selected in words, by kind.
    pub fn selected(&self) -> Option<String> {
        // Nothing that moves becomes something else.
        let version = self.drag.as_ref().map_or(self.version, |drag| drag.version);
        let mut known = self.selected.borrow_mut();
        if known.0 != Some(version) {
            *known = (Some(version), crate::status::selected(self));
        }
        known.1.clone()
    }

    /// Whether so much of it is on its way to another place that writing and checking it can't keep up. Both wait until
    /// it is there.
    pub fn moves_many(&self) -> bool {
        const AT_ONCE: usize = 2_000;
        self.drag.as_ref().is_some_and(|drag| drag.grip.len() > AT_ONCE)
    }

    /// The lines that would be different if the user let go or accepted what a tool shows.
    pub fn preview(&self) -> Option<&BTreeSet<LineId>> {
        let dragged = self.drag.as_ref().filter(|drag| drag.by != Placement::IDENTITY).map(|drag| &drag.followers);
        dragged.or_else(|| self.answer().map(|answer| &answer.changed))
    }

    pub(crate) fn note_saved(&mut self, document: Document) {
        self.saved = document;
    }

    /// Makes a change that says itself what is selected after it.
    pub(crate) fn change_to(&mut self, document: Document, added: &[LineId], select: Select, step: Step) {
        let selection = match select {
            Select::Same => self.selection().clone(),
            Select::Added => Selection { lines: added.iter().copied().collect(), ..Selection::default() },
            Select::These(selection) => {
                self.marked = selection.lines.iter().copied().collect();
                selection
            }
        };
        self.change(Moment { document, selection, hidden: self.hidden().clone() }, step);
    }

    /// The one way in which a part changes.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        self.let_go();
        next.selection.keep_to(&next.document, self.document());
        next.hidden.keep_to(&next.document, self.document());
        let before = self.document().clone();
        self.history.change(next, step);
        self.settle(&before);
    }

    /// Ends a movement: what is held stays where it is now, in one step for undo. Nothing else may change the part while
    /// something is held, as going on to move it would undo that.
    pub(crate) fn let_go(&mut self) {
        if let Some(drag) = self.drag.take().filter(|drag| drag.by != Placement::IDENTITY) {
            self.pivot = self.pivot.map(|_| drag.pivot());
            self.history.remember(drag.start);
            self.check_tie();
        }
    }

    /// Lets commands for lines, and the text, work on what is selected now.
    pub(crate) fn follow_selection(&mut self) {
        let selection = self.selection();
        let marked = selection.lines.iter().copied().collect();
        // A single point can be changed in the text at once.
        let alone = selection.lines.is_empty() && selection.inside.is_empty() && !self.is_read_only();
        let point = selection.points.keys().next().filter(|_| alone && selection.points.len() == 1);
        (self.together, self.marked) = (point.map(|point| uses(self.document(), *point)).unwrap_or_default(), marked);
    }

    /// Goes to another moment that was there before.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        self.let_go();
        let before = self.document().clone();
        let went = go(&mut self.history);
        if went {
            self.settle(&before);
        }
        went
    }

    /// Lets everything that belongs to lines fit the part as it is now.
    fn settle(&mut self, before: &Document) {
        let now = &self.history.now().document;
        self.marked.retain(|line| now.position(*line).is_some());
        // Without its line, the text cursor goes to what is there instead, or else to the line before, as in the text.
        let lost = self.cursor.filter(|(line, _)| now.position(*line).is_none());
        if let Some(at) = lost.and_then(|(line, _)| before.position(line)) {
            let instead = now.changed_ranges(before).into_iter().find(|(old, _)| old.contains(&at));
            let at = instead.map_or(0, |(_, new)| new.start.saturating_sub(usize::from(new.is_empty())));
            self.cursor = now.line_at(at).map(|line| (line.id(), 0));
            if self.marked.is_empty() {
                self.marked.extend(self.cursor.map(|(line, _)| line));
            }
        }
        self.check_tie();
        self.version += 1;
    }
}
