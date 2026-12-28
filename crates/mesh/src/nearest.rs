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
    let normal = Vector::normal([a, b, c]);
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

/// How many times its direction a ray has to go from a point to a triangle, if it meets it. Its sides count.
pub fn ray_on_triangle<S: Scalar>(from: Vector<S>, way: Vector<S>, [a, b, c]: [Vector<S>; 3]) -> Option<S> {
    let (side, other, start) = (b - a, c - a, from - a);
    let (across, along) = (way.cross(other), start.cross(side));
    let share = side.dot(across);
    let of = |part: S| part.over(share).filter(|part| *part >= S::ZERO);
    let (u, v) = (of(start.dot(across))?, of(way.dot(along))?);
    of(other.dot(along)).filter(|_| u + v <= S::ONE)
}
