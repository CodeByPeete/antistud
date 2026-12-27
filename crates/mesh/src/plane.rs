//! Outlines in a plane.

use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use crate::{Vector, nearest_on_segment};

/// A point in a plane.
pub type Flat = [f64; 2];

/// Divides the space that some closed outlines enclose into triangles that go counterclockwise and are as wide as
/// possible. Every side of an outline is a side of triangles too; where outlines cross, they get a corner. The triangles
/// fill everything between the outermost corners, also holes and dents: [`winding`] tells which of them are wanted.
pub fn divided<'a>(outlines: impl IntoIterator<Item = &'a [Flat]>) -> Vec<[Flat; 3]> {
    let mut plane = ConstrainedDelaunayTriangulation::<Point2<f64>>::new();
    for outline in outlines {
        // A point that isn't a number has no place, so it is left out.
        let corners = outline.iter().filter_map(|[x, y]| plane.insert(Point2::new(*x, *y)).ok());
        let corners: Vec<_> = corners.collect();
        for (at, from) in corners.iter().enumerate() {
            let to = corners[(at + 1) % corners.len()];
            if *from != to {
                plane.add_constraint_and_split(*from, to, |crossing| crossing);
            }
        }
    }
    plane.inner_faces().map(|face| face.positions().map(|corner| [corner.x, corner.y])).collect()
}

/// How often a closed outline goes counterclockwise around a point.
pub fn winding(outline: &[Flat], [x, y]: Flat) -> i32 {
    let next = outline.iter().cycle().skip(1);
    let turn = |([ax, ay], [bx, by]): (&Flat, &Flat)| {
        let side = (bx - ax) * (y - ay) - (x - ax) * (by - ay);
        match (*ay <= y, *by <= y) {
            (true, false) if side > 0.0 => 1,
            (false, true) if side < 0.0 => -1,
            _ => 0,
        }
    };
    outline.iter().zip(next).map(turn).sum()
}

/// The area inside of a closed outline, negative if it goes clockwise.
pub fn area(outline: &[Flat]) -> f64 {
    let next = outline.iter().cycle().skip(1);
    outline.iter().zip(next).map(|([ax, ay], [bx, by])| ax * by - bx * ay).sum::<f64>() / 2.0
}

/// The smallest and the largest coordinates of some points. Without points the smallest ones are the larger ones.
pub fn bounds<'a>(points: impl IntoIterator<Item = &'a Flat>) -> [Flat; 2] {
    points.into_iter().fold([[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]], |[least, most], point| {
        [[0, 1].map(|axis| least[axis].min(point[axis])), [0, 1].map(|axis| most[axis].max(point[axis]))]
    })
}

/// The two curves that a curve consists of if it is divided after a part of its way. Like all curves here it is given by
/// its start, its control points and its end.
fn halves(curve: &[Flat], at: f64) -> [Vec<Flat>; 2] {
    let (mut first, mut second) = (Vec::new(), Vec::new());
    let mut points = curve.to_vec();
    while let (Some(start), Some(end)) = (points.first(), points.last()) {
        first.push(*start);
        second.push(*end);
        let pairs = points.windows(2);
        points = pairs.map(|pair| [0, 1].map(|axis| pair[0][axis] + (pair[1][axis] - pair[0][axis]) * at)).collect();
    }
    second.reverse();
    [first, second]
}

/// Adds the ends of straight lines to `line` that replace a curve. The curve is halved until its control points are nearer
/// to them than `flatness`, but not more than 10 times, as Java's `FlatteningPathIterator` does.
pub fn straighten(curve: &[Flat], flatness: f64, line: &mut Vec<Flat>) {
    fn halve(curve: &[Flat], flatness: f64, halvings: u32, line: &mut Vec<Flat>) {
        let [start, controls @ .., end] = curve else { return line.extend(curve) };
        let is_near = |control: &Flat| {
            let [control, start, end] = [control, start, end].map(|[x, y]| Vector([*x, *y, 0.0]));
            (control - nearest_on_segment(control, [start, end])).length() < flatness
        };
        if halvings == 0 || controls.iter().all(is_near) {
            return line.push(*end);
        }
        for half in halves(curve, 0.5) {
            halve(&half, flatness, halvings - 1, line);
        }
    }
    halve(curve, flatness, 10, line);
}

/// Where a curve with up to two control points turns from up to down or back.
pub fn bends(curve: &[Flat]) -> impl Iterator<Item = Flat> {
    // How fast it goes up, as a sum of powers of the way along the curve.
    let (square, half, rest) = match curve.windows(2).map(|pair| pair[1][1] - pair[0][1]).collect::<Vec<_>>()[..] {
        [a, b] => (0.0, (b - a) / 2.0, a),
        [a, b, c] => (a - 2.0 * b + c, b - a, a),
        // Nothing else has bends.
        _ => (0.0, 0.0, 0.0),
    };
    let root = -(half + (half * half - square * rest).sqrt().copysign(half));
    let places = [root / square, rest / root].into_iter().filter(|at| (0.0..=1.0).contains(at));
    places.filter_map(|at| halves(curve, at)[1].first().copied())
}
