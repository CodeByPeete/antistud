use std::borrow::Borrow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{
    Colour, Document, Drawn, FileKey, Library, Line, LineId, Meaning, Outline, Placed, Point, Shape, ShapeKind, flatten,
};
use mesh::{Matrix, Placement, VertexKey};

use crate::{Grip, Kinds, Selection, measure};

/// Longer texts from outside are not pasted.
const LONGEST: usize = 64 << 20;

/// What was copied: a small part of its own, whose surfaces go counter-clockwise around their fronts.
#[derive(Clone, Debug, Default)]
pub struct Clip(Document);

impl Clip {
    /// What is selected as lines that can go anywhere. A shape counts as selected if all its points are.
    pub fn selected(document: &Document, file: Option<&FileKey>, library: &Library, selection: &Selection) -> Self {
        let shapes = flatten(document, file, library).shapes;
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
            let own = line.meaning().shape();
            let is_whole =
                selection.lines.contains(&item.line) || own.is_some_and(|shape| selection.has_points(shape.ends()));
            if !is_whole {
                let chosen = within.iter().filter(|it| selection.holds(it) || selection.has_points(it.shape.ends()));
                for Placed { shape, clockwise, .. } in chosen {
                    let shape = if *clockwise == Some(true) { shape.flipped() } else { shape.clone() };
                    lines.push(shape.to_string());
                    cover(&shape);
                }
                continue;
            }
            lines.extend(item.companions().filter_map(|id| Some(document.line(id)?.text().to_owned())));
            let turns = item.clockwise == Some(true);
            // Names of numbers mean nothing in other parts.
            lines.push(match (own, line.meaning()) {
                (Some(_), _) if turns || line.names_constants() => restated(line, turns),
                (_, Meaning::Reference(reference)) if line.names_constants() => reference.to_string(),
                _ => line.text().to_owned(),
            });
            own.into_iter().for_each(|shape| cover(shape));
            within.iter().for_each(|placed| cover(&placed.shape));
        }
        let alone = selection.points.iter().filter(|(key, _)| !covered.contains(key));
        lines.extend(alone.filter_map(|(_, point)| {
            Shape::new(ShapeKind::Vertex, Colour::MAIN, &[*point]).map(|shape| shape.to_string())
        }));
        Self::of(&lines)
    }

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

    fn of<S: Borrow<str>>(lines: &[S]) -> Self {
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
    pub fn lines(&self, kinds: Kinds, clockwise: bool) -> Vec<String> {
        let is_kept = |line: &Arc<Line>| line.meaning().shape().is_none_or(|shape| kinds.has(shape.kind()));
        let others = self.0.lines().filter(|line| !is_kept(line)).map(|line| line.id()).collect();
        let others = Outline::accompanied(&self.0, others);
        let shown = |line: &Arc<Line>| match line.meaning().shape() {
            _ if others.contains(&line.id()) => None,
            Some(shape) if clockwise && shape.kind().is_face() => Some(restated(line, true)),
            _ => Some(line.text().to_owned()),
        };
        self.0.lines().filter_map(shown).collect()
    }

    /// The same somewhere else. Nothing if nothing in it can move.
    pub fn moved(&self, by: &Placement<Decimal>, tidy: Tidy) -> Option<Self> {
        let all = Selection { lines: self.0.lines().map(|line| line.id()).collect(), ..Selection::default() };
        let mut grip = Grip::new(&self.0, &all, tidy);
        let applied = (!grip.is_empty()).then(|| self.0.apply(&grip.moved(by)).ok())?;
        applied.map(|applied| Self(applied.document))
    }
}

/// What a line with a shape says without names for numbers, and seen from the other side if it `turns`.
fn restated(line: &Line, turns: bool) -> String {
    let mut line = line.clone();
    if let Some(shape) = line.shape_mut().filter(|_| turns) {
        shape.flip();
    }
    line.text().to_owned()
}
