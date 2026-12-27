use std::collections::{HashSet, VecDeque};

use super::{Solid, Triangle};
use crate::{Vector, cells::Cells};

/// Neighbouring surfaces are flat together if the cosine between their fronts is at least this.
const FLAT: f64 = 1.0 - 1e-7;
/// Triangles lower than this part of their longest side are none.
const THINNEST: f64 = 1e-9;
/// Smaller differences come from the calculation itself.
const SMALLEST: f64 = 1e-6;
/// Gaps are no longer closed if there are more triangles than this.
const MOST_TRIANGLES: usize = 1_000_000;

/// Describes the same body with fewer triangles: every corner goes that isn't needed for its shape and its marks.
#[derive(Clone, Copy, Debug)]
pub struct Reduction {
    /// Corners that are at most this far apart along each axis become one.
    pub join: f64,
    /// A corner this close to the edge of another surface becomes a corner of that one too, which closes the gap.
    pub gap: f64,
    /// Two edges in a row become one if the cosine between their directions is more than this.
    pub straightness: f64,
}

impl Reduction {
    /// The triangles of the body. The same body always gives the same ones.
    pub fn triangles<T: Copy + PartialEq>(&self, solid: &Solid<T>) -> Vec<(Triangle, T)> {
        let mut net = Net::new(solid, self.join.max(SMALLEST));
        net.close_gaps(self.gap);
        net.simplify(self);
        let parts = net.parts.iter().enumerate().filter(|(at, part)| net.around[part.corners[0]].contains(at));
        parts.map(|(_, part)| (part.corners.map(|corner| net.points[corner]), part.mark)).collect()
    }
}

struct Part<T> {
    corners: [usize; 3],
    /// That of the surface it comes from.
    normal: Vector,
    mark: T,
}

impl<T> Part<T> {
    /// The side that a corner isn't on.
    fn opposite(&self, corner: usize) -> [usize; 2] {
        let [a, b, c] = self.corners;
        if a == corner {
            [b, c]
        } else if b == corner {
            [c, a]
        } else {
            [a, b]
        }
    }
}

impl<T: PartialEq> Part<T> {
    /// Whether the border between both isn't seen.
    fn is_flat_with(&self, other: &Self) -> bool {
        self.mark == other.mark && self.normal.dot(other.normal) >= FLAT
    }
}

fn sides([a, b, c]: [usize; 3]) -> [[usize; 2]; 3] {
    [[a, b], [b, c], [c, a]]
}

/// Triangles that know their neighbours.
struct Net<T> {
    points: Vec<Vector>,
    parts: Vec<Part<T>>,
    /// The triangles at each point. Those that are nowhere are gone.
    around: Vec<Vec<usize>>,
}

impl<T: Copy + PartialEq> Net<T> {
    /// Corners that are this close along each axis become the same point.
    fn new(solid: &Solid<T>, distance: f64) -> Self {
        let mut points: Vec<Vector> = Vec::new();
        let mut cells = Cells::new(distance);
        let mut number = |corner: Vector| {
            let is_same = |at: &usize| (points[*at] - corner).0.iter().all(|value| value.abs() <= distance);
            let known = cells.near(corner).find(is_same);
            known.unwrap_or_else(|| {
                cells.add(corner, points.len());
                points.push(corner);
                points.len() - 1
            })
        };
        let mut parts = Vec::new();
        for face in &solid.faces {
            for corners in face.triangles().map(|corners| corners.map(&mut number)) {
                if sides(corners).iter().all(|[a, b]| a != b) {
                    parts.push(Part { corners, normal: face.plane.normal, mark: face.mark });
                }
            }
        }
        Self { points, parts, around: Vec::new() }
    }

    /// Divides triangles at corners of others that lie on their sides. Only sides without a triangle beyond have any.
    fn close_gaps(&mut self, distance: f64) {
        let all: HashSet<[usize; 2]> = self.parts.iter().flat_map(|part| sides(part.corners)).collect();
        let is_open = |[a, b]: &[usize; 2]| !all.contains(&[*b, *a]);
        let points = &self.points;
        let mut open: Vec<usize> = all.iter().filter(|side| is_open(side)).flatten().copied().collect();
        open.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]).then(a.cmp(b)));
        open.dedup();
        let between = |[a, b]: [usize; 2]| {
            let (start, way) = (points[a], points[b] - points[a]);
            let length = way.length();
            let [low, high] = [points[a][0].min(points[b][0]) - distance, points[a][0].max(points[b][0]) + distance];
            let first = open.partition_point(|corner| points[*corner][0] < low);
            let near = open[first..].iter().take_while(|corner| points[**corner][0] <= high);
            let place = |corner: &usize| {
                let from = points[*corner] - start;
                let along = from.dot(way) / length;
                let is_on = along > 0.0 && along < length && from.cross(way).length() <= distance * length;
                (is_on && *corner != a && *corner != b).then_some((along, *corner))
            };
            let mut found: Vec<_> = near.filter_map(place).collect();
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            found
        };
        for at in 0..self.parts.len() {
            let Part { corners, normal, mark } = self.parts[at];
            // The triangles that this one becomes; one of them always has what is left of the side.
            let mut own = vec![corners];
            for side in sides(corners).into_iter().filter(is_open) {
                let [mut start, end] = side;
                for (_, corner) in between(side) {
                    let rest = own.iter_mut().find_map(|corners| {
                        let third = sides(*corners).iter().position(|side| *side == [start, end])?;
                        Some((corners[(third + 2) % 3], corners))
                    });
                    let Some((third, rest)) = rest.filter(|(third, _)| *third != corner) else { continue };
                    *rest = [corner, end, third];
                    own.push([start, corner, third]);
                    start = corner;
                }
            }
            if self.parts.len() + own.len() > MOST_TRIANGLES {
                return;
            }
            self.parts[at].corners = own[0];
            self.parts.extend(own[1..].iter().map(|corners| Part { corners: *corners, normal, mark }));
        }
    }

    /// Takes out every point that nothing needs.
    fn simplify(&mut self, limits: &Reduction) {
        self.around = vec![Vec::new(); self.points.len()];
        for (at, part) in self.parts.iter().enumerate() {
            part.corners.iter().for_each(|corner| self.around[*corner].push(at));
        }
        let mut waiting: VecDeque<usize> = (0..self.points.len()).collect();
        let mut is_waiting = vec![true; self.points.len()];
        while let Some(point) = waiting.pop_front() {
            is_waiting[point] = false;
            let target = loop {
                let target = self.target(point, limits);
                if target.is_some() || !self.flip(point) {
                    break target;
                }
            };
            let Some(target) = target else { continue };
            for at in std::mem::take(&mut self.around[point]) {
                let corners = self.parts[at].corners;
                if corners.contains(&target) {
                    corners.iter().for_each(|corner| self.around[*corner].retain(|other| *other != at));
                } else {
                    self.parts[at].corners = corners.map(|corner| if corner == point { target } else { corner });
                    self.around[target].push(at);
                }
                for corner in corners {
                    if corner != point && !std::mem::replace(&mut is_waiting[corner], true) {
                        waiting.push_back(corner);
                    }
                }
            }
        }
    }

    /// Gives a point one neighbour less, by exchanging a side at it for the other diagonal of the two triangles there.
    fn flip(&mut self, point: usize) -> bool {
        let own = || self.around[point].iter().map(|at| (*at, &self.parts[*at], self.parts[*at].opposite(point)));
        let flipped = |(at, part, [a, b]): (usize, &Part<T>, [usize; 2])| {
            let (other, beyond, [_, c]) = own().find(|(_, _, side)| side[0] == b)?;
            let is_side = self.around[a].iter().any(|at| self.parts[*at].corners.contains(&c));
            let corners = [[point, a, c], [a, b, c]];
            let [kept, cut] = corners.map(|corners| self.height(corners, part.normal));
            (part.is_flat_with(beyond) && !is_side && kept.min(cut) > THINNEST).then_some((
                kept.min(cut),
                [at, other],
                corners,
            ))
        };
        let best = own().filter_map(flipped).max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, [at, other], [kept, cut])) = best else { return false };
        (self.parts[at].corners, self.parts[other].corners) = (kept, cut);
        self.around[point].retain(|own| *own != other);
        self.around[cut[1]].retain(|own| *own != at);
        self.around[cut[0]].push(other);
        self.around[cut[2]].push(at);
        true
    }

    /// How high a triangle is compared to its longest side, times that; below zero if it faces the other way.
    fn height(&self, corners: [usize; 3], front: Vector) -> f64 {
        let [a, b, c] = corners.map(|corner| self.points[corner]);
        let longest = [b - a, c - b, a - c].map(Vector::length).into_iter().fold(0.0, f64::max);
        (b - a).cross(c - a).dot(front) / (longest * longest)
    }

    /// The neighbour that a point can move to without changing anything but how surfaces are divided. Nothing if the
    /// point is needed.
    fn target(&self, point: usize, limits: &Reduction) -> Option<usize> {
        let at = self.points[point];
        let own = &self.around[point];
        // Every side at the point, by its other end.
        let mut beside: Vec<(usize, &Part<T>)> = Vec::with_capacity(2 * own.len());
        for part in own.iter().map(|at| &self.parts[*at]) {
            beside.extend(part.corners.iter().filter(|corner| **corner != point).map(|corner| (*corner, part)));
        }
        beside.sort_by_key(|(corner, _)| *corner);
        let by_neighbour = || beside.chunk_by(|a, b| a.0 == b.0);
        let is_flat = |side: &&[(usize, &Part<T>)]| matches!(side, [(_, a), (_, b)] if a.mark == b.mark && a.normal.dot(b.normal) >= FLAT);
        let mut targets: Vec<usize> = by_neighbour().filter(|side| !is_flat(side)).map(|side| side[0].0).collect();
        match targets[..] {
            [] => targets = by_neighbour().map(|side| side[0].0).collect(),
            [a, b] => {
                let [there, on] = [at - self.points[a], self.points[b] - at].map(Vector::unit);
                there.zip(on).filter(|(there, on)| there.dot(*on) > limits.straightness)?;
            }
            _ => return None,
        }
        // Joining may have moved corners a little out of the plane.
        let flat = limits.gap.max(limits.join).max(SMALLEST);
        let shape = |target: usize| {
            // Neighbours of both must be corners of triangles between them, or surfaces would touch.
            let shared = by_neighbour().find(|side| side[0].0 == target)?;
            let is_known = |corner: usize| beside.binary_search_by_key(&corner, |(other, _)| *other).is_ok();
            let is_between = |corner: usize| shared.iter().any(|(_, part)| part.corners.contains(&corner));
            let others = self.around[target].iter().flat_map(|at| self.parts[*at].corners);
            if others
                .into_iter()
                .any(|corner| corner != point && corner != target && is_known(corner) && !is_between(corner))
            {
                return None;
            }
            let mut worst = f64::INFINITY;
            for part in own.iter().map(|at| &self.parts[*at]).filter(|part| !part.corners.contains(&target)) {
                let [a, b, c] = part.corners.map(|corner| self.points[if corner == point { target } else { corner }]);
                let longest = [b - a, c - b, a - c].map(Vector::length).into_iter().fold(0.0, f64::max);
                let height = (b - a).cross(c - a).dot(part.normal) / (longest * longest);
                let is_kept = height > THINNEST && part.normal.dot(self.points[target] - at).abs() <= flat;
                worst = worst.min(if is_kept { height } else { return None });
            }
            Some((worst, target))
        };
        let best = targets.iter().filter_map(|target| shape(*target)).max_by(|a, b| a.0.total_cmp(&b.0));
        best.map(|(_, target)| target)
    }
}
