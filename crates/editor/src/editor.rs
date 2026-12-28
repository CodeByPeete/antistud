use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use ldraw::{Change, Document, Edit, FileKey, Layer, Library, LineId, Meaning, Palette, Place};
use tools::{Fonts, Kind, Refusal, Select, Selection, Setup, Tool, WrongSetting};

use crate::history::{Moment, Step};
use crate::part::{Answer, Part, PartId, Trial};
use crate::{Clip, Job, JobResult, Viewing, Work};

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
    /// What was copied last, from any part.
    pub(crate) clip: Clip,
    fonts: Fonts,
}

/// Why something can't be done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No part is open.
    NoPart,
    /// A command that has to do with what is selected, while nothing is.
    NothingSelected,
    /// What is selected can't be moved, for example a corner of a used file.
    NothingMoves,
    /// Nothing was copied that could be pasted.
    NothingCopied,
    /// There is no point, edge or surface to go to.
    NothingNear,
    /// There is no such command.
    UnknownCommand(String),
    /// A file with this name is open already.
    AlreadyOpen,
    /// A file isn't a font.
    NoFont,
    /// The tool refused.
    Tool(Refusal),
}

impl fmt::Display for Problem {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPart => out.write_str("Open a part first"),
            Self::NothingSelected => out.write_str("Select something first"),
            Self::NothingMoves => out.write_str("Nothing of the selection can be moved"),
            Self::NothingCopied => out.write_str("Copy something first"),
            Self::NothingNear => out.write_str("There is nothing to go to"),
            Self::AlreadyOpen => out.write_str("This file is open already"),
            Self::NoFont => out.write_str("This is no font that can be read"),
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
        let old = &part.selection().points;
        part.last_point = selection.points.keys().rfind(|point| !old.contains_key(point)).copied().or(part.last_point);
        part.history.select(selection);
        // A tool may look at the selection.
        part.version += 1;
        Ok(())
    }

    /// Puts other lines in the place of those at some positions, as when somebody types. Writing the line of a picture
    /// selects it.
    pub fn write(&mut self, positions: Range<usize>, texts: &[&str], step: Step) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let before = part.document().clone();
        let edit = before.splice(positions.clone(), texts);
        self.edit(&edit, Select::Same, step)?;
        // Whoever writes the line of a picture works on that picture.
        let written = self.part().into_iter().flat_map(|part| part.document().lines());
        let picture = written.skip(positions.start).take(texts.len()).find(|line| {
            let is_new = before.line(line.id()).is_none_or(|old| old.text() != line.text());
            is_new && matches!(line.meaning(), Meaning::Backdrop(_))
        });
        let picture = picture.map(|line| line.id());
        match picture {
            Some(line) => self.select_line(line),
            None => Ok(()),
        }
    }

    /// Lets a line say something else.
    pub fn rewrite(&mut self, line: LineId, text: &str, step: Step) -> Result<(), Problem> {
        self.edit(&std::iter::once(Change::Replace(line, text.to_owned())).collect(), Select::Same, step)
    }

    /// The fonts that texts can have.
    pub fn fonts(&self) -> &Fonts {
        &self.fonts
    }

    /// Adds the font of a file, or tells that it can't be read.
    pub fn add_font(&mut self, name: &str, file: Vec<u8>) -> Result<(), Problem> {
        self.fonts.add(name, file).map_err(|_| Problem::NoFont)
    }

    /// Opens the file that the tool which is tried has made. The part with the tool stays as it is.
    pub fn open_made(&mut self) -> Result<PartId, Problem> {
        let answer = self.part().and_then(|part| part.answer());
        let made = answer.and_then(|answer| answer.output.file.clone()).ok_or(Problem::NothingSelected)?;
        let file = FileKey::new(Layer::Project, &made.path);
        if let Some(open) = self.parts.iter().find(|part| part.file() == Some(&file)).map(Part::id) {
            self.show(open);
            return Err(Problem::AlreadyOpen);
        }
        let name = made.path.rsplit('/').next().unwrap_or(&made.path);
        let id = self.open(name, Some(file), Document::parse(&made.text));
        // It exists nowhere yet.
        self.note_saved(id, Document::default());
        Ok(id)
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
        let hidden = part.hidden().clone();
        part.change(Moment { document: applied.document, selection, hidden }, step);
        Ok(())
    }

    /// Shows what a tool would do with the settings it had last.
    pub fn try_tool(&mut self, viewing: &Viewing, tool: &'static Tool) -> Result<(), Problem> {
        let setup = self.begin(viewing, tool);
        let part = self.part_mut()?;
        part.trial = Some(Trial { tool, setup, outcome: None });
        part.version += 1;
        Ok(())
    }

    /// Leaves the tool that is tried.
    pub fn drop_tool(&mut self) {
        if let Ok(part) = self.part_mut() {
            part.trial = None;
        }
    }

    /// Which work is needed to know what the tool would do now. Nothing if no tool is tried or it is known.
    pub fn wanted(&self) -> Option<Work> {
        let part = self.part().filter(|part| part.trial().is_some() && part.outcome().is_none())?;
        Some(Work { part: part.id(), version: part.version })
    }

    /// The work that is [wanted](Editor::wanted).
    pub fn job(&self) -> Option<Job> {
        let (work, part) = (self.wanted()?, self.part()?);
        let trial = part.trial()?;
        let mut library = self.library.used_by(part.document());
        self.library.files().filter(|file| file.path.starts_with("p/")).for_each(|file| library.list(file.clone()));
        let font = trial.tool.fields.iter().find(|field| field.kind == Kind::Font);
        let font = font.and_then(|field| trial.setup.get(field.id));
        Some(Job {
            work,
            tool: trial.tool,
            setup: trial.setup.clone(),
            document: part.document().clone(),
            selection: part.selection().clone(),
            file: part.file().cloned(),
            library: Arc::new(library),
            fonts: font.map(|name| self.fonts.only(name)).unwrap_or_default(),
            palette: self.palette.clone(),
            place: self.place(),
        })
    }

    /// Takes the result of a [`Job`]. One that comes too late is left out.
    pub fn answer(&mut self, result: JobResult) -> Result<(), Problem> {
        let Some(part) = self.parts.iter_mut().find(|part| part.id() == result.work.part) else { return Ok(()) };
        let version = part.version;
        let before = part.document().clone();
        let Some(trial) = part.trial.as_mut().filter(|_| version == result.work.version) else {
            tracing::debug!("a result came too late");
            return Ok(());
        };
        let answer = match result.output {
            Ok(output) => {
                let Ok(applied) = before.apply(&output.edit) else { return Ok(()) };
                let changed = applied.document.difference(&before).changed.into_iter().collect();
                Ok(Answer { output, document: applied.document, changed, added: applied.inserted })
            }
            Err(refusal) => Err(refusal),
        };
        trial.outcome = Some((version, answer));
        Ok(())
    }

    /// Makes what the tool shows real.
    pub fn apply_tool(&mut self) -> Result<Answer, Problem> {
        let part = self.part_mut()?;
        let Some(outcome) = part.outcome().cloned() else { return Err(Problem::NothingSelected) };
        let answer = outcome?;
        let selection = match &answer.output.select {
            Select::Same => part.selection().clone(),
            Select::Added => Selection { lines: answer.added.iter().copied().collect(), ..Selection::default() },
            Select::These(selection) => selection.clone(),
        };
        part.trial = None;
        let hidden = answer.output.hide.as_ref().map_or_else(
            || part.hidden().clone(),
            |hide| {
                let added = hide.added.iter().filter_map(|at| answer.added.get(*at));
                Selection { lines: hide.lines.iter().chain(added).copied().collect(), ..Selection::default() }
            },
        );
        if answer.output.edit.is_empty() && hidden == *part.hidden() {
            // It has found something without changing it.
            self.select(selection)?;
        } else {
            part.change(Moment { document: answer.document.clone(), selection, hidden }, Step::New);
        }
        Ok(answer)
    }

    /// Lets a tool do its work at once, for one that is quick. One that is tried stays open.
    pub fn apply_now(&mut self, tool: &'static Tool, setup: Setup) -> Result<Answer, Problem> {
        tool.check(&setup)?;
        let tried = self.part_mut()?.trial.replace(Trial { tool, setup, outcome: None });
        let result = self.job().map(|job| job.run(&|_| {})).map_or(Ok(()), |result| self.answer(result));
        let answer = result.and_then(|()| self.apply_tool());
        self.part_mut()?.trial = tried;
        answer
    }

    /// Where new lines go.
    pub(crate) fn place(&self) -> Place {
        Place::End
    }
}
