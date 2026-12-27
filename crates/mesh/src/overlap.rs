//! The common area of flat triangles.

use decimal::Decimal;

use crate::crossing::sides;

/// A point of a flat drawing.
pub type Flat = [Decimal; 2];

/// Points closer than this only differ by the limits of calculation.
const SAME: f64 = 1e-9;

fn minus(a: Flat, b: Flat) -> Flat {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: Flat, b: Flat) -> Decimal {
    a[0] * b[1] - a[1] * b[0]
}

/// Twice the area of a triangle; negative if its corners go the other way round.
pub fn turn([a, b, c]: [Flat; 3]) -> Decimal {
    cross(minus(b, a), minus(c, a))
}

/// Whether a triangle has a point inside of it or on its sides.
fn holds(corners: [Flat; 3], point: Flat) -> bool {
    let turns = [0, 1, 2].map(|at| turn([corners[at], corners[(at + 1) % 3], point]));
    turns.iter().all(|turn| *turn >= Decimal::ZERO) || turns.iter().all(|turn| *turn <= Decimal::ZERO)
}

/// Where two lines meet; two points if they lie on each other.
fn meet([p, to]: [Flat; 2], [q, end]: [Flat; 2]) -> Vec<Flat> {
    let (u, v, w) = (minus(to, p), minus(end, q), minus(p, q));
    let along = |part: Decimal| [q[0] + part * v[0], q[1] + part * v[1]];
    let range = Decimal::ZERO..=Decimal::ONE;
    match (cross(v, w).checked_div(cross(u, v)), cross(u, w).checked_div(cross(u, v))) {
        (Some(s), Some(t)) => (range.contains(&s) && range.contains(&t)).then(|| along(t)).into_iter().collect(),
        _ if !cross(u, w).is_zero() || !cross(v, w).is_zero() => vec![],
        _ => {
            let axis = usize::from(v[0].is_zero());
            let part = |point: Flat| (point[axis] - q[axis]).checked_div(v[axis]);
            let Some((a, b)) = part(p).zip(part(to)) else { return vec![] };
            let (first, last) = (a.min(b).max(Decimal::ZERO), a.max(b).min(Decimal::ONE));
            if first < last { vec![along(last), along(first)] } else { vec![] }
        }
    }
}

/// The corners of the area that two triangles have in common, in their order around it. Empty if they only touch.
pub fn overlap(first: [Flat; 3], second: [Flat; 3]) -> Vec<Flat> {
    let of_first: Vec<Flat> = first.into_iter().filter(|point| holds(second, *point)).collect();
    let of_second: Vec<Flat> = second.into_iter().filter(|point| holds(first, *point)).collect();
    if of_first.len() == 3 {
        return of_first;
    }
    if of_second.len() == 3 {
        return of_second;
    }
    let crossings = sides(&second).flat_map(|side| sides(&first).flat_map(move |other| meet(side, other)));
    let mut corners: Vec<(Flat, [f64; 2])> = Vec::new();
    for point in crossings.chain(of_second).chain(of_first) {
        let [x, y] = point.map(Decimal::to_f64);
        if !corners.iter().any(|(_, [a, b])| (x - a).hypot(y - b) < SAME) {
            corners.push((point, [x, y]));
        }
    }
    if corners.len() < 3 {
        return vec![];
    }
    let middle = [0, 1].map(|axis| corners.iter().map(|(_, at)| at[axis]).sum::<f64>() / corners.len() as f64);
    let angle = |at: [f64; 2]| (at[1] - middle[1]).atan2(at[0] - middle[0]);
    let start = angle(corners[0].1);
    corners.sort_by_cached_key(|(_, at)| ((angle(*at) - start).rem_euclid(std::f64::consts::TAU) * 1e12) as i64);
    corners.into_iter().map(|(point, _)| point).collect()
}
