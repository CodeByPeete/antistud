use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::Solid;
use crate::Vector;

impl<T: Copy> Solid<T> {
    /// A box around the origin that reaches this far along each axis.
    pub fn cuboid(reach: Vector, mark: T) -> Self {
        /// Corners by number: 1 stands for the far end along x, 2 along y, 4 along z.
        const FACES: [[u8; 4]; 6] =
            [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
        let corner = |number: u8| {
            let end = |axis: usize| if number & (1 << axis) == 0 { -reach[axis] } else { reach[axis] };
            Vector([0, 1, 2].map(end))
        };
        Self::new(FACES.map(|face| (face.map(corner).to_vec(), mark)))
    }

    /// A round body around the y axis, from the origin up to a height, with these radii at its two ends.
    pub fn cone(segments: usize, [low, high]: [f64; 2], height: f64, mark: T) -> Self {
        let ring = |radius: f64, y: f64| {
            let point = move |at: usize| {
                let (sin, cos) = (TAU * at as f64 / segments as f64).sin_cos();
                Vector([-radius * sin, y, radius * cos])
            };
            (0..segments).map(point).collect::<Vec<_>>()
        };
        let (bottom, mut top) = (ring(low, 0.0), ring(high, height));
        let side = |at: usize| {
            let next = (at + 1) % segments;
            if low == 0.0 {
                vec![Vector::ZERO, top[at], top[next]]
            } else {
                vec![bottom[next], bottom[at], top[at], top[next]]
            }
        };
        let mut faces: Vec<_> = (0..segments).map(side).collect();
        top.reverse();
        faces.extend([bottom, top]);
        Self::new(faces.into_iter().map(|corners| (corners, mark)))
    }

    /// A ball around the origin made of rings around the y axis, half as many as each has segments.
    pub fn ringed_ball(segments: usize, radius: f64, mark: T) -> Self {
        let rings = segments / 2;
        let point = |segment: usize, ring: usize| {
            let (sin, cos) = (TAU * (segment % segments) as f64 / segments as f64).sin_cos();
            let (width, height) = (PI * ring as f64 / rings as f64).sin_cos();
            Vector([cos * width, height, sin * width]) * radius
        };
        let face = |segment: usize, ring: usize| {
            let mut corners = vec![point(segment, ring)];
            if ring > 0 {
                corners.push(point(segment + 1, ring));
            }
            if ring + 1 < rings {
                corners.push(point(segment + 1, ring + 1));
            }
            corners.push(point(segment, ring + 1));
            (corners, mark)
        };
        Self::new(
            (0..segments).flat_map(|segment| (0..rings).map(move |ring| (segment, ring))).map(|(a, b)| face(a, b)),
        )
    }

    /// A ball around the origin made of eight curved triangles, like the official 1-8sphe. A full circle has this many
    /// segments, rounded down to a multiple of four.
    pub fn ball(segments: usize, radius: f64, mark: T) -> Self {
        let count = segments / 4;
        // Points on the edges of a flat triangle between the axes that lie below those of the arc.
        let shares = |at: usize| {
            let (sin, cos) = (FRAC_PI_2 * at as f64 / count as f64).sin_cos();
            [cos / (sin + cos), sin / (sin + cos)]
        };
        let along_y = |at| Vector::new(shares(at)[0], 0.0, shares(at)[1]);
        let along_z = |at| Vector::new(shares(at)[1], shares(at)[0], 0.0);
        let along_x = |at| Vector::new(0.0, shares(at)[1], shares(at)[0]);
        let point = |[i, j]: [usize; 2]| {
            let flat = if i + j == count {
                along_x(j)
            } else if i == 0 {
                along_z(count - j)
            } else if j == 0 {
                along_y(i)
            } else {
                let around = [along_y(i), along_x(count - i), along_z(count - j), along_x(j), along_y(i + j)];
                around.into_iter().fold(along_z(count - i - j) - Vector([1.0; 3]), |sum, point| sum + point)
            };
            flat.unit().map(|point| point * radius)
        };
        let rows = (0..count).flat_map(|j| (0..count - j).map(move |i| [i, j]));
        let eighth = rows.flat_map(|[i, j]| {
            let upper = (i + j + 1 < count).then_some([[i, j + 1], [i + 1, j + 1], [i + 1, j]]);
            [Some([[i, j], [i, j + 1], [i + 1, j]]), upper].into_iter().flatten()
        });
        let eighth: Vec<Vec<Vector>> = eighth.filter_map(|corners| corners.into_iter().map(point).collect()).collect();
        Self::new((0..8_u8).flat_map(|mirrored| {
            let signs = Vector([1, 2, 4].map(|axis| if mirrored & axis == 0 { 1.0 } else { -1.0 }));
            let mirror = move |corner: &Vector| corner.zip(signs, |value, sign| value * sign);
            eighth.iter().map(move |corners| {
                let mut corners: Vec<_> = corners.iter().map(mirror).collect();
                if mirrored.count_ones() % 2 == 1 {
                    corners.reverse();
                }
                (corners, mark)
            })
        }))
    }
}
