use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{Checks, Document, Drawn, FileKey, Layer, Line, LineId};
use serde::{Deserialize, Serialize};
use tools::{Grip, Output, Select, Selection, Setup, Tool};

use crate::Home;
use crate::history::{History, Moment, Step};

/// Names an open part for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartId(pub(crate) u32);

/// A part that is open.
#[derive(Debug)]
pub struct Part {
    id: PartId,
    filing: Filing,
    file: FileKey,
    pub(crate) history: History,
    /// Goes up with every change, so that late answers can be told from fitting ones.
    pub(crate) version: u64,
    pub(crate) hidden: BTreeSet<LineId>,
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
    /// What it said before the file that is carried over it.
    pub(crate) carried: Option<Document>,
    /// Whether it can go back and forward, if another window has its past.
    pub(crate) travels: Option<[bool; 2]>,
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

/// Where a part is, and what is saved of it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Filing {
    /// Where its file is, or will be once it is saved.
    pub home: Home,
    /// Where it is in a file. Nothing if it never was in one.
    pub saved: Option<Home>,
    /// What that file says, or how a part without one began.
    pub begun: Document,
}

impl Filing {
    pub fn is_same(&self, other: &Self) -> bool {
        self.home == other.home && self.saved == other.saved && self.begun.is_same(&other.begun)
    }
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
    /// Which version of the part the tool has answered for. If there is no answer, it refused.
    pub(crate) answered: Option<u64>,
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
    /// Whether it is somewhere else already, so that all of it is one step for undo.
    pub has_moved: bool,
}

impl Part {
    pub(crate) fn new(id: PartId, home: Home, is_saved: bool, document: Document) -> Self {
        Self {
            id,
            file: home.key(),
            history: History::new(document.clone(), home.clone()),
            filing: Filing { saved: is_saved.then(|| home.clone()), home, begun: document },
            version: 0,
            hidden: BTreeSet::new(),
            trial: None,
            drag: None,
            carried: None,
            travels: None,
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
        self.filing.home.name()
    }

    /// Where its file is, or will be once it is saved.
    pub const fn home(&self) -> &Home {
        &self.filing.home
    }

    /// How other files find it.
    pub const fn file(&self) -> Option<&FileKey> {
        Some(&self.file)
    }

    /// Where it is saved now.
    pub const fn saved(&self) -> Option<&Home> {
        self.filing.saved.as_ref()
    }

    pub(crate) const fn filing(&self) -> &Filing {
        &self.filing
    }

    /// Whether the last change can be taken back.
    pub fn can_undo(&self) -> bool {
        self.travels.map_or_else(|| self.history.can_undo(), |[back, _]| back)
    }

    /// Whether a change that was taken back can be made again.
    pub fn can_redo(&self) -> bool {
        self.travels.map_or_else(|| self.history.can_redo(), |[_, forward]| forward)
    }

    /// What its file said the last time it was read or written, if it has one.
    pub fn saved_document(&self) -> Option<&Document> {
        self.saved().map(|_| &self.filing.begun)
    }

    /// Whether it was never saved.
    pub const fn is_new(&self) -> bool {
        self.saved().is_none()
    }

    /// Whether it is new and has nothing but its first header, so that nothing is lost with it.
    pub fn is_untouched(&self) -> bool {
        let draws = |line: &Arc<Line>| Drawn::of(line.meaning()).is_some();
        self.is_new() && *self.document() == self.filing.begun && !self.document().lines().any(draws)
    }

    /// Whether it is new and has a name that the program made up.
    pub fn is_draft(&self) -> bool {
        self.is_new() && crate::project::is_draft(self.name())
    }

    /// Whether it can only be looked at, like all files of the official library.
    pub fn is_read_only(&self) -> bool {
        self.file.layer == Layer::Official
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

    /// Whether its file is missing, has another name or says something else.
    pub fn is_changed(&self) -> bool {
        let Filing { home, saved, begun } = &self.filing;
        saved.as_ref() != Some(home) || !self.document().is_same(begun) && self.document() != begun
    }

    /// The tool that shows what it would do, if one does.
    pub const fn trial(&self) -> Option<&Trial> {
        self.trial.as_ref()
    }

    /// The answer of that tool, if it fits the part as it is now.
    pub fn answer(&self) -> Option<&Answer> {
        self.trial.as_ref().filter(|trial| trial.answered == Some(self.version))?.answer.as_ref()
    }

    /// Notes that there is a file with this content.
    pub(crate) fn note_saved(&mut self, home: Home, document: Document) {
        (self.filing.saved, self.filing.begun) = (Some(home), document);
    }

    /// Takes what another window knows about its file.
    pub(crate) fn file_as(&mut self, filing: Filing) {
        self.file = filing.home.key();
        self.filing = filing;
    }

    /// Gives it another place.
    pub(crate) fn move_to(&mut self, home: Home) {
        self.file = home.key();
        self.filing.home = home;
    }

    /// Notes that its file is gone, so all of it has to be saved.
    pub(crate) fn note_gone(&mut self) {
        if self.filing.saved.take().is_some() {
            self.filing.begun = Document::default();
        }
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

    /// The one way in which a part changes. Whoever is moving something in it takes hold again.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        let Moment { document, selection } = &mut next;
        selection.lines.retain(|id| document.position(*id).is_some());
        selection.inside.retain(|(id, _)| document.position(*id).is_some());
        (self.drag, self.carried) = (None, None);
        let before = self.document().clone();
        self.history.change(next, self.filing.home.clone(), step);
        self.settle(&before);
    }

    /// Goes to another moment that was there before, also with its file.
    pub(crate) fn travel(&mut self, go: impl FnOnce(&mut History) -> bool) -> bool {
        (self.drag, self.carried) = (None, None);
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
