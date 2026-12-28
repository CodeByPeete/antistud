use std::collections::BTreeMap;

use decimal::Decimal;
use ldraw::{Colour, Point, Shape};
use mesh::crossing::{front, triangles};
use mesh::drawing::{overlap, turn};
use mesh::{BoxTree, Placement, Vector};

use crate::crossing::finished;
use crate::draft::{Draft, Extent, Piece, ShapeId};
use crate::rectangles::join_triangles;
use crate::settings::{Kind, Start, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

settings! {
    /// Cuts the selected surfaces out of all others that are shown behind or in front of them, like a stencil. The pieces lie on the
    /// others and get the colours of the stencil.
    pub struct Slice {
        /// From where somebody looks through the stencil. Only the directions of its axes count: to the right, down
        /// and away.
        view: Placement<Decimal> = Placement::IDENTITY, "Seen from", Kind::Frame,
            "The selection is laid over the rest as it is seen from there.", start Start::View;
        /// Whether triangles are joined to quads afterwards.
        join: bool = true, "Join triangles", Kind::Switch, "Makes quads where two of the pieces form one.";
    }
}

/// A triangle, and how it is seen: its x and y there.
struct Seen {
    shape: ShapeId,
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
    fn seen<'a>(&self, id: ShapeId, shape: &'a Shape) -> impl Iterator<Item = Seen> + 'a {
        let [right, down, _] = self.view.matrix.columns();
        let flat = move |point: Point| Vector([right.dot(point), down.dot(point), Decimal::ZERO]);
        let seen = triangles(shape.points()).map(move |corners| Seen { shape: id, corners, flat: corners.map(flat) });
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
    const TITLE: &'static str = "Cut with a stencil";
    const SECTION: Section = Section::Cut;
    const FORMERLY: &'static [&'static str] = &["SlicerPro"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let stencils = Extent::Selection.shapes(&draft, Piece::is_face);
        if stencils.is_empty() {
            return Err(Refusal::NeedsSelection("the surfaces to cut out".into()));
        }
        let is_target = |line| !input.selection.lines.contains(&line) && !input.hidden.lines.contains(&line);
        let others = draft.pieces().filter(|(_, piece)| piece.is_face() && piece.line().is_some_and(is_target));
        let targets: Vec<Seen> = others.flat_map(|(id, piece)| self.seen(id, &piece.shape)).collect();
        let tree = BoxTree::new(targets.iter().map(|target| target.flat), 0.0);
        let mut cut: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for (at, stencil) in stencils.iter().enumerate() {
            (input.progress)(at as f32 / stencils.len() as f32);
            let Some(Piece { shape, .. }) = draft.get(*stencil) else { continue };
            for stencil in self.seen(*stencil, shape) {
                for target in tree.near(&stencil.flat).into_iter().map(|at| &targets[at]) {
                    let mut pieces = self.pieces(shape.colour, &stencil, target).peekable();
                    if pieces.peek().is_some() {
                        cut.entry(target.shape).or_default().extend(pieces);
                    }
                }
            }
        }
        let (first, surfaces) = (draft.next(), cut.len());
        cut.into_iter().for_each(|(target, pieces)| _ = draft.swap(target, pieces));
        if self.join {
            join_triangles(&mut draft, first);
        }
        let pieces = draft.pieces().filter(|(id, _)| *id >= first).count();
        let counts = vec![Count::new(pieces, "piece", "pieces"), Count::new(surfaces, "cut surface", "cut surfaces")];
        Ok(Output { edit: draft.finish(), select: Select::These(<_>::default()), counts, ..Output::default() })
    }
}
