//! Where lines and surfaces meet. The limits are those of the original program: existing parts were made with them.

use decimal::Decimal;

use crate::{Scalar, Vector};

/// How far outside of a triangle, as a part of its sides, or beyond the end of a line something may be and still meet.
const SLACK: f64 = 1e-5;

/// Surfaces that are this close to each other touch.
const TOUCHING: f64 = 3e-6;

/// Coordinates are often rounded to three places, so corners that are this close to each other are one corner.
const ONE_CORNER: f64 = 1e-3;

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
    let [u, v, distance] = meet(from, direction, corners)?;
    let is_over = u >= -SLACK && v >= -SLACK && u + v <= 1.0 + SLACK;
    (is_over && front(corners).dot(direction).abs() >= SLACK).then_some(distance)
}

/// Whether a line between two points goes through a triangle. It may also touch it.
pub fn pierces([from, to]: [Vector; 2], corners: [Vector; 3]) -> bool {
    let way = to - from;
    let reach = -SLACK..=way.length() + SLACK;
    way.unit().and_then(|way| distance_along(from, way, corners)).is_some_and(|distance| reach.contains(&distance))
}

/// The point where a line between two points goes through a triangle.
pub fn piercing(ends: [Vector<Decimal>; 2], corners: [Vector<Decimal>; 3]) -> Option<Vector<Decimal>> {
    if pierces(ends.map(Vector::real), corners.map(Vector::real)) { on_plane(ends, corners) } else { None }
}

/// The point where a line through two points goes through the plane of a triangle.
fn on_plane([from, to]: [Vector<Decimal>; 2], corners: [Vector<Decimal>; 3]) -> Option<Vector<Decimal>> {
    let [.., part] = meet(from, to - from, corners)?;
    Some(from.toward(to, part))
}

/// The point where two lines between points cross or touch. If they pass each other closely, it is on the second one.
pub fn crossing(line: [Vector<Decimal>; 2], other: [Vector<Decimal>; 2]) -> Option<Vector<Decimal>> {
    let [seen, across] = [line, other].map(|ends| ends.map(Vector::real));
    if pierces(across, upright(seen, across)) { on_plane(other, upright(line, other)) } else { None }
}

/// The triangle that stands upright on a line, seen from another one that may cross it.
fn upright<S: Scalar>([from, to]: [Vector<S>; 2], [start, end]: [Vector<S>; 2]) -> [Vector<S>; 3] {
    let up = (to - from).cross(end - start);
    [from - up, to, from + up]
}

/// The direction of the front of a triangle, as long as twice its area.
pub fn front<S: Scalar>([a, b, c]: [Vector<S>; 3]) -> Vector<S> {
    (b - a).cross(c - a)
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

/// Whether two surfaces have more in common than a corner of both: one goes through the other, lies on it or touches it
/// with a side. Two surfaces with the same corners in the same order lie on each other completely and are not found.
pub fn meets(surface: &[Vector], other: &[Vector]) -> bool {
    let is_corner = |point: Vector, corners: &[Vector]| corners.iter().any(|at| (*at - point).length() < ONE_CORNER);
    let enters = |surface: &[Vector], other: &[Vector]| {
        let mut pairs = triangles(surface).flat_map(|corners| sides(other).map(move |side| (corners, side)));
        pairs.any(|(corners, [from, to])| {
            let Some(front) = front(corners).unit() else { return false };
            let way = to - from;
            let is_on = |point: &Vector| distance_along(*point, front, corners).is_some_and(|far| far.abs() < TOUCHING);
            let is_beside = front.dot(way).abs() < SLACK * way.length();
            let through = meet(from, way, corners).filter(|[u, v, part]| {
                !is_beside && *u >= 0.0 && *v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(part)
            });
            let through = through.map(|[.., part]| from.toward(to, part));
            [from, to].into_iter().filter(is_on).chain(through).any(|point| !is_corner(point, &corners))
        })
    };
    let mut pairs = sides(surface).flat_map(|side| sides(other).map(move |line| (side, line)));
    enters(surface, other)
        || enters(other, surface)
        || pairs.any(|(side, line)| {
            let is_near = |[a, b]: &[Vector; 2]| (*a - *b).length() < TOUCHING;
            nearest(side, line).filter(is_near).is_some_and(|[a, b]| !is_corner(a, &side) || !is_corner(b, &line))
        })
}

/// The points of two lines that are closest to each other. Nothing if they run side by side.
fn nearest([from, to]: [Vector; 2], [start, end]: [Vector; 2]) -> Option<[Vector; 2]> {
    let (way, other, between) = (to - from, end - start, start - from);
    let across = way.cross(other);
    if across.length() < SLACK * way.length() * other.length() {
        return None;
    }
    let part = |line: Vector| Some(between.cross(line).dot(across).over(across.dot(across))?.clamp(0.0, 1.0));
    Some([from.toward(to, part(other)?), start.toward(end, part(way)?)])
}

/// How long the part of a line is that lies over a triangle, as seen from its front or back.
pub fn length_over([from, to]: [Vector; 2], corners: [Vector; 3]) -> f64 {
    let front = front(corners);
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for [a, b] in sides(&corners) {
        // Positive on the inner side of this side.
        let [first, last] = [from, to].map(|point| (b - a).cross(point - a).dot(front));
        let part = first / (first - last);
        if first < 0.0 {
            start = start.max(part);
        }
        if last < 0.0 {
            end = end.min(part);
        }
    }
    (end - start).max(0.0) * (to - from).length()
}
