use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{Change, Colour, Document, Edit, FileKey, Layer, Library, LineId, Palette, Place, Reference};
use mesh::{Placement, Vector};
use tools::{Grip, Refusal, Select, Selection, Tool, WrongSetting};

use crate::history::{History, Moment, Step};
use crate::part::{Answer, Drag, Part, PartId, Trial};
use crate::{Author, Home, Job, JobResult, WrongName};

/// All open parts and what they need: the whole app without a screen. Pages, the command line and agents only call it.
#[derive(Debug, Default)]
pub struct Editor {
    pub(crate) parts: Vec<Part>,
    pub(crate) active: usize,
    pub(crate) opened: u32,
    library: Arc<Library>,
    palette: Arc<Palette>,
    /// Whether shapes follow when a point they share is moved.
    pub moves_neighbours: bool,
    /// Who is written into the header of new parts.
    pub author: Author,
    /// The colour that was used last, for what is added next.
    pub colour: Colour,
    /// The project whose files are at hand.
    pub project: String,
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
    /// A file or a project can't have this name.
    Name(WrongName),
    /// There is a file with this name already.
    NameTaken(String),
    /// The part has nothing of what the command needs. This says what.
    Nothing(&'static str),
}

impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPart => out.write_str("Open a part first"),
            Self::NothingSelected => out.write_str("Select something first"),
            Self::UnknownCommand(id) => write!(out, "There is no command {id}"),
            Self::Tool(refusal) => refusal.fmt(out),
            Self::Name(wrong) => wrong.fmt(out),
            Self::NameTaken(name) => write!(out, "There is a file with the name {name} already"),
            Self::Nothing(what) => write!(out, "There is no {what} here"),
        }
    }
}

impl std::error::Error for Problem {}

impl From<Refusal> for Problem {
    fn from(refusal: Refusal) -> Self {
        Self::Tool(refusal)
    }
}

impl From<WrongName> for Problem {
    fn from(wrong: WrongName) -> Self {
        Self::Name(wrong)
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
        let home = match file {
            Some(file) => Home { layer: file.layer, path: file.path.to_string() },
            None => Home { layer: Layer::Beside, path: name.into() },
        };
        self.add(home, true, document)
    }

    /// All open parts in their order.
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The part that is worked on.
    pub fn part(&self) -> Option<&Part> {
        self.parts.get(self.active)
    }

    /// An open part by its id.
    pub fn get(&self, id: PartId) -> Option<&Part> {
        self.parts.iter().find(|part| part.id() == id)
    }

    pub(crate) fn shown(&self) -> Result<&Part, Problem> {
        self.part().ok_or(Problem::NoPart)
    }

    /// All parts with something that isn't in a file, except for new ones that say nothing yet.
    pub fn changed(&self) -> impl Iterator<Item = &Part> {
        self.parts.iter().filter(|part| part.is_changed() && !part.is_untouched())
    }

    pub(crate) fn part_mut(&mut self) -> Result<&mut Part, Problem> {
        self.parts.get_mut(self.active).ok_or(Problem::NoPart)
    }

    /// Works on another open part.
    pub fn show(&mut self, id: PartId) {
        // Other parts may use the one that was worked on until now, so they get to know what it says.
        if let Some(part) = self.part() {
            self.publish(part.id());
        }
        if let Some(at) = self.parts.iter().position(|part| part.id() == id) {
            self.active = at;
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
        let Some(mut drag) = part.drag.take() else { return Err(Problem::NothingSelected) };
        let step = if drag.has_moved { Step::Same } else { Step::New };
        if let Ok(applied) = drag.start.document.apply(&drag.grip.moved(by)) {
            drag.has_moved = true;
            let selection = Grip::moved_selection(&drag.start.selection, by);
            part.change(Moment { document: applied.document, selection }, step);
        }
        part.drag = Some(drag);
        Ok(())
    }

    /// Lets go of what is held.
    pub fn release(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.drag = None;
        }
    }

    /// Shows a file of the library in the part while somebody carries it over a view. Everything until
    /// [`Editor::put_down`] is one step for undo.
    pub fn carry(&mut self, name: &str, to: Vector<Decimal>) -> Result<(), Problem> {
        let place = self.place();
        let part = self.part_mut()?;
        let step = if part.carried.is_none() { Step::New } else { Step::Same };
        let start = part.carried.take().unwrap_or_else(|| part.document().clone());
        let placement = Placement { offset: to, ..Placement::IDENTITY };
        let reference = Reference { colour: Colour::MAIN, placement, name: name.to_owned() };
        let Ok(applied) = start.apply(&std::iter::once(Change::Insert(place, vec![reference.to_string()])).collect())
        else {
            return Ok(());
        };
        let selection = Selection { lines: applied.inserted.into_iter().collect(), ..Selection::default() };
        part.change(Moment { document: applied.document, selection }, step);
        part.carried = Some(start);
        Ok(())
    }

    /// Ends what [`Editor::carry`] began: the file stays where it is, or is taken away again.
    pub fn put_down(&mut self, stays: bool) {
        if let Ok(part) = self.part_mut()
            && part.carried.take().is_some()
            && !stays
        {
            part.travel(History::take_back);
        }
    }

    /// Shows what a tool would do.
    pub fn try_tool(&mut self, tool: &'static Tool) -> Result<(), Problem> {
        let part = self.part_mut()?;
        part.trial = Some(Trial { tool, setup: tool.usual_setup(), answer: None, answered: None });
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

    /// The work that is needed to know what the tool would do now. Nothing if no tool is tried or it has answered.
    pub fn job(&self) -> Option<Job> {
        let part = self.part()?;
        let trial = part.trial().filter(|trial| trial.answered != Some(part.version))?;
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
        let Ok(part) = self.get_mut(result.part) else { return Ok(()) };
        let version = part.version;
        let before = part.document().clone();
        let Some(trial) = part.trial.as_mut().filter(|_| version == result.version) else {
            tracing::debug!("a result came too late");
            return Ok(());
        };
        (trial.answer, trial.answered) = (None, Some(version));
        let output = result.output?;
        let Ok(applied) = before.apply(&output.edit) else { return Ok(()) };
        let changed: BTreeSet<LineId> = applied.document.difference(&before).changed.into_iter().collect();
        trial.answer = Some(Answer { output, document: applied.document, changed, added: applied.inserted });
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
        if !answer.output.edit.is_empty() {
            part.change(Moment { document: answer.document.clone(), selection }, Step::New);
        }
        Ok(answer)
    }

    /// Where new lines go.
    pub(crate) fn place(&self) -> Place {
        Place::End
    }

    /// Lines that aren't shown.
    pub fn hidden(&self) -> Option<&BTreeSet<LineId>> {
        self.part().map(|part| &part.hidden)
    }
}
