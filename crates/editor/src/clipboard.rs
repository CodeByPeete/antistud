//! Copying lines, also out of used files, and putting them into a part.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Document, Drawn, Line, LineId, Meaning, Outline, Placed, Point, Shape, ShapeKind, flatten};
use mesh::{Matrix, Placement, VertexKey};
use tools::{Grip, Kinds, Select, Selection, drawn, measure};

use crate::{Editor, Problem, Step, Viewing};

/// Longer texts from outside are not pasted.
const LONGEST: usize = 64 << 20;

/// What was copied: a small part of its own, whose surfaces go counter-clockwise around their fronts.
#[derive(Clone, Debug, Default)]
pub struct Clip(Document);

impl Clip {
    /// Lines from outside, if all of them are lines of a part and something in them can be seen. Notes about measures
    /// are left out, as they only tell what other lines say.
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > LONGEST {
            return None;
        }
        let clip = Self::of(&text.lines().filter(|line| !line.starts_with("0 //~")).collect::<Vec<_>>());
        let is_valid = clip.0.lines().all(|line| !matches!(line.meaning(), Meaning::Faulty(_)));
        (is_valid && clip.0.lines().any(|line| Drawn::of(line.meaning()).is_some())).then_some(clip)
    }

    fn of<S: std::borrow::Borrow<str>>(lines: &[S]) -> Self {
        Self(Document::read(lines.join("\n").as_bytes()))
    }

    /// Whether there is nothing in it.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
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
    pub fn text(&self, axes: &Matrix<Decimal>) -> String {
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

    /// Its lines without the kinds that can't be selected, for a part whose surfaces go this way around their fronts.
    fn lines(&self, kinds: Kinds, clockwise: bool) -> Vec<String> {
        let shown = |line: &Arc<Line>| match drawn(line.meaning()) {
            Some((shape, _)) if !kinds.has(shape.kind()) => None,
            Some((shape, is_textured)) if clockwise && shape.kind().is_face() => {
                Some(written(&shape.flipped(), is_textured))
            }
            _ => Some(line.text().to_owned()),
        };
        self.0.lines().filter_map(shown).collect()
    }

    /// The same somewhere else. Nothing if nothing in it can move.
    pub(crate) fn moved(&self, by: &Placement<Decimal>, tidy: Tidy) -> Option<Self> {
        let all = Selection { lines: self.0.lines().map(|line| line.id()).collect(), ..Selection::default() };
        let mut grip = Grip::new(&self.0, &all, tidy);
        let applied = (!grip.is_empty()).then(|| self.0.apply(&grip.moved(by)).ok())?;
        applied.map(|applied| Self(applied.document))
    }
}

/// The line for a shape. `is_textured` tells whether it is a `0 !:` line.
fn written(shape: &Shape, is_textured: bool) -> String {
    if is_textured { format!("0 !: {shape}") } else { shape.to_string() }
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
        let mut lines = Vec::new();
        let mut covered = HashSet::new();
        let mut cover = |shape: &Shape| covered.extend(shape.points().iter().map(|point| VertexKey::new(*point)));
        for item in Outline::new(document).items {
            let Some(line) = document.line(item.line) else { continue };
            let within = inside.get(&item.line).map_or(&[][..], Vec::as_slice);
            let own = drawn(line.meaning());
            let is_whole = selection.lines.contains(&item.line)
                || own.is_some_and(|(shape, _)| selection.has_points(shape.ends()));
            if !is_whole {
                let chosen = within.iter().filter(|it| selection.holds(it) || selection.has_points(it.shape.ends()));
                for Placed { shape, clockwise, .. } in chosen {
                    let shape = if *clockwise == Some(true) { shape.flipped() } else { shape.clone() };
                    lines.push(shape.to_string());
                    cover(&shape);
                }
                continue;
            }
            if item.inverted.is_some() {
                lines.push("0 BFC INVERTNEXT".to_owned());
            }
            // Names of numbers mean nothing in other parts.
            lines.push(match (own, line.meaning()) {
                (Some((shape, is_textured)), _) if item.clockwise == Some(true) => {
                    written(&shape.flipped(), is_textured)
                }
                (Some((shape, is_textured)), _) if line.names_constants() => written(shape, is_textured),
                (_, Meaning::Reference(reference)) if line.names_constants() => reference.to_string(),
                _ => line.text().to_owned(),
            });
            own.into_iter().for_each(|(shape, _)| cover(shape));
            within.iter().for_each(|placed| cover(&placed.shape));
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
    pub fn delete(&mut self, viewing: &Viewing) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let (document, selection) = (part.document(), part.selection());
        if selection.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let is_deleted = |line: &Line| {
            let points = drawn(line.meaning()).map(|(shape, _)| shape.points());
            selection.lines.contains(&line.id())
                || points.is_some_and(|points| match viewing.handling.takes_neighbours {
                    true => points.iter().any(|point| selection.has_points(&[*point])),
                    false => selection.has_points(points),
                })
        };
        let mut lines: BTreeSet<_> = document.lines().filter(|line| is_deleted(line)).map(|line| line.id()).collect();
        // What turns a file inside out goes with that file.
        let items = Outline::new(document).items;
        let turns: Vec<_> =
            items.iter().filter(|item| lines.contains(&item.line)).filter_map(|item| item.inverted).collect();
        lines.extend(turns);
        let edit = lines.into_iter().map(Change::Remove).collect();
        self.edit(&edit, Select::These(Selection::default()), Step::New)
    }

    /// What was copied last.
    pub const fn clip(&self) -> &Clip {
        &self.clip
    }

    /// Adds what was copied, as far as its kinds can be selected, and selects it. Neighbours don't move from then on,
    /// unless the user wants that, so that the copy can be pulled off what it came from.
    pub fn paste(&mut self, clip: &Clip, viewing: &mut Viewing) -> Result<(), Problem> {
        self.insert(clip, viewing.kinds)?;
        viewing.handling.takes_neighbours &= viewing.handling.keeps_neighbours;
        Ok(())
    }

    /// Adds what was copied in one step and selects what can be seen of it.
    pub(crate) fn insert(&mut self, clip: &Clip, kinds: Kinds) -> Result<(), Problem> {
        let lines = clip.lines(kinds, self.adds_clockwise());
        if clip.is_empty() || lines.is_empty() {
            return Err(Problem::NothingCopied);
        }
        self.edit(&std::iter::once(Change::Insert(self.place(), lines)).collect(), Select::Added, Step::New)?;
        let part = self.part().ok_or(Problem::NoPart)?;
        let mut selection = part.selection().clone();
        selection.lines.retain(|id| part.document().line(*id).is_some_and(|line| Drawn::of(line.meaning()).is_some()));
        self.select(selection)
    }
}
