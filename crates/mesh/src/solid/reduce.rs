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

/// A triangle, starting with each of its corners.
fn turns([a, b, c]: [usize; 3]) -> [[usize; 3]; 3] {
    [[a, b, c], [b, c, a], [c, a, b]]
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
            let triangles = face.triangles().map(|corners| corners.map(&mut number));
            let triangles = triangles.filter(|[a, b, c]| a != b && b != c && c != a);
            parts.extend(triangles.map(|corners| Part { corners, normal: face.plane.normal, mark: face.mark }));
        }
        Self { points, parts, around: Vec::new() }
    }

    /// Divides triangles at corners of others that lie on their sides. Only sides without a triangle beyond have any.
    fn close_gaps(&mut self, distance: f64) {
        let points = &self.points;
        let mut sides: HashSet<[usize; 2]> =
            self.parts.iter().flat_map(|part| turns(part.corners)).map(|[a, b, _]| [a, b]).collect();
        let mut open: Vec<usize> =
            sides.iter().filter(|[a, b]| !sides.contains(&[*b, *a])).flatten().copied().collect();
        open.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]).then(a.cmp(b)));
        open.dedup();
        // The first corner of others on the way from one corner to the next one.
        let between = |[a, b, c]: [usize; 3]| {
            let (start, end) = (points[a], points[b]);
            let length = (end - start).length();
            let first = open.partition_point(|corner| points[*corner][0] < start[0].min(end[0]) - distance);
            let near = open[first..].iter().take_while(|corner| points[**corner][0] <= start[0].max(end[0]) + distance);
            let place = |corner: &usize| {
                let [from, to] = [points[*corner] - start, points[*corner] - end];
                let is_on = from.length() < length
                    && to.length() < length
                    && from.cross(to).length() <= distance * length
                    && ![a, b, c].contains(corner);
                is_on.then_some((from.length(), *corner))
            };
            near.filter_map(place).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, corner)| corner)
        };
        let mut waiting = std::mem::take(&mut self.parts);
        while let Some(part) = waiting.pop() {
            let is_full = waiting.len() + self.parts.len() > MOST_TRIANGLES;
            let open = turns(part.corners).into_iter().filter(|[a, b, _]| !is_full && !sides.contains(&[*b, *a]));
            let cut = { open }.find_map(|[a, b, c]| Some(([a, b, c], between([a, b, c])?)));
            if let Some(([a, b, c], corner)) = cut {
                sides.extend([[corner, c], [c, corner]]);
                waiting.extend([[a, corner, c], [corner, b, c]].map(|corners| Part { corners, ..part }));
            } else {
                self.parts.push(part);
            }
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
            if self.targets(point, limits).is_empty() {
                continue;
            }
            // With fewer triangles around it there is always a way.
            while self.flip(point) {}
            let targets = self.targets(point, limits);
            let Some(target) = targets.into_iter().find(|target| self.can_move(point, *target, limits)) else {
                continue;
            };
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

    /// The sides at a point: their other ends and a triangle that has them, in the order of the ends.
    fn sides(&self, point: usize) -> Vec<(usize, &Part<T>)> {
        let parts = self.around[point].iter().map(|at| &self.parts[*at]);
        let ends = |part: &'_ Part<T>| part.corners.into_iter().filter(move |corner| *corner != point);
        let mut sides: Vec<_> = parts.flat_map(|part| ends(part).map(move |end| (end, part))).collect();
        sides.sort_by_key(|(end, _)| *end);
        sides
    }

    /// The neighbours that a point could move to without changing a border. None if the point is needed.
    fn targets(&self, point: usize, limits: &Reduction) -> Vec<usize> {
        let sides = self.sides(point);
        let (flat, borders): (Vec<_>, Vec<_>) =
            sides.chunk_by(|a, b| a.0 == b.0).partition(|side| matches!(side, [(_, a), (_, b)] if a.is_flat_with(b)));
        let ends = |sides: Vec<&[(usize, &Part<T>)]>| sides.into_iter().map(|side| side[0].0).collect();
        let at = self.points[point];
        match borders[..] {
            [] => ends(flat),
            [&[(a, _), ..], &[(b, _), ..]] => match [at - self.points[a], self.points[b] - at].map(Vector::unit) {
                [Some(there), Some(on)] if there.dot(on) > limits.straightness => ends(borders),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// Gives a point one neighbour less, by exchanging a side at it for the other diagonal of the two triangles there.
    fn flip(&mut self, point: usize) -> bool {
        let turned = |at: usize| turns(self.parts[at].corners).into_iter().find(|corners| corners[0] == point);
        let flipped = |at: usize| {
            let [_, a, b] = turned(at)?;
            let beyond =
                |other: &usize| turned(*other).filter(|corners| corners[1] == b).map(|corners| (*other, corners[2]));
            let (other, c) = self.around[point].iter().find_map(beyond)?;
            let part = &self.parts[at];
            let corners = [[point, a, c], [a, b, c]];
            let shape =
                corners.map(|corners| self.shape(corners, part.normal)).into_iter().fold(f64::INFINITY, f64::min);
            let is_side = self.around[a].iter().any(|at| self.parts[*at].corners.contains(&c));
            let is_better = part.is_flat_with(&self.parts[other]) && !is_side && shape > THINNEST;
            is_better.then_some((shape, [at, other], corners))
        };
        let best = self.around[point].iter().filter_map(|at| flipped(*at)).max_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, [at, other], corners)) = best else { return false };
        [self.parts[at].corners, self.parts[other].corners] = corners;
        let [a, b, c] = corners[1];
        self.around[point].retain(|own| *own != other);
        self.around[b].retain(|own| *own != at);
        self.around[a].push(other);
        self.around[c].push(at);
        true
    }

    /// How high a triangle is compared to its longest side; below zero if it faces the other way.
    fn shape(&self, corners: [usize; 3], front: Vector) -> f64 {
        let [a, b, c] = corners.map(|corner| self.points[corner]);
        let longest = [b - a, c - b, a - c].map(Vector::length).into_iter().fold(0.0, f64::max);
        (b - a).cross(c - a).dot(front) / (longest * longest)
    }

    /// Whether a point can move to a neighbour so that all surfaces stay where they are.
    fn can_move(&self, point: usize, target: usize, limits: &Reduction) -> bool {
        // Joining may have moved corners a little out of the plane.
        let flat = limits.gap.max(limits.join).max(SMALLEST);
        let way = self.points[target] - self.points[point];
        let parts = self.around[point].iter().map(|at| &self.parts[*at]);
        let (between, others): (Vec<_>, Vec<_>) = parts.partition(|part| part.corners.contains(&target));
        let keeps = |part: &&Part<T>| {
            let corners = part.corners.map(|corner| if corner == point { target } else { corner });
            part.normal.dot(way).abs() <= flat && self.shape(corners, part.normal) > THINNEST
        };
        // Neighbours of both are corners of the triangles between them, or surfaces would touch.
        let [mut own, theirs] =
            [point, target].map(|at| self.sides(at).into_iter().map(|(end, _)| end).collect::<Vec<_>>());
        own.dedup();
        own.retain(|end| theirs.contains(end));
        own.len() <= between.len() && others.iter().all(keeps)
    }
}

impl<T: PartialEq> Part<T> {
    /// Whether nobody sees the border between both.
    fn is_flat_with(&self, other: &Self) -> bool {
        self.mark == other.mark && self.normal.dot(other.normal) >= FLAT
    }
}
