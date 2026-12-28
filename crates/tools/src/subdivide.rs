use std::collections::{BTreeMap, BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::{Colour, Point, Shape, ShapeKind};
use mesh::{Vector, VertexKey};

use crate::draft::{Corner, Draft, Extent, Piece, ShapeId};
use crate::settings::{choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::triangles::split_quads;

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

/// Where the corners of surfaces go, by the points beside them. A corner of something else stays, or it would tear a gap.
fn moves(draft: &Draft, faces: &BTreeSet<ShapeId>, to: fn(Point, &[Point]) -> Point) -> BTreeMap<Corner, Point> {
    let holds = |(id, piece): (ShapeId, &Piece)| {
        piece.shape.kind() == ShapeKind::Line || piece.is_face() && !faces.contains(&id)
    };
    // The other ends of the edges at a corner, once for each surface.
    let beside = |corner: Corner| {
        let edges = draft.faces_at(corner).flat_map(|(_, face)| face.edges());
        let others = edges.filter(|edge| edge.contains(&corner)).map(|[a, b]| if a == corner { b } else { a });
        others.map(|other| draft.point(other)).collect::<Vec<_>>()
    };
    let free = corners(draft, faces).into_iter().filter(|corner| !draft.at(*corner).any(holds));
    free.map(|corner| (corner, to(draft.point(corner), &beside(corner)))).collect()
}

fn corners(draft: &Draft, faces: &BTreeSet<ShapeId>) -> BTreeSet<Corner> {
    faces.iter().filter_map(|id| draft.get(*id)).flat_map(|face| face.corners()).copied().collect()
}

/// The smaller surfaces of one: at every corner with the middles of its edges beside it. `tips` tells where its corners
/// are afterwards.
fn pieces(shape: &Shape, tips: &[Point], into: Division) -> Vec<Shape> {
    let points = shape.points();
    let count = points.len();
    let middles: Vec<_> = (0..count).map(|at| middle(points[at], points[(at + 1) % count])).collect();
    let centre = Vector::mean(points.iter().copied()).unwrap_or_default();
    let at_corner = |at: usize| (tips[at], middles[at], middles[(at + count - 1) % count]);
    let at_corners = (0..count).map(at_corner).filter_map(|(tip, next, last)| match into {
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
        let mut faces = Extent::Selection.faces(&draft)?;
        let conditional = Extent::Part.shapes(&draft, |piece| piece.shape.kind() == ShapeKind::Conditional);
        conditional.iter().for_each(|id| _ = draft.remove(*id));
        if self.into == Division::Triangles {
            faces = split_quads(&mut draft, faces);
            // A quad that counts as a line has no triangles, so it stays.
            faces.retain(|id| draft.get(*id).is_some_and(|face| face.shape.kind() == ShapeKind::Triangle));
        }
        let divided: BTreeSet<_> = faces.into_iter().collect();
        let moved = match self.into {
            Division::Quads => moves(&draft, &divided, by_quads),
            Division::Triangles => BTreeMap::new(),
        };
        // The middles of edges beside surfaces that aren't divided.
        let mut border = HashSet::new();
        let edges: BTreeSet<_> = divided.iter().filter_map(|id| draft.get(*id)).flat_map(Piece::edges).collect();
        for edge in edges {
            let [from, to] = edge.map(|corner| draft.point(corner));
            let half = middle(from, to);
            if draft.faces_between(edge).iter().any(|id| !divided.contains(id)) {
                border.insert(VertexKey::new(half));
            }
            for line in draft.lines_between(edge, ShapeKind::Line) {
                let is_there = |end: Corner| {
                    draft.corner(half).is_some_and(|half| !draft.lines_between([end, half], ShapeKind::Line).is_empty())
                };
                let ends = edge.into_iter().filter(|end| !is_there(*end)).map(|end| draft.point(end));
                let halves: Vec<_> = ends.map(|end| Shape::line(Colour::EDGE, [end, half])).collect();
                draft.swap(line, halves);
            }
        }
        let mut new = BTreeSet::new();
        for id in divided {
            let Some(face) = draft.get(id) else { continue };
            let tips = face.corners().iter().zip(face.shape.points());
            let tips: Vec<_> = tips.map(|(corner, point)| *moved.get(corner).unwrap_or(point)).collect();
            let smaller = pieces(&face.shape, &tips, self.into);
            new.extend(draft.swap(id, smaller));
        }
        if self.into == Division::Triangles {
            draft.round_corners(corners(&draft, &new), PLACES);
            let mut rounder = moves(&draft, &new, by_triangles);
            rounder.retain(|corner, _| !border.contains(&VertexKey::new(draft.point(*corner))));
            draft.move_corners(&rounder);
        }
        draft.round_corners(corners(&draft, &new), PLACES);
        let mut counts = vec![Count::new(new.len(), "surface", "surfaces")];
        if !conditional.is_empty() {
            counts.push(Count::new(conditional.len(), "conditional line removed", "conditional lines removed"));
        }
        Ok(Output { edit: draft.finish(), select: Select::Added, counts, ..Output::default() })
    }
}
