//! Copying lines, also out of used files, and putting them into a part.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ldraw::{Change, Document, Drawn, Line, LineId, Meaning, Outline, Placed, Point, Shape, ShapeKind, flatten};
use mesh::{Matrix, VertexKey};
use tools::{Kinds, Select, Selection, drawn, measure};

use crate::{Editor, Problem, Step, Viewing};

/// Longer texts from outside are not pasted.
const LONGEST: usize = 64 << 20;

/// What was copied: a small part of its own.
#[derive(Clone, Debug, Default)]
pub struct Clip(Document);

impl Clip {
    /// Lines from outside. Notes about measures are left out, as they only tell what other lines say.
    pub fn read(text: &str) -> Option<Self> {
        let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with("0 //~")).collect();
        (text.len() <= LONGEST).then(|| Self::of(&lines))
    }

    fn of<S: std::borrow::Borrow<str>>(lines: &[S]) -> Self {
        Self(Document::read(lines.join("\n").as_bytes()))
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether something in it can be seen in a part.
    pub fn draws(&self) -> bool {
        self.0.lines().any(|line| Drawn::of(line.meaning()).is_some())
    }

    /// The single point it holds, if that is all: it can be used as coordinates.
    pub fn point(&self) -> Option<Point> {
        let mut lines = self.0.lines().filter(|line| *line.meaning() != Meaning::Blank);
        match (lines.next()?.meaning(), lines.next()) {
            (Meaning::Shape(shape), None) if shape.kind() == ShapeKind::Vertex => Some(shape.points()[0]),
            _ => None,
        }
    }

    /// As text for other programs. Measuring lines are followed by what they show, seen in `axes`.
    pub fn text(&self, axes: &Matrix<decimal::Decimal>) -> String {
        let mut text = String::new();
        for line in self.0.lines() {
            let note = match line.meaning() {
                Meaning::Shape(shape) => measure::comment(shape, axes),
                _ => None,
            };
            for part in std::iter::once(line.text()).chain(note.as_deref()) {
                text.push_str(part);
                text.push('\n');
            }
        }
        text
    }

    /// Its lines without the kinds that can't be selected.
    pub(crate) fn lines(&self, kinds: &Kinds) -> Vec<String> {
        let wanted = self.0.lines().filter(|line| match line.meaning() {
            Meaning::Shape(shape) => match shape.kind() {
                ShapeKind::Vertex => kinds.points,
                ShapeKind::Line | ShapeKind::Distance => kinds.lines,
                ShapeKind::Triangle | ShapeKind::Protractor => kinds.triangles,
                ShapeKind::Quad => kinds.quads,
                ShapeKind::Conditional => kinds.conditionals,
            },
            _ => true,
        });
        wanted.map(|line| line.text().to_owned()).collect()
    }
}

impl Editor {
    /// What is selected as lines that can go anywhere. A shape counts as selected if all its points are.
    pub(crate) fn selected_lines(&self) -> Result<Clip, Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let (document, selection) = (part.document(), part.selection());
        let shapes = flatten(document, part.file(), self.library()).shapes;
        let mut inside: HashMap<LineId, Vec<&Placed>> = HashMap::new();
        for placed in shapes.iter().filter(|placed| placed.inside.is_some()) {
            inside.entry(placed.line).or_default().push(placed);
        }
        let is_held = |shape: &Shape| {
            let ends = if shape.kind() == ShapeKind::Conditional { 2 } else { shape.points().len() };
            shape.points()[..ends].iter().all(|point| selection.points.contains_key(&VertexKey::new(*point)))
        };
        let mut lines = Vec::new();
        let mut covered = HashSet::new();
        let mut cover = |shape: &Shape| covered.extend(shape.points().iter().map(|point| VertexKey::new(*point)));
        let outline = Outline::new(document);
        let drawn: HashMap<LineId, _> = outline.items.iter().map(|item| (item.line, item)).collect();
        for line in document.lines() {
            let within = inside.get(&line.id()).map_or(&[][..], Vec::as_slice);
            let own = Drawn::of(line.meaning());
            let is_whole =
                selection.lines.contains(&line.id()) || matches!(own, Some(Drawn::Shape(shape)) if is_held(shape));
            let item = drawn.get(&line.id());
            if is_whole {
                if item.is_some_and(|item| item.inverted) {
                    lines.push("0 BFC INVERTNEXT".to_owned());
                }
                lines.push(line.text().to_owned());
                if let Some(Drawn::Shape(shape)) = own {
                    cover(shape);
                }
                within.iter().for_each(|placed| cover(&placed.shape));
                continue;
            }
            for placed in within.iter().filter(|placed| selection.holds(placed) || is_held(&placed.shape)) {
                // Its front has to stay the front among the lines of the part.
                let around = item.and_then(|item| item.clockwise);
                let is_turned = around.zip(placed.clockwise).is_some_and(|(around, own)| around != own);
                let shape = if is_turned { placed.shape.clone().flipped() } else { placed.shape.clone() };
                lines.push(shape.to_string());
                cover(&shape);
            }
        }
        let alone = selection.points.iter().filter(|(key, _)| !covered.contains(key));
        lines.extend(alone.filter_map(|(_, point)| {
            Shape::new(ShapeKind::Vertex, ldraw::Colour::MAIN, &[*point]).map(|shape| shape.to_string())
        }));
        Ok(Clip::of(&lines))
    }

    /// Remembers what is selected. Answers with the text for other programs, or nothing if nothing is selected.
    pub fn copy(&mut self, viewing: &Viewing) -> Result<Option<String>, Problem> {
        self.clip = self.selected_lines()?;
        let axes = if viewing.handling.is_global { Matrix::IDENTITY } else { self.pivot().matrix };
        Ok((!self.clip.is_empty()).then(|| self.clip.text(&axes)))
    }

    /// Deletes what is selected, and shapes of which all points are selected, or even one if neighbours follow.
    pub fn delete(&mut self) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let (document, selection) = (part.document(), part.selection());
        if selection.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let is_held = |point: &Point| selection.points.contains_key(&VertexKey::new(*point));
        let mut changes = Vec::new();
        let mut before: Option<&Arc<Line>> = None;
        for line in document.lines() {
            let is_deleted = selection.lines.contains(&line.id())
                || drawn(line.meaning()).is_some_and(|(shape, _)| match shape.points() {
                    points if self.moves_neighbours => points.iter().any(is_held),
                    points => points.iter().all(is_held),
                });
            if is_deleted {
                // What turns the next file inside out goes with that file.
                let turns = before.filter(|before| {
                    *before.meaning() == Meaning::InvertNext && matches!(line.meaning(), Meaning::Reference(_))
                });
                changes.extend(turns.into_iter().chain([line]).map(|line| Change::Remove(line.id())));
            }
            before = Some(line);
        }
        self.edit(&changes.into_iter().collect(), Select::These(Selection::default()), Step::New)
    }

    /// What was copied last.
    pub const fn clip(&self) -> &Clip {
        &self.clip
    }

    /// Adds what was copied, as far as its kinds can be selected, and selects it. Neighbours don't move from then on,
    /// unless the user wants that, so that the copy can be pulled off what it came from.
    pub fn paste(&mut self, clip: &Clip, viewing: &Viewing) -> Result<(), Problem> {
        let lines = clip.lines(&viewing.kinds);
        if clip.is_empty() || lines.is_empty() {
            return Err(Problem::NothingCopied);
        }
        self.moves_neighbours &= viewing.handling.keeps_neighbours;
        self.insert(lines)
    }

    /// Adds lines in one step and selects what can be seen of them.
    pub(crate) fn insert(&mut self, lines: Vec<String>) -> Result<(), Problem> {
        let edit = std::iter::once(Change::Insert(self.place(), lines)).collect();
        self.edit(&edit, Select::Added, Step::New)?;
        let part = self.part().ok_or(Problem::NoPart)?;
        let mut selection = part.selection().clone();
        selection.lines.retain(|id| part.document().line(*id).is_some_and(|line| Drawn::of(line.meaning()).is_some()));
        self.select(selection)
    }
}
