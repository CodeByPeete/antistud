use std::collections::HashMap;

use ldraw::{Meaning, Outline, Placed, Shape, ShapeKind};

use crate::draft::{Draft, Extent, ShapeId};
use crate::files::inverting_line;
use crate::rectangles::{RECTANGLES, turns};
use crate::settings::{Kind, settings};
use crate::sound::is_line;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

settings! {
    /// Splits every quad into two triangles.
    pub struct SplitTriangles {
        /// Whether quads are split.
        quads: bool = true, "Split quads", Kind::Switch, "";
        /// Whether rect primitives become lines and surfaces of the part first.
        primitives: bool = false, "Take rect primitives apart", Kind::Switch,
            "rect.dat and its variants are replaced by the quad and the lines in them.";
        /// What is split.
        scope: Extent = Extent::Selection, "Work on", Extent::KIND, "";
    }
}

/// The two triangles of a quad. If it is crossed they share the side where it isn't. A quad that is only a line has none.
fn halves(quad: &Shape) -> Option<[Shape; 2]> {
    let corners @ [a, b, c, d] = <[_; 4]>::try_from(quad.points()).ok().filter(|_| quad.kind() == ShapeKind::Quad)?;
    if is_line(&corners) {
        return None;
    }
    let against = turns(corners);
    let triangles = match against.iter().filter(|is_against| **is_against).count() {
        2 if against[1] => [[b, a, c], [c, d, b]],
        2 => [[a, b, d], [d, c, a]],
        _ => [[a, b, c], [c, d, a]],
    };
    Some(triangles.map(|corners| Shape::triangle(quad.colour, corners)))
}

/// Splits those of these surfaces that are quads. Tells what there is then.
pub(crate) fn split_quads(draft: &mut Draft, faces: Vec<ShapeId>) -> Vec<ShapeId> {
    let split = |id| match draft.get(id).and_then(|piece| halves(&piece.shape)) {
        Some(halves) => draft.swap(id, halves),
        None => vec![id],
    };
    faces.into_iter().flat_map(split).collect()
}

impl Operation for SplitTriangles {
    const ID: &'static str = "split-triangles";
    const TITLE: &'static str = "Split into triangles";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &["Unrectifier", "Split quads"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let mut primitives = 0;
        if self.primitives {
            let is_wanted = |line| self.scope == Extent::Part || input.selection.lines.contains(&line);
            let is_rectangle = |line| match input.document.line(line).map(|line| line.meaning()) {
                Some(Meaning::Reference(reference)) => {
                    RECTANGLES.iter().any(|(name, _)| reference.name.trim().eq_ignore_ascii_case(name))
                }
                _ => false,
            };
            let items = Outline::new(input.document).items.into_iter();
            let wanted = items.filter(|item| is_wanted(item.line) && is_rectangle(item.line));
            let facing: HashMap<_, _> = wanted.map(|item| (item.line, item.clockwise)).collect();
            for inside in input.flattened().shapes.chunk_by(|a, b| a.line == b.line) {
                let Some(here) = facing.get(&inside[0].line) else { continue };
                // The part may count its corners the other way round than the primitive.
                let turns = |placed: &Placed| placed.clockwise.zip(*here).is_some_and(|(there, here)| there != here);
                let shape = |placed: &Placed| {
                    let shape = placed.shape.clone();
                    if turns(placed) { shape.flipped() } else { shape }
                };
                draft.swap_line(inside[0].line, inside.iter().map(shape));
                if let Some(line) = inverting_line(input.document, inside[0].line) {
                    draft.swap_line(line, []);
                }
                primitives += 1;
            }
        }
        let faces = self.scope.shapes(&draft, |piece| self.quads && piece.is_face());
        let before = faces.len();
        let quads = split_quads(&mut draft, faces).len() - before;
        if quads + primitives == 0 && self.scope == Extent::Selection {
            return Err(Refusal::NeedsSelection(if self.quads { "quads" } else { "rect primitives" }.into()));
        }
        let counts = vec![
            Count::new(quads, "quad split", "quads split"),
            Count::new(primitives, "rect primitive taken apart", "rect primitives taken apart"),
        ];
        Ok(Output { edit: draft.finish(), select: Select::Added, counts, ..Output::default() })
    }
}
