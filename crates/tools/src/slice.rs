use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Change, Edit, LineId, Point, Shape};
use mesh::crossing::triangles;
use mesh::overlap::{Flat, overlap, turn};
use mesh::{Bounds, BoxTree, Placement, Vector};

use crate::Selection;
use crate::settings::{Kind, Lines, Start, settings};
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

/// Places of new coordinates.
const PLACES: i32 = 6;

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

/// A triangle, and how it is seen.
struct Seen {
    line: LineId,
    corners: [Point; 3],
    flat: [Flat; 3],
}

impl Seen {
    /// The point of the triangle that is seen at a place.
    fn point_at(&self, place: Flat) -> Option<Point> {
        let [a, b, c] = self.corners;
        let [start, right, left] = self.flat;
        let size = turn(self.flat);
        let to_b = turn([start, place, left]).checked_div(size)?;
        let to_c = turn([start, right, place]).checked_div(size)?;
        Some(a + (b - a) * to_b + (c - a) * to_c)
    }

    fn bounds(&self) -> Bounds {
        Bounds::of(self.flat.iter().map(|[x, y]| Vector([x.to_f64(), y.to_f64(), 0.0])))
    }
}

impl Slice {
    fn seen<'a>(&self, line: LineId, shape: &'a Shape) -> impl Iterator<Item = Seen> + 'a {
        let [right, down, _] = self.view.matrix.columns();
        let flat = move |point: Point| [right.dot(point), down.dot(point)];
        triangles(shape.points()).map(move |corners| Seen { line, corners, flat: corners.map(flat) })
    }

    /// The pieces of a triangle that a stencil covers.
    fn pieces(&self, stencil: &Shape, part: &Seen, target: &Seen) -> Vec<Shape> {
        let corners = overlap(part.flat, target.flat).into_iter().filter_map(|corner| target.point_at(corner));
        let corners: Vec<Point> = corners.collect();
        let [.., away] = self.view.matrix.columns();
        let fan = (2..corners.len()).map(|at| [corners[0], corners[at - 1], corners[at]]);
        let pieces = fan.map(|[a, b, c]| {
            let faces_away = (b - a).cross(c - a).dot(away).is_negative();
            Shape::triangle(stencil.colour, if faces_away { [a, c, b] } else { [a, b, c] })
        });
        pieces.filter_map(|piece| sound(piece.map(|point| rounded_point(point, PLACES)))).collect()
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
        // What is seen from the side has no area to cut.
        let targets: Vec<Seen> = targets.into_iter().filter(|target| !turn(target.flat).is_zero()).collect();
        let tree = BoxTree::new(&targets.iter().map(Seen::bounds).collect::<Vec<_>>());
        let mut pieces = Vec::new();
        let mut cut = BTreeSet::new();
        for (at, (line, stencil)) in stencils.iter().enumerate() {
            (input.progress)(at as f32 / stencils.len() as f32);
            for part in self.seen(*line, stencil) {
                for target in tree.touching(&part.bounds()) {
                    let new = self.pieces(stencil, &part, &targets[target]);
                    if !new.is_empty() {
                        cut.insert(targets[target].line);
                        pieces.extend(new);
                    }
                }
            }
        }
        let pieces = if self.join { join_triangles(pieces) } else { pieces };
        let counts =
            vec![Count::new(pieces.len(), "piece", "pieces"), Count::new(cut.len(), "cut surface", "cut surfaces")];
        let mut changes: Vec<Change> = cut.into_iter().map(Change::Remove).collect();
        if !pieces.is_empty() {
            changes.push(Change::Insert(input.place, pieces.iter().map(ToString::to_string).collect()));
        }
        Ok(Output { edit: Edit { changes }, select: Select::These(Selection::default()), counts, ..Output::default() })
    }
}
