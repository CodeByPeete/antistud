use std::collections::{BTreeMap, BTreeSet, HashMap};

use ldraw::{Placed, Point};
use mesh::{Vector, VertexKey};

/// How much the surface bulges at the corners of each shape, in their order: 0 if all neighbours of a corner lie
/// behind it, a quarter where it is flat, 1 if they lie before it. It is 0 where surfaces don't close around a point.
pub fn bulges(shapes: &[Placed]) -> Vec<[f32; 4]> {
    let mut around: HashMap<VertexKey, Vec<usize>> = HashMap::new();
    let corners: Vec<Vec<(VertexKey, Point)>> = shapes
        .iter()
        .map(|placed| {
            let points = if placed.shape.kind().is_face() { placed.shape.points() } else { &[] };
            points.iter().map(|point| (VertexKey::new(*point), *point)).collect()
        })
        .collect();
    for (at, corners) in corners.iter().enumerate() {
        corners.iter().for_each(|(key, _)| around.entry(*key).or_default().push(at));
    }
    let value = |key: VertexKey, point: Point, faces: &[usize]| {
        let (mut once, mut twice, mut normal) = (BTreeSet::new(), BTreeMap::new(), Vector::ZERO);
        for face in faces {
            for (key, point) in &corners[*face] {
                if !once.insert(*key) {
                    twice.insert(*key, *point);
                }
            }
            normal = normal + facing(&shapes[*face]);
        }
        twice.remove(&key);
        if twice.len() != faces.len() {
            return 0.0;
        }
        let normal = normal.unit().unwrap_or(Vector::AXES[2]);
        let rises = twice.values().filter_map(|other| Some((*other - point).real().unit()?.dot(normal)));
        ((rises.sum::<f64>() / twice.len() as f64 + 1.0) / 2.0).powi(2) as f32
    };
    let points = corners.iter().flatten().copied().collect::<BTreeMap<_, _>>();
    let values: HashMap<_, _> =
        points.into_iter().map(|(key, point)| (key, value(key, point, &around[&key]))).collect();
    let of = |corners: &Vec<(VertexKey, Point)>| {
        // A triangle has its last corner twice.
        [0, 1, 2, 3].map(|at| corners.get(at).or(corners.last()).map_or(0.0, |(key, _)| values[key]))
    };
    corners.iter().map(of).collect()
}

/// The direction to the front of a surface, with length 1.
fn facing(placed: &Placed) -> Vector {
    let points: Vec<Vector> = placed.shape.points().iter().map(|point| point.real()).collect();
    let normal = (points[1] - points[0]).cross(points[2] - points[0]);
    let normal = if placed.clockwise == Some(true) { -normal } else { normal };
    normal.unit().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use ldraw::{Document, Library, flatten};

    use super::*;

    /// proves: RND-010
    #[test]
    fn corners_are_told_by_how_far_their_neighbours_lie_behind_them() {
        // `VM25Smooth.calculateConvexity` of the original: ((mean of the rises + 1) / 2)², seen along the normal.
        let around = |height: i32| {
            let foot = [[1, 0], [0, 1], [-1, 0], [0, -1]];
            let side = |at: usize| {
                let ([a, b], [c, d]) = (foot[at], foot[(at + 1) % 4]);
                format!("3 16 0 0 0 {a} {b} {height} {c} {d} {height}")
            };
            let text = (0..4).map(side).collect::<Vec<_>>().join("\n");
            bulges(&flatten(&Document::parse(&text), None, &Library::default()).shapes)
        };
        let rise = std::f32::consts::FRAC_1_SQRT_2;
        for (height, expected) in [(0, 0.25), (1, ((rise + 1.0) / 2.0).powi(2)), (-1, ((1.0 - rise) / 2.0).powi(2))] {
            for corners in around(height) {
                assert!((corners[0] - expected).abs() < 1e-6, "{corners:?} instead of {expected}");
                assert_eq!(corners[1..], [0.0; 3], "the border is open");
            }
        }
    }
}
