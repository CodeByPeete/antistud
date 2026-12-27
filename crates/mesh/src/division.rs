use std::collections::BTreeSet;

use decimal::Decimal;

use crate::Vector;
use crate::crossing::crossing;

/// Points closer than this are one point, and a given line this close to a point goes through it.
const APART: f64 = 1e-3;
/// A line that is even closer to a point only misses it by the limits of calculation.
const ON_IT: f64 = 1e-9;

/// What is joined first shapes the triangles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// Every point in its turn with all others: first the corners, then all other points by their coordinates.
    InOrder,
    /// Points that are close to each other. Makes the least narrow triangles.
    Nearest,
}

/// Divides a flat area into triangles along lines, without gaps: collects the lines first, in any order. They may
/// cross and touch each other.
#[derive(Clone, Debug)]
pub struct Division {
    /// The directions in which the area reaches.
    across: [Vector; 2],
    points: Vec<Vector<Decimal>>,
    /// The points as seen from the front.
    seen: Vec<[f64; 2]>,
    corners: usize,
    lines: Vec<[usize; 2]>,
}

/// A divided area.
#[derive(Clone, Debug, Default)]
pub struct Divided {
    /// All corners of triangles.
    pub points: Vec<Vector<Decimal>>,
    /// The numbers of the corners of each triangle, counter-clockwise as seen from the front.
    pub triangles: Vec<[usize; 3]>,
    /// The given lines in their final pieces; the lower number comes first.
    pub lines: BTreeSet<[usize; 2]>,
}

/// Twice the area of a triangle; negative if its corners go clockwise.
fn turn([a, b, c]: [[f64; 2]; 3]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

impl Division {
    /// An area whose front points in this direction, with these corners. All else must be in the same plane. Nothing
    /// if the direction has no length.
    pub fn new(front: Vector, corners: &[Vector<Decimal>]) -> Option<Self> {
        let front = front.unit()?;
        let aside = Vector::AXES.into_iter().min_by(|a, b| a.dot(front).abs().total_cmp(&b.dot(front).abs()))?;
        let right = aside.cross(front).unit()?;
        let across = [right, front.cross(right)];
        let mut new = Self { across, points: Vec::new(), seen: Vec::new(), corners: 0, lines: Vec::new() };
        for corner in corners {
            new.number(*corner);
        }
        new.corners = new.points.len();
        Some(new)
    }

    /// Adds a line that must stay an edge of triangles.
    pub fn line(&mut self, ends: [Vector<Decimal>; 2]) {
        let [a, b] = ends.map(|end| self.number(end));
        if a != b && !self.lines.contains(&pair(a, b)) {
            self.lines.push(pair(a, b));
        }
    }

    /// The number of a point; it is added if there is none at its place.
    fn number(&mut self, point: Vector<Decimal>) -> usize {
        let [x, y] = self.across.map(|axis| axis.dot(point.real()));
        let is_here = |other: &[f64; 2]| (other[0] - x).hypot(other[1] - y) < APART;
        self.seen.iter().position(is_here).unwrap_or_else(|| {
            self.points.push(point);
            self.seen.push([x, y]);
            self.points.len() - 1
        })
    }

    /// How far a point is on the way from `a` to `b`, if the line between them is `near` it.
    fn along(&self, [a, b]: [usize; 2], point: usize, near: f64) -> Option<f64> {
        if point == a || point == b {
            return None;
        }
        let [from, to, here] = [a, b, point].map(|at| self.seen[at]);
        let way = [to[0] - from[0], to[1] - from[1]];
        let length = way[0].hypot(way[1]);
        let part = ((here[0] - from[0]) * way[0] + (here[1] - from[1]) * way[1]) / (length * length);
        ((0.0..=1.0).contains(&part) && turn([from, to, here]).abs() < near * length).then_some(part)
    }

    /// Whether two lines cross between their ends.
    fn cross(&self, [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
        let side = |ends: [usize; 2], point| turn([ends[0], ends[1], point].map(|at| self.seen[at])) > 0.0;
        a != c && a != d && b != c && b != d && side([a, b], c) != side([a, b], d) && side([c, d], a) != side([c, d], b)
    }

    /// Divides the lines where they cross each other or go through points.
    fn split_lines(&mut self) -> BTreeSet<[usize; 2]> {
        let lines = std::mem::take(&mut self.lines);
        for (at, line) in lines.iter().enumerate() {
            for other in &lines[at + 1..] {
                if self.cross(*line, *other) {
                    let [line, other] = [line, other].map(|ends| ends.map(|end| self.points[end]));
                    crossing(line, other).map(|point| self.number(point));
                }
            }
        }
        let mut pieces = BTreeSet::new();
        for [a, b] in lines {
            let on_it = (0..self.points.len()).filter_map(|point| Some((self.along([a, b], point, APART)?, point)));
            let mut stops: Vec<(f64, usize)> = [(0.0, a), (1.0, b)].into_iter().chain(on_it).collect();
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            pieces.extend(stops.windows(2).map(|ends| pair(ends[0].1, ends[1].1)));
        }
        pieces
    }

    /// Whether the line between two points is near another one.
    fn passes(&self, pair: [usize; 2], near: f64) -> bool {
        (0..self.points.len()).any(|point| self.along(pair, point, near).is_some())
    }

    /// All pairs of points, the ones to join first in front.
    fn pairs(&self, join: Join) -> Vec<[usize; 2]> {
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        // Points in a row count as in a row although they were calculated.
        let place = |point: &usize| self.points[*point].real().map(|value| (value / APART * 100.0).round() as i64).0;
        order[self.corners..].sort_by_cached_key(place);
        let pairs = order.iter().enumerate().flat_map(|(at, a)| order[at + 1..].iter().map(|b| pair(*a, *b)));
        let mut pairs: Vec<[usize; 2]> = pairs.collect();
        if join == Join::Nearest {
            let length = |[a, b]: [usize; 2]| {
                let [from, to] = [self.seen[a], self.seen[b]];
                (to[0] - from[0]).hypot(to[1] - from[1])
            };
            pairs.sort_by(|a, b| length(*a).total_cmp(&length(*b)));
        }
        pairs
    }

    /// Fills everything between the outermost points with triangles.
    pub fn divide(mut self, join: Join) -> Divided {
        let lines = self.split_lines();
        let mut edges: Vec<[usize; 2]> = lines.iter().copied().collect();
        // Lines that hardly miss a point make narrow triangles, so they only get the place that is left. Without them
        // there would be gaps.
        let (near, apart): (Vec<_>, Vec<_>) = self.pairs(join).into_iter().partition(|pair| self.passes(*pair, APART));
        for pair in apart.into_iter().chain(near.into_iter().filter(|pair| !self.passes(*pair, ON_IT))) {
            if !edges.iter().any(|edge| *edge == pair || self.cross(pair, *edge)) {
                edges.push(pair);
            }
        }
        // For every point the ones with a lower number that it is joined with.
        let mut below = vec![BTreeSet::new(); self.points.len()];
        edges.iter().for_each(|[a, b]| _ = below[*b].insert(*a));
        let mut triangles = Vec::new();
        for c in 0..below.len() {
            for b in &below[c] {
                for a in below[*b].intersection(&below[c]) {
                    let corners =
                        if turn([*a, *b, c].map(|at| self.seen[at])) > 0.0 { [*a, *b, c] } else { [*a, c, *b] };
                    if !(0..self.points.len()).any(|point| self.is_in(corners, point)) {
                        triangles.push(corners);
                    }
                }
            }
        }
        Divided { points: self.points, triangles, lines }
    }

    fn is_in(&self, [a, b, c]: [usize; 3], point: usize) -> bool {
        ![a, b, c].contains(&point)
            && [[a, b], [b, c], [c, a]].iter().all(|[a, b]| turn([*a, *b, point].map(|at| self.seen[at])) > 0.0)
    }
}
