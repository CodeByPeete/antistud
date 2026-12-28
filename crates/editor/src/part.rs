use std::cell::RefCell;
use std::collections::BTreeSet;

use ldraw::{Checks, Document, FileKey, Layer, LineId};
use serde::{Deserialize, Serialize};
use tools::{Grip, Output, Select, Selection, Setup, Tool};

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
    pub(crate) hidden: BTreeSet<LineId>,
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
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
            hidden: BTreeSet::new(),
            trial: None,
            drag: None,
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

    /// The part as it is now.
    pub const fn document(&self) -> &Document {
        &self.history.now().document
    }

    /// What is selected.
    pub const fn selection(&self) -> &Selection {
        &self.history.now().selection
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
        self.change(Moment { document, selection }, step);
    }

    /// The one way in which a part changes.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        let Moment { document, selection } = &mut next;
        selection.lines.retain(|id| document.position(*id).is_some());
        selection.inside.retain(|(id, _)| document.position(*id).is_some());
        let before = self.document().clone();
        self.history.change(next, step);
        self.settle(&before);
    }

    /// Goes to another moment that was there before.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        self.drag = None;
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
