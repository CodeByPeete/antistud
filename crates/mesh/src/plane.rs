//! Outlines in a plane.

use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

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
