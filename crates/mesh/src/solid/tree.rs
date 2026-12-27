use std::collections::VecDeque;

use super::{Face, Plane};
use crate::Vector;

/// How much work is done for two bodies before giving up: a few seconds, and less memory than a browser has.
const MOST_WORK: u32 = 100_000_000;
/// The work of cutting a surface, which also takes memory, compared to that of finding out on which side it is.
const CUTTING: u32 = 100;

/// A side of a plane or of a surface.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Front,
    Back,
}

impl Side {
    pub(super) const BOTH: [Self; 2] = [Self::Front, Self::Back];

    fn other(self) -> Self {
        if self == Self::Front { Self::Back } else { Self::Front }
    }
}

/// Something for each side: front, back.
type Sides<S> = [S; 2];

/// Divides surfaces by planes.
pub(super) struct Knife {
    /// Points closer to a plane than this are on it.
    tolerance: f64,
    /// How much work it still does.
    left: u32,
}

impl Knife {
    pub(super) const fn new(tolerance: f64) -> Self {
        Self { tolerance, left: MOST_WORK }
    }

    /// The parts of a surface in front of a plane and behind it, without corners where there is none. A surface on the
    /// plane goes to the side `on`. Nothing if it was used too much.
    fn split(&mut self, corners: Vec<Vector>, plane: Plane, on: Option<Side>) -> Option<Sides<Vec<Vector>>> {
        let side = |corner: &Vector| {
            let height = plane.height(*corner);
            (height.abs() > self.tolerance).then_some(if height > 0.0 { Side::Front } else { Side::Back })
        };
        let own = corners.iter().find_map(side).or(on);
        let is_cut = corners.iter().filter_map(side).any(|other| Some(other) != own);
        let mut parts = [Vec::new(), Vec::new()];
        if !is_cut {
            self.left = self.left.checked_sub(1)?;
            if let Some(own) = own {
                parts[own as usize] = corners;
            }
            return Some(parts);
        }
        for (at, corner) in corners.iter().enumerate() {
            let next = &corners[(at + 1) % corners.len()];
            let (here, there) = (side(corner), side(next));
            for (part, beside) in parts.iter_mut().zip(Side::BOTH) {
                if here != Some(beside.other()) {
                    part.push(*corner);
                }
            }
            if here.is_some_and(|here| there == Some(here.other())) {
                // From the same end for both surfaces at an edge, so that they get exactly the same point.
                let (a, b) = if here == Some(Side::Front) { (*corner, *next) } else { (*next, *corner) };
                let (above, below) = (plane.height(a), plane.height(b));
                let point = a.toward(b, above / (above - below));
                parts.iter_mut().for_each(|part| part.push(point));
            }
        }
        self.left = self.left.checked_sub(CUTTING)?;
        Some(parts)
    }
}

/// A part of space, seen from a body.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Space {
    Inside,
    Outside,
    /// Partly inside, partly outside: the node with this number divides it.
    Divided(usize),
}

#[derive(Clone, Copy)]
struct Node {
    plane: Plane,
    sides: Sides<Space>,
}

/// Divides space by the planes of a body, over and over, until every part is inside or outside. Nothing if it is too
/// much work.
fn divided<T>(body: &[Face<T>], knife: &mut Knife) -> Option<Vec<Node>> {
    let mut nodes = Vec::new();
    let all: Vec<_> = body.iter().map(|face| (face.corners.clone(), face.plane)).collect();
    // What the nodes that come next divide, in their order.
    let mut waiting = VecDeque::from([all]);
    while let Some(faces) = waiting.pop_front() {
        let Some(&(_, plane)) = faces.first() else { break };
        let mut sides = [Vec::new(), Vec::new()];
        for (corners, own) in faces.into_iter().skip(1) {
            for (side, part) in sides.iter_mut().zip(knife.split(corners, plane, None)?) {
                if !part.is_empty() {
                    side.push((part, own));
                }
            }
        }
        let [front, back] = sides;
        let sides = [(front, Space::Outside), (back, Space::Inside)].map(|(faces, space)| {
            if faces.is_empty() {
                return space;
            }
            waiting.push_back(faces);
            Space::Divided(nodes.len() + waiting.len())
        });
        nodes.push(Node { plane, sides });
    }
    Some(nodes)
}

/// The parts of surfaces that are inside or outside of a body. What lies on the body counts as there if everything at
/// `sides` is. Nothing if it is too much work.
pub(super) fn part<T: Copy>(
    faces: &[Face<T>],
    region: Space,
    body: &[Face<T>],
    sides: &[Side],
    knife: &mut Knife,
) -> Option<Vec<Face<T>>> {
    let [least, most] = bounds(body.iter().flat_map(|face| &face.corners));
    let reach = knife.tolerance;
    // Everything out there is outside, even if the body is open.
    let is_beyond = |face: &Face<T>| {
        let [low, high] = bounds(&face.corners);
        (0..3).any(|axis| low[axis] > most[axis] + reach || high[axis] < least[axis] - reach)
    };
    let nodes = if faces.iter().all(is_beyond) { Vec::new() } else { divided(body, knife)? };
    let mut found = Vec::new();
    for face in faces {
        let everything = if is_beyond(face) { Space::Outside } else { Space::Divided(0) };
        let mut pieces = vec![face.corners.clone()];
        let mut is_whole = true;
        for side in sides {
            let mut waiting: Vec<_> = pieces.drain(..).map(|piece| (piece, everything)).collect();
            while let Some((piece, space)) = waiting.pop() {
                if let Space::Divided(node) = space {
                    let Node { plane, sides } = nodes[node];
                    let is_along = face.plane.normal.dot(plane.normal) > 0.0;
                    let on = if is_along { *side } else { side.other() };
                    let parts = knife.split(piece, plane, Some(on))?.into_iter().zip(sides);
                    waiting.extend(parts.filter(|(part, _)| !part.is_empty()));
                } else if space == region {
                    pieces.push(piece);
                } else {
                    is_whole = false;
                }
            }
        }
        if is_whole {
            found.push(face.clone());
        } else {
            found.extend(pieces.into_iter().map(|corners| Face { corners, ..*face }));
        }
    }
    Some(found)
}

fn bounds<'a>(points: impl IntoIterator<Item = &'a Vector>) -> Sides<Vector> {
    let none = [Vector([f64::INFINITY; 3]), Vector([f64::NEG_INFINITY; 3])];
    points.into_iter().fold(none, |[low, high], point| [low.zip(*point, f64::min), high.zip(*point, f64::max)])
}
