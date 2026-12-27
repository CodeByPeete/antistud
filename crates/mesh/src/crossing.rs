//! Where lines and surfaces meet. The limits are those of the original program: existing parts were made with them.

use decimal::Decimal;

use crate::{Scalar, Vector};

/// How far outside of a triangle, as a part of its sides, or beyond the end of a line something may be and still meet.
const SLACK: f64 = 1e-5;

/// The middle of this triangle is not on any line a person would draw through it, so what is found there counts for all
/// of it.
const INSIDE: [f64; 3] = [0.432, 0.256, 0.312];

/// Where a line meets the plane of a triangle: how far on the way to the second and to the third corner, and how many
/// lengths of the direction away from its start. Nothing if they run side by side.
fn meet<S: Scalar>(from: Vector<S>, direction: Vector<S>, [a, b, c]: [Vector<S>; 3]) -> Option<[S; 3]> {
    let (first, second, start) = (b - a, c - a, from - a);
    let across = direction.cross(second);
    let turned = start.cross(first);
    let size = first.dot(across);
    Some([start.dot(across).over(size)?, direction.dot(turned).over(size)?, second.dot(turned).over(size)?])
}

/// How far from a point, in a direction of length 1, a straight line goes through a triangle; negative on the other side.
pub fn distance_along(from: Vector, direction: Vector, corners: [Vector; 3]) -> Option<f64> {
    let [a, b, c] = corners;
    if (b - a).dot(direction.cross(c - a)).abs() < SLACK {
        return None;
    }
    let [u, v, distance] = meet(from, direction, corners)?;
    (u >= -SLACK && v >= -SLACK && u + v <= 1.0 + SLACK).then_some(distance)
}

/// Whether a line between two points goes through a triangle. It may also touch it.
pub fn pierces([from, to]: [Vector; 2], corners: [Vector; 3]) -> bool {
    let way = to - from;
    let reach = -SLACK..=way.length() + SLACK;
    way.unit().and_then(|way| distance_along(from, way, corners)).is_some_and(|distance| reach.contains(&distance))
}

/// The point where a line between two points goes through a triangle.
pub fn piercing(ends: [Vector<Decimal>; 2], corners: [Vector<Decimal>; 3]) -> Option<Vector<Decimal>> {
    if !pierces(ends.map(Vector::real), corners.map(Vector::real)) {
        return None;
    }
    let [from, to] = ends;
    let [.., part] = meet(from, to - from, corners)?;
    Some(from.toward(to, part))
}

/// The triangle that stands upright on a line, seen from another one that may cross it.
fn upright<S: Scalar>([from, to]: [Vector<S>; 2], [start, end]: [Vector<S>; 2]) -> [Vector<S>; 3] {
    let up = (to - from).cross(end - start);
    [from - up, to, from + up]
}

/// Whether two lines between points cross. They may also touch.
pub fn crosses(line: [Vector; 2], other: [Vector; 2]) -> bool {
    pierces(other, upright(line, other))
}

/// The point where two lines cross. If they pass each other closely, it is on the second one.
pub fn crossing(line: [Vector<Decimal>; 2], other: [Vector<Decimal>; 2]) -> Option<Vector<Decimal>> {
    piercing(other, upright(line, other))
}

/// The triangles a surface with three or four corners consists of.
pub fn triangles<T: Copy>(corners: &[T]) -> impl Iterator<Item = [T; 3]> {
    let halves = [[0, 1, 2], [2, 3, 0]];
    let count = corners.len().saturating_sub(2).min(2);
    halves.into_iter().take(count).map(|half| half.map(|at| corners[at]))
}

/// The lines around a surface.
pub fn sides<T: Copy>(corners: &[T]) -> impl Iterator<Item = [T; 2]> {
    (0..corners.len()).map(|at| [corners[at], corners[(at + 1) % corners.len()]])
}

/// All points where a side of one surface goes through the other one.
pub fn meeting_points(surface: &[Vector<Decimal>], other: &[Vector<Decimal>]) -> Vec<Vector<Decimal>> {
    let through = |surface: &[_], other: &[_]| -> Vec<_> {
        let pairs = triangles(surface).flat_map(|corners| sides(other).map(move |side| (side, corners)));
        pairs.filter_map(|(side, corners)| piercing(side, corners)).collect()
    };
    let mut points = through(surface, other);
    points.extend(through(other, surface));
    points
}

/// A point inside a triangle.
pub fn inner_point([a, b, c]: [Vector; 3]) -> Vector {
    a * INSIDE[0] + b * INSIDE[1] + c * INSIDE[2]
}

/// How long the part of a line is that lies over a triangle, as seen from its front or back.
pub fn length_over([from, to]: [Vector; 2], corners: [Vector; 3]) -> f64 {
    let [a, b, c] = corners;
    let front = (b - a).cross(c - a);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for [a, b] in sides(&corners) {
        // Positive on the inner side of this side.
        let [first, last] = [from, to].map(|point| (b - a).cross(point - a).dot(front));
        match (first >= 0.0, last >= 0.0) {
            (true, true) => {}
            (false, false) => return 0.0,
            (false, true) => start = start.max(first / (first - last)),
            (true, false) => end = end.min(first / (first - last)),
        }
    }
    (end - start).max(0.0) * (to - from).length()
}
