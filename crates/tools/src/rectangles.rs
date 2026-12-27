use std::collections::BTreeSet;

use decimal::{Decimal, Tidy};
use ldraw::{Colour, Point, Reference, Shape, ShapeKind};
use mesh::{Matrix, Placement, Vector};

use crate::draft::{Draft, Extent, ShapeId};
use crate::settings::{Kind, Unit, settings};
use crate::sound::{corner_angles, is_flat_corner};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

/// Joined triangles and what became of them while showing the result.
const JOINED: Colour = Colour::Code(14);
const RECTANGLE: Colour = Colour::Code(1);

/// The largest angle between triangles that other tools join.
const FLAT: Decimal = Decimal::new(95, 2);

/// Which rect primitive has lines at these edges, and how often its corners go round until they fit. Bit 0 is the edge
/// from the first to the second corner.
const PRIMITIVES: [(&str, usize); 16] = [
    ("", 0),
    ("rect1", 3),
    ("rect1", 0),
    ("rect2a", 3),
    ("rect1", 1),
    ("rect2p", 0),
    ("rect2a", 0),
    ("rect3", 3),
    ("rect1", 2),
    ("rect2a", 2),
    ("rect2p", 1),
    ("rect3", 2),
    ("rect2a", 1),
    ("rect3", 1),
    ("rect3", 0),
    ("rect", 0),
];

settings! {
    /// Joins pairs of triangles to quads and turns rectangles with edge lines into rect primitives.
    pub struct JoinRectangles {
        /// Whether triangles are joined.
        triangles: bool = true, "Join triangles", Kind::Switch, "";
        /// How flat two triangles must meet.
        angle: Decimal = FLAT, "Flat up to",
            Kind::Number { least: Decimal::ZERO, most: Decimal::new(90, 0), unit: Unit::Angle },
            "Triangles that meet at a larger angle stay.", when "triangles" = ["true"];
        /// Whether rect primitives are made.
        rectangles: bool = false, "Make rect primitives", Kind::Switch,
            "Rectangles and parallelograms with edge lines become rect.dat and its variants.";
        /// Whether that includes surfaces that go on softly at an edge.
        beside_conditional: bool = false, "Also beside conditional lines", Kind::Switch, "",
            when "rectangles" = ["true"];
        /// Whether matrices may be sheared or have decimals.
        any_matrix: bool = false, "Also with uneven matrices", Kind::Switch,
            "Allows matrices that are sheared or turned and have decimals.", when "rectangles" = ["true"];
        /// Whether the result shows in colours.
        coloured: bool = false, "Show the result in colours", Kind::Switch,
            "New quads become yellow, new rect primitives blue.";
        /// Which surfaces count.
        scope: Extent = Extent::Part, "Work on", Extent::KIND, "";
    }
}

/// Which sides of a quad turn against its first corner. One or three do if it is dented, two if it is crossed.
pub(crate) fn turns(corners: [Point; 4]) -> [bool; 4] {
    let side = |at: usize| corners[(at + 1) % 4] - corners[at % 4];
    let normal = |at: usize| side(at).cross(side(at + 1));
    let first = normal(0);
    [0, 1, 2, 3].map(|at| first.dot(normal(at)).is_negative())
}

/// The angle between two planes, exact enough to tell that they are parallel.
fn fold(a: Point, b: Point) -> f64 {
    let angle = a.angle(b);
    // The original can't tell angles below this from zero.
    if angle < 1e-6 { 0.0 } else { angle }
}

fn normal(shape: &Shape) -> Point {
    let points = shape.points();
    (points[1] - points[0]).cross(points[2] - points[0])
}

/// Two triangles that can become a quad.
struct Pair {
    triangles: [ShapeId; 2],
    corners: [Point; 4],
    /// How much longer one diagonal is than the other. The most regular quad has 1.
    ratio: Decimal,
}

/// The quad that the triangles at an edge can become, if they are its only surfaces.
fn pair(draft: &Draft, edge: [usize; 2], angle: Decimal) -> Option<Pair> {
    let [one, other] = draft.faces_between(edge)[..] else { return None };
    let (a, b) = (draft.get(one)?, draft.get(other)?);
    if ![a, b].iter().all(|piece| piece.is_own() && piece.shape.kind() == ShapeKind::Triangle)
        || a.shape.colour != b.shape.colour
    {
        return None;
    }
    let first = (0..3).find(|at| !b.corners().contains(&a.corners()[*at]))?;
    let third = (0..3).find(|at| !a.corners().contains(&b.corners()[*at]))?;
    let bend = fold(normal(&a.shape), normal(&b.shape));
    let of_a = |step: usize| a.shape.points()[(first + step) % 3];
    let corners = [of_a(0), of_a(1), b.shape.points()[third], of_a(2)];
    let angle = angle.to_f64();
    let against = turns(corners).into_iter().filter(|is_against| *is_against).count();
    let [p, q, r, s] = corners;
    if bend.min(180.0 - bend) > angle
        || against % 2 == 1
        || fold((q - p).cross(r - q), (s - r).cross(p - s)) > angle
        || corner_angles(&corners).any(is_flat_corner)
    {
        return None;
    }
    let diagonal = |a: Point, b: Point| (a - b).dot(a - b) + Decimal::ONE;
    let (one_way, other_way) = (diagonal(p, r), diagonal(q, s));
    let ratio = one_way.max(other_way).checked_div(one_way.min(other_way))?;
    Some(Pair { triangles: [one, other], corners, ratio })
}

/// Joins a triangle with the neighbour that gives the most regular quad. Neighbours that were `chosen` go first. Tells
/// the new quad and how many conditional lines were between them.
fn join(
    draft: &mut Draft,
    triangle: ShapeId,
    angle: Decimal,
    chosen: &BTreeSet<ShapeId>,
    colour: Option<Colour>,
) -> Option<(ShapeId, usize)> {
    let [a, b, c] = *draft.get(triangle)?.corners() else { return None };
    let pairs = [[a, b], [a, c], [b, c]].into_iter().filter_map(|edge| pair(draft, edge, angle));
    let is_other = |pair: &Pair| !pair.triangles.iter().all(|id| chosen.contains(id));
    let best = pairs.min_by_key(|pair| (is_other(pair), pair.ratio))?;
    let [first, second] = best.triangles;
    let quad = Shape::quad(colour.unwrap_or(draft.get(first)?.shape.colour), best.corners);
    let quad = *draft.swap(second, [quad]).first()?;
    draft.remove(first);
    let [p, q, r, s] = *draft.get(quad)?.corners() else { return None };
    let across = [[p, r], [q, s]].map(|diagonal| draft.lines_between(diagonal, ShapeKind::Conditional)).concat();
    across.iter().for_each(|line| draft.remove(*line));
    Some((quad, across.len()))
}

/// Joins flat pairs of these triangles, or of one of them and a neighbour, to quads.
pub(crate) fn join_triangles(draft: &mut Draft, triangles: &[ShapeId]) {
    let chosen = triangles.iter().copied().collect();
    for triangle in triangles {
        join(draft, *triangle, FLAT, &chosen, None);
    }
}

impl JoinRectangles {
    /// The rect primitive that can stand for a quad and lines at its edges, with those lines.
    fn rectangle(&self, draft: &Draft, quad: ShapeId) -> Option<(Reference, Vec<ShapeId>)> {
        let piece = draft.get(quad)?;
        let (Ok(corners), true) = (<[Point; 4]>::try_from(piece.shape.points()), piece.is_own()) else { return None };
        let [a, b, c, d] = corners;
        if a + c != b + d {
            return None;
        }
        let edges: Vec<_> = piece.edges().collect();
        let has = |kind| edges.iter().map(move |edge| draft.lines_between(*edge, kind).first().copied());
        if !self.beside_conditional && has(ShapeKind::Conditional).flatten().next().is_some() {
            return None;
        }
        let lines: Vec<_> = has(ShapeKind::Line).collect();
        let flags = lines.iter().enumerate().map(|(at, line)| usize::from(line.is_some()) << at).sum::<usize>();
        let (name, first) = PRIMITIVES[flags];
        if name.is_empty() {
            return None;
        }
        let half = Decimal::new(5, 1);
        let [a, b, d] = [0, 1, 3].map(|step| corners[(first + step) % 4]);
        let (x, z) = (b - a, d - a);
        let matrix = with_thickness([x, z.cross(x), z].map(|axis| axis * half));
        if !self.any_matrix && !is_straight(&matrix) && has_decimals(&matrix) {
            return None;
        }
        let placement = Placement { matrix, offset: (corners[0] + corners[2]) * half };
        let colour = if self.coloured { RECTANGLE } else { piece.shape.colour };
        Some((Reference { colour, placement, name: format!("{name}.dat") }, lines.into_iter().flatten().collect()))
    }
}

/// The matrix with these columns. As the primitives are flat, the second one may be any that isn't in their plane; the
/// first axis for which that is so makes the shortest text.
fn with_thickness(columns: [Point; 3]) -> Matrix<Decimal> {
    let [x, y, z] = columns;
    if (y.length() - Decimal::ONE).abs() <= Decimal::new(1, 6) {
        return Matrix::from_columns(columns);
    }
    let along = |axis: usize| {
        let is_negative = y[axis].tidy(Tidy::Usual).is_negative();
        Matrix::from_columns([x, Vector::AXES[axis] * if is_negative { -Decimal::ONE } else { Decimal::ONE }, z])
    };
    let is_solid = |matrix: &Matrix<Decimal>| matrix.determinant().abs() >= Decimal::new(1, 6);
    [1, 0].map(along).into_iter().find(is_solid).unwrap_or_else(|| along(2))
}

/// Whether every row has only one value, each in another column.
fn is_straight(matrix: &Matrix<Decimal>) -> bool {
    let axes = matrix.0.map(|row| (0..3).find(|axis| (0..3).all(|other| other == *axis || row[other].is_zero())));
    axes.iter().all(Option::is_some) && axes[0] != axes[1] && axes[1] != axes[2] && axes[0] != axes[2]
}

fn has_decimals(matrix: &Matrix<Decimal>) -> bool {
    matrix.0.iter().flat_map(|row| row.0).any(|value| {
        let value = value.tidy(Tidy::Usual);
        value != value.round_places(0)
    })
}

impl Operation for JoinRectangles {
    const ID: &'static str = "join-rectangles";
    const TITLE: &'static str = "Join into rectangles";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &["Rectifier", "Merge triangles into quad"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let faces = self.scope.faces(&draft, input)?;
        let chosen = if self.scope == Extent::Selection { faces.iter().copied().collect() } else { BTreeSet::new() };
        let (mut quads, mut conditional, mut rectangles, mut edges) = (0, 0, 0, 0);
        for face in faces {
            let Some(piece) = draft.get(face) else { continue };
            let mut quad = face;
            if piece.shape.kind() == ShapeKind::Triangle {
                if !self.triangles {
                    continue;
                }
                let colour = self.coloured.then_some(JOINED);
                let Some((joined, between)) = join(&mut draft, face, self.angle, &chosen, colour) else { continue };
                quad = joined;
                quads += 1;
                conditional += between;
            }
            if let Some((reference, lines)) = self.rectangle(&draft, quad).filter(|_| self.rectangles) {
                rectangles += 1;
                edges += lines.len();
                draft.swap_for_text(quad, reference.to_string());
                lines.into_iter().for_each(|line| draft.remove(line));
            }
        }
        let counts = vec![
            Count::new(quads, "pair of triangles joined", "pairs of triangles joined"),
            Count::new(rectangles, "rect primitive", "rect primitives"),
            Count::new(conditional, "conditional line removed", "conditional lines removed"),
            Count::new(edges, "line removed", "lines removed"),
        ];
        Ok(Output { edit: draft.finish(input), select: Select::These(<_>::default()), counts, ..Output::default() })
    }
}
