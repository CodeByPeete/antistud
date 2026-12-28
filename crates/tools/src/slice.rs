use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, LineId, Point, Shape};
use mesh::crossing::{front, triangles};
use mesh::drawing::{overlap, turn};
use mesh::{BoxTree, Placement, Vector};

use crate::crossing::finished;
use crate::settings::{Kind, Lines, Start, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section};

settings! {
    /// Cuts the selected surfaces out of all others behind or in front of them, like a stencil. The pieces lie on the
    /// others and get the colours of the stencil.
    pub struct Slice {
        /// From where somebody looks through the stencil. Only the directions of its axes count: to the right, down
        /// and away.
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame,
            "The selection is laid over the rest as it is seen from there.", start Start::View;
        /// Whether triangles are joined to quads afterwards.
        join: bool = true, "Join triangles", Kind::Switch, "Makes quads where two of the pieces form one.";
        /// Lines that stay as they are.
        hidden: Lines = Lines::default(), "Hidden lines", Kind::Text, "What isn't shown stays whole.", start Start::Hidden;
    }
}

/// Joins triangles that form a quad.
///
/// It does nothing yet: the tool that joins surfaces does this.
pub(crate) fn join_triangles(shapes: Vec<Shape>) -> Vec<Shape> {
    shapes
}

/// A triangle, and how it is seen: its x and y there.
struct Seen {
    line: LineId,
    corners: [Point; 3],
    flat: [Point; 3],
}

impl Seen {
    /// The point of the triangle that is seen at a place.
    fn point_at(&self, place: Point) -> Option<Point> {
        let [a, b, c] = self.corners;
        let [start, right, left] = self.flat;
        let size = turn(self.flat);
        let [to_b, to_c] = [[start, place, left], [start, right, place]].map(|part| turn(part).checked_div(size));
        Some(a + (b - a) * to_b? + (c - a) * to_c?)
    }
}

impl Slice {
    /// The triangles of a surface. What is seen from the side has no area to cut or to cover something with.
    fn seen<'a>(&self, line: LineId, shape: &'a Shape) -> impl Iterator<Item = Seen> + 'a {
        let [right, down, _] = self.view.matrix.columns();
        let flat = move |point: Point| Vector([right.dot(point), down.dot(point), Decimal::ZERO]);
        let seen = triangles(shape.points()).map(move |corners| Seen { line, corners, flat: corners.map(flat) });
        seen.filter(|seen| !turn(seen.flat).is_zero())
    }

    /// The pieces of a triangle that a triangle of the stencil covers.
    fn pieces(&self, colour: Colour, stencil: &Seen, target: &Seen) -> impl Iterator<Item = Shape> {
        let corners = overlap(stencil.flat, target.flat).into_iter().filter_map(|corner| target.point_at(corner));
        let corners: Vec<Point> = corners.collect();
        let [.., away] = self.view.matrix.columns();
        (2..corners.len()).filter_map(move |at| {
            let [a, b, c] = [0, at - 1, at].map(|at| corners[at]);
            let faces_away = front([a, b, c]).dot(away).is_negative();
            finished(Shape::triangle(colour, if faces_away { [a, c, b] } else { [a, b, c] }))
        })
    }
}

impl Operation for Slice {
    const ID: &'static str = "slice";
    const TITLE: &'static str = "Slice with a plane";
    const SECTION: Section = Section::Cut;
    const FORMERLY: &'static [&'static str] = &["SlicerPro"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let stencils: Vec<_> = input.selected_shapes().filter(|(_, shape)| shape.kind().is_face()).collect();
        if stencils.is_empty() {
            return Err(Refusal::NeedsSelection("the surfaces to cut out".into()));
        }
        let is_target = |line| !input.selection.lines.contains(&line) && !self.hidden.0.contains(&line);
        let others = input.own_shapes().filter(|(line, shape)| shape.kind().is_face() && is_target(*line));
        let targets: Vec<Seen> = others.flat_map(|(line, shape)| self.seen(line, shape)).collect();
        let tree = BoxTree::new(targets.iter().map(|target| target.flat), 0.0);
        let mut pieces = Vec::new();
        let mut cut = BTreeSet::new();
        for (at, (line, shape)) in stencils.iter().enumerate() {
            (input.progress)(at as f32 / stencils.len() as f32);
            for stencil in self.seen(*line, shape) {
                for target in tree.near(&stencil.flat).into_iter().map(|at| &targets[at]) {
                    let before = pieces.len();
                    pieces.extend(self.pieces(shape.colour, &stencil, target));
                    if pieces.len() > before {
                        cut.insert(target.line);
                    }
                }
            }
        }
        let pieces = if self.join { join_triangles(pieces) } else { pieces };
        let counts =
            vec![Count::new(pieces.len(), "piece", "pieces"), Count::new(cut.len(), "cut surface", "cut surfaces")];
        Ok(Output { counts, ..Output::replacing(cut, input.place, &pieces) })
    }
}
