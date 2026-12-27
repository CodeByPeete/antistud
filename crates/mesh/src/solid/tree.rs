use super::{Face, Plane};
use crate::Vector;

/// Bodies that would be cut into more pieces than this aren't calculated.
const MOST_PIECES: usize = 1_000_000;

/// A part of space, seen from a body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    Inside,
    Outside,
}

/// Where to look when a surface lies exactly on one of the body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Beside {
    /// Right in front of the surface.
    Front,
    /// Right behind it.
    Back,
}

impl Beside {
    pub(super) const BOTH: [Self; 2] = [Self::Front, Self::Back];
}

const FRONT: usize = 0;
const BACK: usize = 1;

/// Divides space by the planes of a body, over and over, until every part is inside or outside.
pub(super) struct Tree {
    nodes: Vec<Node>,
    tolerance: f64,
    /// The lowest and the highest corner of the body.
    bounds: [Vector; 2],
}

struct Node {
    plane: Plane,
    /// What divides the space in front and behind. Without anything, the front is outside, the back inside.
    next: [Option<usize>; 2],
}

/// Where a surface is, seen from a plane.
enum Split {
    On,
    Beside(usize),
    Across([Vec<Vector>; 2]),
}

impl Tree {
    /// Nothing if it would get too large.
    pub(super) fn new<T>(faces: &[Face<T>], tolerance: f64) -> Option<Self> {
        let corners = faces.iter().flat_map(|face| &face.corners);
        let mut tree = Self { nodes: Vec::new(), tolerance, bounds: bounds(corners) };
        let mut pieces = faces.len();
        let all: Vec<_> = faces.iter().map(|face| (face.corners.clone(), face.plane)).collect();
        let mut waiting = vec![(all, None)];
        while let Some((faces, from)) = waiting.pop() {
            let mut faces = faces.into_iter();
            let Some((_, plane)) = faces.next() else { continue };
            let node = tree.nodes.len();
            if let Some((parent, side)) = from {
                let parent: &mut Node = &mut tree.nodes[parent];
                parent.next[side] = Some(node);
            }
            tree.nodes.push(Node { plane, next: [None; 2] });
            let mut sides = [Vec::new(), Vec::new()];
            for (corners, own) in faces {
                match split(&corners, plane, tolerance) {
                    Split::On => {}
                    Split::Beside(side) => sides[side].push((corners, own)),
                    Split::Across(parts) => {
                        pieces += 1;
                        sides.iter_mut().zip(parts).for_each(|(side, part)| side.push((part, own)));
                    }
                }
            }
            if pieces > MOST_PIECES {
                return None;
            }
            let [front, back] = sides;
            waiting.extend([(front, Some((node, FRONT))), (back, Some((node, BACK)))]);
        }
        Some(tree)
    }

    /// The parts of surfaces that are in a region. What lies on the body counts as in it if everything at `sides` is.
    /// Nothing if there would be too many.
    pub(super) fn part<T: Copy>(&self, faces: &[Face<T>], region: Region, sides: &[Beside]) -> Option<Vec<Face<T>>> {
        let mut found = Vec::new();
        for face in faces {
            if !self.may_touch(face) {
                if region == Region::Outside {
                    found.push(face.clone());
                }
                continue;
            }
            let mut pieces = vec![face.corners.clone()];
            let mut is_whole = true;
            for side in sides {
                let mut kept = Vec::new();
                for piece in pieces {
                    is_whole &= self.keep(piece, face.plane.normal, region, *side, &mut kept);
                }
                pieces = kept;
            }
            if is_whole {
                found.push(face.clone());
            } else {
                found.extend(pieces.into_iter().map(|corners| Face { corners, ..*face }));
            }
            if found.len() > MOST_PIECES {
                return None;
            }
        }
        Some(found)
    }

    /// Collects the pieces of a surface that are in a region and says whether that is all of it.
    fn keep(
        &self,
        corners: Vec<Vector>,
        normal: Vector,
        region: Region,
        beside: Beside,
        kept: &mut Vec<Vec<Vector>>,
    ) -> bool {
        let mut is_whole = true;
        let mut waiting = vec![(corners, if self.nodes.is_empty() { Err(Region::Outside) } else { Ok(0) })];
        while let Some((corners, at)) = waiting.pop() {
            let node = match at {
                Ok(node) => &self.nodes[node],
                Err(found) if found == region => {
                    kept.push(corners);
                    continue;
                }
                Err(_) => {
                    is_whole = false;
                    continue;
                }
            };
            let next =
                |side: usize| node.next[side].ok_or(if side == FRONT { Region::Outside } else { Region::Inside });
            match split(&corners, node.plane, self.tolerance) {
                Split::On => {
                    let is_front = (normal.dot(node.plane.normal) > 0.0) == (beside == Beside::Front);
                    waiting.push((corners, next(if is_front { FRONT } else { BACK })));
                }
                Split::Beside(side) => waiting.push((corners, next(side))),
                Split::Across([front, back]) => waiting.extend([(front, next(FRONT)), (back, next(BACK))]),
            }
        }
        is_whole
    }

    fn may_touch<T>(&self, face: &Face<T>) -> bool {
        let [low, high] = bounds(&face.corners);
        let [least, most] = self.bounds;
        (0..3).all(|axis| low[axis] <= most[axis] + self.tolerance && high[axis] >= least[axis] - self.tolerance)
    }
}

fn bounds<'a>(points: impl IntoIterator<Item = &'a Vector>) -> [Vector; 2] {
    let none = [Vector([f64::INFINITY; 3]), Vector([f64::NEG_INFINITY; 3])];
    points.into_iter().fold(none, |[low, high], point| [low.zip(*point, f64::min), high.zip(*point, f64::max)])
}

fn split(corners: &[Vector], plane: Plane, tolerance: f64) -> Split {
    let height = |corner: &Vector| {
        let height = plane.height(*corner);
        if height.abs() <= tolerance { 0.0 } else { height }
    };
    let is_in_front = corners.iter().any(|corner| height(corner) > 0.0);
    let is_behind = corners.iter().any(|corner| height(corner) < 0.0);
    match (is_in_front, is_behind) {
        (false, false) => return Split::On,
        (true, false) => return Split::Beside(FRONT),
        (false, true) => return Split::Beside(BACK),
        (true, true) => {}
    }
    let mut parts = [Vec::with_capacity(corners.len() + 1), Vec::with_capacity(corners.len() + 1)];
    for (at, corner) in corners.iter().enumerate() {
        let next = corners[(at + 1) % corners.len()];
        let (here, there) = (height(corner), height(&next));
        if here >= 0.0 {
            parts[FRONT].push(*corner);
        }
        if here <= 0.0 {
            parts[BACK].push(*corner);
        }
        if here * there < 0.0 {
            // From the same end for both surfaces at an edge, so that they get exactly the same point.
            let (a, b) = if here > 0.0 { (*corner, next) } else { (next, *corner) };
            let (above, below) = (plane.height(a), plane.height(b));
            let point = a.toward(b, above / (above - below));
            parts.iter_mut().for_each(|part| part.push(point));
        }
    }
    Split::Across(parts)
}
