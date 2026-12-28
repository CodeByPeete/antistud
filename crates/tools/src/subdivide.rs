use std::collections::{BTreeSet, HashMap, HashSet};

use decimal::Decimal;
use ldraw::{Colour, Point, Shape, ShapeKind};
use mesh::{Vector, VertexKey};

use crate::divide::pair;
use crate::draft::{Corner, Draft, Piece, ShapeId};
use crate::settings::{choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::triangles::split_quad;

/// How many places the new points have.
const PLACES: i32 = 6;

choice! {
    /// What surfaces are divided into.
    pub enum Division {
        /// Every surface gets a quad at each corner, as in the method of Catmull and Clark.
        Quads = "quads", "Quads";
        /// Every triangle gets four, as in the method of Loop.
        Triangles = "triangles", "Triangles";
    }
}

settings! {
    /// Divides the selected surfaces into smaller ones and makes them rounder.
    pub struct Subdivide {
        /// What they are divided into.
        into: Division = Division::Quads, "Divide into", Division::KIND,
            "Points on lines stay where they are. All conditional lines of the part are removed.";
    }
}

/// The other ends of the edges at a point, once for each surface.
fn beside(draft: &Draft, corner: Corner) -> Vec<Point> {
    let around = |corners: &[Corner]| {
        let at = corners.iter().position(|other| *other == corner).unwrap_or(0);
        [1, corners.len() - 1].map(|step| draft.point(corners[(at + step) % corners.len()]))
    };
    draft.faces_at(corner).flat_map(|(_, face)| around(face.corners())).collect()
}

/// Whether a point stays where it is: beside something that isn't divided it would tear a gap.
fn stays(draft: &Draft, corner: Corner, divided: &HashSet<ShapeId>) -> bool {
    let holds = |id, piece: &Piece| piece.shape.kind() == ShapeKind::Line || piece.is_face() && !divided.contains(&id);
    draft.at(corner).any(|(id, piece)| holds(id, piece))
}

/// The smaller surfaces of one with these corners: at every corner with the middles of its edges beside it. `moved`
/// tells where the corner is afterwards.
fn pieces(shape: &Shape, into: Division, moved: impl Fn(Point) -> Point) -> Vec<Shape> {
    let points = shape.points();
    let count = points.len();
    let middles: Vec<_> = (0..count).map(|at| middle(points[at], points[(at + 1) % count])).collect();
    let centre = Vector::mean(points.iter().copied()).unwrap_or_default();
    let corner = |at: usize| (moved(points[at]), middles[at], middles[(at + count - 1) % count]);
    let at_corners = (0..count).map(corner).filter_map(|(tip, next, last)| match into {
        Division::Quads => Shape::new(ShapeKind::Quad, shape.colour, &[tip, next, centre, last]),
        Division::Triangles => Shape::new(ShapeKind::Triangle, shape.colour, &[tip, next, last]),
    });
    let inner = Shape::new(ShapeKind::Triangle, shape.colour, &middles).filter(|_| into == Division::Triangles);
    at_corners.chain(inner).collect()
}

fn middle(a: Point, b: Point) -> Point {
    a.toward(b, Decimal::new(5, 1))
}

/// Where the method of Catmull and Clark moves a point: to the mean of the middles of its edges.
fn by_quads(point: Point, beside: &[Point]) -> Point {
    let middle = Vector::mean(beside.iter().copied()).unwrap_or(point);
    point.toward(middle, Decimal::new(5, 1))
}

/// Where the method of Loop moves a point.
fn by_triangles(point: Point, beside: &[Point]) -> Point {
    let turn = std::f64::consts::TAU / (beside.len() + 1) as f64;
    let stay = 3.0 / 8.0 + (3.0 / 8.0 + turn.cos() / 4.0).powi(2);
    let middle = Vector::mean(beside.iter().copied()).unwrap_or(point);
    middle.toward(point, Decimal::from_f64(stay))
}

impl Operation for Subdivide {
    const ID: &'static str = "subdivide";
    const TITLE: &'static str = "Subdivide";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &["Catmull-Clark", "Loop"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let mut faces = draft.selected_faces()?;
        let is_conditional = |piece: &Piece| piece.is_own() && piece.shape.kind() == ShapeKind::Conditional;
        let conditional: Vec<_> = draft.pieces().filter(|(_, piece)| is_conditional(piece)).map(|(id, _)| id).collect();
        conditional.iter().for_each(|id| draft.remove(*id));
        if self.into == Division::Triangles {
            let split = |id| match draft.get(id).and_then(|piece| split_quad(&piece.shape)) {
                Some(halves) => draft.swap(id, halves),
                None => vec![id],
            };
            faces = faces.into_iter().flat_map(split).collect();
        }
        let divided: HashSet<_> = faces.iter().copied().collect();
        let old: Vec<_> = faces.iter().filter_map(|id| draft.get(*id)).collect();
        let corners = draft.sorted(old.iter().flat_map(|piece| piece.corners().iter().copied()));
        let edges: BTreeSet<_> = old.iter().flat_map(|piece| piece.edges()).map(|[a, b]| pair(a, b)).collect();
        let is_border = |edge: &[Corner; 2]| draft.faces_between(*edge).iter().any(|id| !divided.contains(id));
        let halved = |[a, b]: [Corner; 2]| middle(draft.point(a), draft.point(b));
        let border: HashSet<_> =
            edges.iter().filter(|edge| is_border(edge)).map(|edge| VertexKey::new(halved(*edge))).collect();
        let mut moved = HashMap::new();
        if self.into == Division::Quads {
            for corner in corners.into_iter().filter(|corner| !stays(&draft, *corner, &divided)) {
                let point = draft.point(corner);
                moved.insert(VertexKey::new(point), by_quads(point, &beside(&draft, corner)));
            }
        }
        for [a, b] in edges {
            let (from, to) = (draft.point(a), draft.point(b));
            let half = middle(from, to);
            for line in draft.lines_between([a, b], ShapeKind::Line) {
                let ends = [from, to].into_iter().filter(|end| {
                    let ends = [*end, half].map(|point| draft.corner(point));
                    !matches!(ends, [Some(a), Some(b)] if !draft.lines_between([a, b], ShapeKind::Line).is_empty())
                });
                let halves: Vec<_> =
                    ends.filter_map(|end| Shape::new(ShapeKind::Line, Colour::EDGE, &[end, half])).collect();
                draft.swap(line, halves);
            }
        }
        let place = |point: Point| moved.get(&VertexKey::new(point)).copied().unwrap_or(point);
        let mut new = HashSet::new();
        for id in faces {
            let Some(piece) = draft.get(id) else { continue };
            let pieces = pieces(&piece.shape, self.into, place);
            new.extend(draft.swap(id, pieces));
        }
        let corners = |draft: &Draft| -> BTreeSet<_> {
            new.iter().filter_map(|id| draft.get(*id)).flat_map(|piece| piece.corners().to_vec()).collect()
        };
        draft.round_corners(corners(&draft), PLACES);
        if self.into == Division::Triangles {
            let stays = |corner| border.contains(&VertexKey::new(draft.point(corner))) || stays(&draft, corner, &new);
            let smoothed = |corner| (corner, by_triangles(draft.point(corner), &beside(&draft, corner)));
            let moves = corners(&draft).into_iter().filter(|corner| !stays(*corner)).map(smoothed).collect();
            draft.move_corners(&moves);
            draft.round_corners(corners(&draft), PLACES);
        }
        let mut counts = vec![Count::new(new.len(), "surface", "surfaces")];
        if !conditional.is_empty() {
            counts.push(Count::new(conditional.len(), "conditional line removed", "conditional lines removed"));
        }
        Ok(Output { edit: draft.finish(), select: Select::Added, counts, ..Output::default() })
    }
}
