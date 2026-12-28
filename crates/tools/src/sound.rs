use std::collections::BTreeSet;

use decimal::{Decimal, Tidy};
use ldraw::{Point, Shape, ShapeKind};
use mesh::VertexKey;

/// A surface with a corner outside of these angles, in degrees, is only a line.
const CORNER: std::ops::RangeInclusive<f64> = 0.025..=179.9;

/// The shape as it may stay in a part after its points were moved: a quad with two corners at the same place becomes a
/// triangle, and nothing is left of a shape that has become a point or a line.
pub(crate) fn sound(shape: Shape) -> Option<Shape> {
    let mut seen = BTreeSet::new();
    let mut points = shape.points().to_vec();
    points.retain(|point| seen.insert(VertexKey::new(*point)));
    match (shape.kind(), &points[..]) {
        (ShapeKind::Quad, [a, b, c]) => sound(Shape::triangle(shape.colour, [*a, *b, *c])),
        (kind, _) if points.len() < kind.count() => None,
        (ShapeKind::Triangle | ShapeKind::Quad, _) if is_line(&points) => None,
        _ => Some(shape),
    }
}

/// Whether two sides of a surface lie on one line.
pub(crate) fn is_line(corners: &[Point]) -> bool {
    corner_angles(corners).any(is_flat_corner)
}

/// Whether the two sides at a corner with this angle lie on one line.
pub(crate) fn is_flat_corner(angle: f64) -> bool {
    !CORNER.contains(&angle)
}

/// The angles at the corners of a surface.
pub(crate) fn corner_angles(corners: &[Point]) -> impl Iterator<Item = f64> + use<> {
    let count = corners.len();
    let angle = |at: usize| {
        let [before, here, after] = [at + count - 1, at, at + 1].map(|at| corners[at % count]);
        (before - here).angle(after - here)
    };
    // As in the original the last angle follows from the others, which matters for quads that are dented or bent.
    let known: Vec<f64> = (0..count - 1).map(angle).collect();
    let last = 180.0 * (count - 2) as f64 - known.iter().sum::<f64>();
    known.into_iter().chain([last])
}

/// A point without the traces of calculation in its coordinates.
pub(crate) fn tidied(point: Point) -> Point {
    point.map(|value| value.tidy(Tidy::Usual))
}

/// A coordinate with so many places, after its traces of calculation are removed.
pub(crate) fn rounded(value: Decimal, places: i32) -> Decimal {
    value.round_places(places).tidy(Tidy::Usual)
}

/// A point with so many places in every coordinate.
pub(crate) fn rounded_point(point: Point, places: i32) -> Point {
    point.map(|value| rounded(value, places))
}
