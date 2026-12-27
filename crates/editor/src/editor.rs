use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Change, Document, Edit, FileKey, Library, LineId, Palette, Place};
use mesh::Placement;
use tools::{Grip, Refusal, Select, Selection, Tool, WrongSetting};

use crate::history::{Moment, Step};
use crate::part::{Answer, Drag, Part, PartId, Trial};
use crate::{Job, JobResult};

/// All open parts and what they need: the whole app without a screen. Pages, the command line and agents only call it.
#[derive(Debug, Default)]
pub struct Editor {
    parts: Vec<Part>,
    active: usize,
    opened: u32,
    library: Arc<Library>,
    palette: Arc<Palette>,
    /// Whether shapes follow when a point they share is moved.
    pub moves_neighbours: bool,
}

/// Why something can't be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No part is open.
    NoPart,
    /// A command that has to do with what is selected, while nothing is.
    NothingSelected,
    /// There is no such command.
    UnknownCommand(String),
    /// The tool refused.
    Tool(Refusal),
}

impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPart => out.write_str("Open a part first"),
            Self::NothingSelected => out.write_str("Select something first"),
            Self::UnknownCommand(id) => write!(out, "There is no command {id}"),
            Self::Tool(refusal) => refusal.fmt(out),
        }
    }
}

impl std::error::Error for Problem {}

impl From<Refusal> for Problem {
    fn from(refusal: Refusal) -> Self {
        Self::Tool(refusal)
    }
}

impl From<WrongSetting> for Problem {
    fn from(wrong: WrongSetting) -> Self {
        Self::Tool(wrong.into())
    }
}

impl Editor {
    /// An editor without parts.
    pub fn new() -> Self {
        Self { moves_neighbours: true, ..Self::default() }
    }

    /// The files that parts can use.
    pub const fn library(&self) -> &Arc<Library> {
        &self.library
    }

    /// Changes which files parts can use, or adds contents.
    pub fn update_library(&mut self, change: impl FnOnce(&mut Library)) {
        change(Arc::make_mut(&mut self.library));
    }

    /// The colours.
    pub const fn palette(&self) -> &Arc<Palette> {
        &self.palette
    }

    /// Uses other colours.
    pub fn set_palette(&mut self, palette: Palette) {
        self.palette = Arc::new(palette);
    }

    /// Opens a part and shows it. `file` is its place in the library, if it has one.
    pub fn open(&mut self, name: impl Into<String>, file: Option<FileKey>, document: Document) -> PartId {
        self.opened += 1;
        let id = PartId(self.opened);
        tracing::debug!(?id, lines = document.len(), "opened a part");
        self.parts.push(Part::new(id, name.into(), file, document));
        self.show(id);
        id
    }

    /// All open parts in their order.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The part that is worked on.
    pub fn part(&self) -> Option<&Part> {
        self.parts.get(self.active)
    }

    pub(crate) fn part_mut(&mut self) -> Result<&mut Part, Problem> {
        self.parts.get_mut(self.active).ok_or(Problem::NoPart)
    }

    /// Works on another open part.
    pub fn show(&mut self, id: PartId) {
        // Other parts may use the one that was worked on until now, so they get to know what it says.
        if let Some(part) = self.part()
            && let Some(file) = part.file().cloned()
        {
            let document = part.document().clone();
            self.update_library(|library| library.insert(file, document));
        }
        if let Some(at) = self.parts.iter().position(|part| part.id() == id) {
            self.active = at;
        }
    }

    /// Closes a part, with everything in it that isn't saved.
    pub fn close(&mut self, id: PartId) {
        self.parts.retain(|part| part.id() != id);
        self.active = self.active.min(self.parts.len().saturating_sub(1));
    }

    /// Notes that the file of a part has this content now.
    pub fn note_saved(&mut self, id: PartId, document: Document) {
        if let Some(part) = self.parts.iter_mut().find(|part| part.id() == id) {
            part.note_saved(document);
        }
    }

    /// Selects something else.
    pub fn select(&mut self, selection: Selection) -> Result<(), Problem> {
        let part = self.part_mut()?;
        part.history.select(selection);
        // A tool may look at the selection.
        part.version += 1;
        Ok(())
    }

    /// Puts other lines in the place of those at some positions, as when somebody types.
    pub fn write(&mut self, positions: Range<usize>, texts: &[&str], step: Step) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let edit = part.document().splice(positions, texts);
        self.edit(&edit, Select::Same, step)
    }

    /// Lets a line say something else.
    pub fn rewrite(&mut self, line: LineId, text: &str) -> Result<(), Problem> {
        self.edit(&std::iter::once(Change::Replace(line, text.to_owned())).collect(), Select::Same, Step::New)
    }

    /// Changes the part.
    pub(crate) fn edit(&mut self, edit: &Edit, select: Select, step: Step) -> Result<(), Problem> {
        let part = self.part_mut()?;
        if edit.is_empty() {
            return Ok(());
        }
        // Edits are made from the part as it is now, so they always fit.
        let Ok(applied) = part.document().apply(edit) else { return Ok(()) };
        let selection = match select {
            Select::Same => part.selection().clone(),
            Select::Added => Selection { lines: applied.inserted.into_iter().collect(), ..Selection::default() },
            Select::These(selection) => selection,
        };
        part.change(Moment { document: applied.document, selection }, step);
        Ok(())
    }

    /// Takes hold of what is selected, to move it.
    pub fn grab(&mut self) -> Result<(), Problem> {
        let neighbours = self.moves_neighbours;
        let part = self.part_mut()?;
        let grip = Grip::new(part.document(), part.selection(), neighbours);
        if grip.is_empty() {
            return Err(Problem::NothingSelected);
        }
        part.drag = Some(Drag { grip, start: part.history.now().clone(), has_moved: false });
        Ok(())
    }

    /// Puts what is held somewhere else, seen from where it was when it was grabbed.
    pub fn drag(&mut self, by: &Placement<Decimal>) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let Some(drag) = &mut part.drag else { return Err(Problem::NothingSelected) };
        let step = if drag.has_moved { Step::Same } else { Step::New };
        drag.has_moved = true;
        let Ok(applied) = drag.start.document.apply(&drag.grip.moved(by)) else { return Ok(()) };
        let selection = Grip::moved_selection(&drag.start.selection, by);
        part.change(Moment { document: applied.document, selection }, step);
        Ok(())
    }

    /// Lets go of what is held.
    pub fn release(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.drag = None;
        }
    }

    /// Shows what a tool would do.
    pub fn try_tool(&mut self, tool: &'static Tool) -> Result<(), Problem> {
        let part = self.part_mut()?;
        part.trial = Some(Trial { tool, setup: tool.usual_setup(), answer: None });
        part.version += 1;
        Ok(())
    }

    /// Changes a setting of the tool that is tried.
    pub fn set(&mut self, field: &str, value: impl Into<String>) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let Some(trial) = &mut part.trial else { return Ok(()) };
        let mut setup = trial.setup.clone();
        setup.insert(field.to_owned(), value.into());
        trial.tool.check(&setup)?;
        trial.setup = setup;
        part.version += 1;
        Ok(())
    }

    /// Leaves the tool that is tried.
    pub fn drop_tool(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.trial = None;
        }
    }

    /// The work that is needed to know what the tool would do now. Nothing if no tool is tried or it is known.
    pub fn job(&self) -> Option<Job> {
        let part = self.part()?;
        let trial = part.trial().filter(|_| part.answer().is_none())?;
        Some(Job {
            part: part.id(),
            version: part.version,
            tool: trial.tool,
            setup: trial.setup.clone(),
            document: part.document().clone(),
            selection: part.selection().clone(),
            file: part.file().cloned(),
            library: Arc::new(self.library.used_by(part.document())),
            palette: self.palette.clone(),
            place: self.place(),
        })
    }

    /// Takes the result of a [`Job`]. One that comes too late is left out.
    pub fn answer(&mut self, result: JobResult) -> Result<(), Problem> {
        let Some(part) = self.parts.iter_mut().find(|part| part.id() == result.part) else { return Ok(()) };
        let version = part.version;
        let before = part.document().clone();
        let Some(trial) = part.trial.as_mut().filter(|_| version == result.version) else {
            tracing::debug!("a result came too late");
            return Ok(());
        };
        let output = result.output?;
        let Ok(applied) = before.apply(&output.edit) else { return Ok(()) };
        let changed: BTreeSet<LineId> = applied.document.difference(&before).changed.into_iter().collect();
        trial.answer = Some(Answer { version, output, document: applied.document, changed, added: applied.inserted });
        Ok(())
    }

    /// Makes what the tool shows real.
    pub fn apply_tool(&mut self) -> Result<Answer, Problem> {
        let part = self.part_mut()?;
        let Some(answer) = part.answer().cloned() else { return Err(Problem::NothingSelected) };
        let selection = match &answer.output.select {
            Select::Same => part.selection().clone(),
            Select::Added => Selection { lines: answer.added.iter().copied().collect(), ..Selection::default() },
            Select::These(selection) => selection.clone(),
        };
        part.trial = None;
        if let Some(hide) = &answer.output.hide {
            let added = hide.added.iter().filter_map(|at| answer.added.get(*at));
            part.hidden = hide.lines.iter().chain(added).copied().collect();
        }
        if answer.output.edit.is_empty() {
            self.select(selection)?;
        } else {
            part.change(Moment { document: answer.document.clone(), selection }, Step::New);
        }
        Ok(answer)
    }

    /// Where new lines go.
    fn place(&self) -> Place {
        Place::End
    }

    /// Lines that aren't shown.
    pub fn hidden(&self) -> Option<&BTreeSet<LineId>> {
        self.part().map(|part| &part.hidden)
    }
}
