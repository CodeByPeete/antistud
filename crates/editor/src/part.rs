use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{Document, Drawn, FileKey, Line, LineId};
use serde::{Deserialize, Serialize};
use tools::{Grip, Output, Selection, Setup, Tool};

use crate::Home;
use crate::history::{History, Moment, Step};

/// Names an open part for as long as the program runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartId(pub(crate) u32);

/// A part that is open.
#[derive(Debug)]
pub struct Part {
    id: PartId,
    home: Home,
    file: FileKey,
    /// Where it is in a file. Nothing if it never was in one.
    saved: Option<Home>,
    /// What that file says, or how a part without one began.
    begun: Document,
    pub(crate) history: History,
    /// Goes up with every change, so that late answers can be told from fitting ones.
    pub(crate) version: u64,
    pub(crate) hidden: BTreeSet<LineId>,
    pub(crate) trial: Option<Trial>,
    pub(crate) drag: Option<Drag>,
    /// How it was before the file that is carried over it.
    pub(crate) carried: Option<Moment>,
    /// Whether it can go back and forward, if another window has its past.
    pub(crate) travels: Option<[bool; 2]>,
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
    pub(crate) fn new(id: PartId, home: Home, is_saved: bool, document: Document) -> Self {
        Self {
            id,
            file: home.key(),
            saved: is_saved.then(|| home.clone()),
            home,
            begun: document.clone(),
            history: History::new(document),
            version: 0,
            hidden: BTreeSet::new(),
            trial: None,
            drag: None,
            carried: None,
            travels: None,
        }
    }

    /// Its lasting name in the program.
    pub const fn id(&self) -> PartId {
        self.id
    }

    /// The name of its file.
    pub fn name(&self) -> &str {
        self.home.name()
    }

    /// Where its file is, or will be once it is saved.
    pub const fn home(&self) -> &Home {
        &self.home
    }

    /// How other files find it.
    pub const fn file(&self) -> Option<&FileKey> {
        Some(&self.file)
    }

    /// Where it is saved now.
    pub(crate) const fn saved(&self) -> Option<&Home> {
        self.saved.as_ref()
    }

    /// What its file says, or how it began without one.
    pub(crate) const fn begun(&self) -> &Document {
        &self.begun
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
        self.saved.as_ref().map(|_| &self.begun)
    }

    /// Whether it was never saved.
    pub const fn is_new(&self) -> bool {
        self.saved.is_none()
    }

    /// Whether it is new and has nothing but its first header, so that nothing is lost with it.
    pub fn is_untouched(&self) -> bool {
        let draws = |line: &Arc<Line>| Drawn::of(line.meaning()).is_some();
        self.is_new() && *self.document() == self.begun && !self.begun.lines().any(draws)
    }

    /// Whether it is new and has a name that the program made up.
    pub fn is_draft(&self) -> bool {
        self.is_new() && crate::project::is_draft(self.name())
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
        self.saved.as_ref() != Some(&self.home)
            || !self.document().is_same(&self.begun) && *self.document() != self.begun
    }

    /// The tool that shows what it would do, if one does.
    pub const fn trial(&self) -> Option<&Trial> {
        self.trial.as_ref()
    }

    /// The answer of that tool, if it fits the part as it is now.
    pub fn answer(&self) -> Option<&Answer> {
        self.trial.as_ref()?.answer.as_ref().filter(|answer| answer.version == self.version)
    }

    /// Notes that there is a file with this content.
    pub(crate) fn note_saved(&mut self, home: Home, document: Document) {
        (self.saved, self.begun) = (Some(home), document);
    }

    /// Takes what another window knows about its file.
    pub(crate) fn mirror(&mut self, home: Home, saved: Option<Home>, begun: Option<Document>) {
        self.move_to(home);
        self.saved = saved;
        self.begun = begun.unwrap_or_else(|| self.begun.clone());
    }

    /// Notes that its file is gone, so all of it has to be saved.
    pub(crate) fn note_gone(&mut self) {
        if self.saved.take().is_some() {
            self.begun = Document::default();
        }
    }

    /// Gives it another place.
    pub(crate) fn move_to(&mut self, home: Home) {
        self.file = home.key();
        self.home = home;
    }

    /// The one way in which a part changes.
    pub(crate) fn change(&mut self, mut next: Moment, step: Step) {
        let Moment { document, selection } = &mut next;
        selection.lines.retain(|id| document.position(*id).is_some());
        selection.inside.retain(|(id, _)| document.position(*id).is_some());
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
