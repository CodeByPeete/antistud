use crate::{Scalar, Vector};

/// The point between two ends that is nearest to another one.
pub fn nearest_on_segment<S: Scalar>(to: Vector<S>, [a, b]: [Vector<S>; 2]) -> Vector<S> {
    let way = b - a;
    let part = way.dot(to - a).over(way.dot(way)).unwrap_or(S::ZERO);
    if part <= S::ZERO {
        a
    } else if part >= S::ONE {
        b
    } else {
        a.toward(b, part)
    }
}

/// The point of a triangle that is nearest to another one.
pub fn nearest_on_triangle<S: Scalar>(to: Vector<S>, [a, b, c]: [Vector<S>; 3]) -> Vector<S> {
    let normal = (b - a).cross(c - a);
    let sides = [[a, b], [b, c], [c, a]];
    let above = |[from, to_corner]: [Vector<S>; 2]| (to_corner - from).cross(to - from).dot(normal) >= S::ZERO;
    if sides.into_iter().all(above)
        && let Some(height) = (to - a).dot(normal).over(normal.dot(normal))
    {
        return to - normal * height;
    }
    let distance = |point: Vector<S>| (to - point).dot(to - point);
    let [first, others @ ..] = sides.map(|side| nearest_on_segment(to, side));
    others.into_iter().fold(first, |best, next| if distance(next) < distance(best) { next } else { best })
}
