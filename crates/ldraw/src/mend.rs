//! What is left of a shape whose points have met or have come onto one line.

use std::collections::BTreeSet;

use mesh::VertexKey;

use crate::{Point, STRAIGHT, Shape, ShapeKind};

/// The corners of a surface at which its outline goes straight on or straight back.
pub fn straight_corners(corners: &[Point]) -> impl Iterator<Item = usize> {
    let count = corners.len();
    (0..count).filter(move |at| {
        let [before, here, after] = [at + count - 1, *at, at + 1].map(|at| corners[at % count]);
        !STRAIGHT.contains(&(before - here).angle(after - here))
    })
}

impl Shape {
    /// What can stay of it. That is the shape itself, unless points have met or a surface has a corner that isn't one:
    /// then it is as many triangles as cover the same area, and nothing if there is no area or length left. A corner
    /// that `is_shared` with other surfaces stays one, so that no gap opens there.
    pub fn mended(self, is_shared: &dyn Fn(Point) -> bool) -> Vec<Self> {
        let mut seen = BTreeSet::new();
        let mut points = self.points().to_vec();
        points.retain(|point| seen.insert(VertexKey::new(*point)));
        let is_whole = points.len() == self.points().len();
        match (self.kind(), &points[..]) {
            (ShapeKind::Quad, [a, b, c]) => Self::triangle(self.colour, [*a, *b, *c]).mended(is_shared),
            _ if !is_whole => Vec::new(),
            (ShapeKind::Triangle, _) if straight_corners(&points).next().is_some() => Vec::new(),
            (ShapeKind::Quad, _) => match straight_corners(&points).next() {
                Some(corner) => {
                    let pieces = self.without_corner(corner, is_shared(points[corner]));
                    pieces.into_iter().flat_map(|piece| piece.mended(is_shared)).collect()
                }
                None => vec![self],
            },
            _ => vec![self],
        }
    }

    /// Whether all of it can stay, see [`Self::mended`].
    pub fn is_sound(&self) -> bool {
        matches!(&self.clone().mended(&|_| false)[..], [mended] if mended == self)
    }

    /// The triangles of a quad that goes straight on at a corner: one without it, or two that meet there if something
    /// else needs it.
    pub(crate) fn without_corner(&self, corner: usize, stays: bool) -> Vec<Self> {
        let Some([a, b, c, d]) = self.points().first_chunk().copied() else { return vec![self.clone()] };
        let mut around = [a, b, c, d];
        around.rotate_left(corner % 4);
        let [here, next, opposite, last] = around;
        let is_spike = (next - here).dot(last - here) > decimal::Decimal::ZERO;
        let triangle = |corners| Self::triangle(self.colour, corners);
        if stays && !is_spike {
            vec![triangle([here, next, opposite]), triangle([opposite, last, here])]
        } else {
            vec![triangle([next, opposite, last])]
        }
    }
}
