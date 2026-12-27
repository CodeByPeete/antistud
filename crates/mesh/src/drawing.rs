//! Areas in a flat drawing: only x and y count.

use decimal::Decimal;

use crate::crossing::sides;
use crate::{Scalar, Vector};

/// Points closer than this only differ by the limits of calculation.
const SAME: f64 = 1e-9;

/// The area two directions span; negative if the second one is clockwise from the first one.
fn cross<S: Scalar>(a: Vector<S>, b: Vector<S>) -> S {
    a[0] * b[1] - a[1] * b[0]
}

/// Twice the area of a triangle; negative if its corners go clockwise.
pub fn turn<S: Scalar>([a, b, c]: [Vector<S>; 3]) -> S {
    cross(b - a, c - a)
}

/// Whether a triangle has a point inside of it or on its sides.
fn holds<S: Scalar>(corners: [Vector<S>; 3], point: Vector<S>) -> bool {
    let turns = || sides(&corners).map(|[a, b]| turn([a, b, point]));
    turns().all(|turn| turn >= S::ZERO) || turns().all(|turn| turn <= S::ZERO)
}

/// The point where two lines cross or touch. If they lie on each other it is the last one of the second line.
fn meet([a, to]: [Vector<Decimal>; 2], [b, end]: [Vector<Decimal>; 2]) -> Option<Vector<Decimal>> {
    let (way, other, between) = (to - a, end - b, a - b);
    let [first, second] = [other, way].map(|line| cross(line, between));
    let part = if let Some(part) = second.checked_div(cross(way, other)) {
        let is_on = |part| (Decimal::ZERO..=Decimal::ONE).contains(&part);
        Some(part).filter(|part| is_on(*part) && first.checked_div(cross(way, other)).is_some_and(is_on))
    } else {
        let [from, to] = [a, to].map(|end| (end - b).dot(other).checked_div(other.dot(other)));
        let (least, most) = (from.min(to)?.max(Decimal::ZERO), from.max(to)?.min(Decimal::ONE));
        (first.is_zero() && second.is_zero() && least < most).then_some(most)
    };
    Some(b + other * part?)
}

/// The corners of the area that two triangles have in common, in their order around it. Fewer than three if they only
/// touch.
pub fn overlap(first: [Vector<Decimal>; 3], second: [Vector<Decimal>; 3]) -> Vec<Vector<Decimal>> {
    let crossings = sides(&second).flat_map(|side| sides(&first).filter_map(move |other| meet(side, other)));
    let of_second = second.into_iter().filter(|point| holds(first, *point));
    let of_first = first.into_iter().filter(|point| holds(second, *point));
    let mut corners: Vec<Vector<Decimal>> = Vec::new();
    for point in crossings.chain(of_second).chain(of_first) {
        if corners.iter().all(|corner| (*corner - point).real().length() >= SAME) {
            corners.push(point);
        }
    }
    let Some(start) = corners.first().copied() else { return corners };
    let middle = corners.iter().fold(Vector::ZERO, |sum, corner| sum + corner.real()) * (1.0 / corners.len() as f64);
    let angle = |corner: Vector<Decimal>| {
        let [x, y, _] = (corner.real() - middle).0;
        y.atan2(x)
    };
    let from_start = |corner: Vector<Decimal>| (angle(corner) - angle(start)).rem_euclid(std::f64::consts::TAU);
    corners.sort_by(|a, b| from_start(*a).total_cmp(&from_start(*b)));
    corners
}
