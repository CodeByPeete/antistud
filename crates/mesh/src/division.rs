use std::collections::BTreeSet;

use decimal::Decimal;

use crate::Vector;
use crate::crossing::{crossing, sides};
use crate::drawing::turn;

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

/// A divided area.
#[derive(Clone, Debug)]
pub struct Divided {
    /// All corners of triangles.
    pub points: Vec<Vector<Decimal>>,
    /// The numbers of the corners of each triangle, counter-clockwise as seen from the front.
    pub triangles: Vec<[usize; 3]>,
    /// The given lines in their final pieces; the lower number comes first.
    pub lines: BTreeSet<[usize; 2]>,
}

/// Divides a flat area into triangles, without gaps: everything between the outermost points. The lines stay edges of
/// triangles; they may cross and touch each other. All must be in one plane, whose front points in this direction.
/// Nothing if the direction has no length.
pub fn divide(
    front: Vector,
    corners: &[Vector<Decimal>],
    lines: impl IntoIterator<Item = [Vector<Decimal>; 2]>,
    join: Join,
) -> Option<Divided> {
    let front = front.unit()?;
    let aside = Vector::AXES.into_iter().min_by(|a, b| a.dot(front).abs().total_cmp(&b.dot(front).abs()))?;
    let right = aside.cross(front).unit()?;
    let mut plan = Plan { across: [right, front.cross(right)], points: Vec::new(), seen: Vec::new() };
    corners.iter().for_each(|corner| _ = plan.number(*corner));
    let corners = plan.points.len();
    let lines = plan.split(lines);
    let mut edges: Vec<[usize; 2]> = lines.iter().copied().collect();
    for pair in plan.pairs(corners, join) {
        if !edges.iter().any(|edge| *edge == pair || plan.cross(pair, *edge)) {
            edges.push(pair);
        }
    }
    Some(Divided { triangles: plan.triangles(&edges), points: plan.points, lines })
}

fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// The points of an area, by their numbers.
struct Plan {
    /// The directions in which the area reaches.
    across: [Vector; 2],
    points: Vec<Vector<Decimal>>,
    /// The points as a drawing of the front.
    seen: Vec<Vector>,
}

impl Plan {
    /// The number of a point; it is added if there is none at its place.
    fn number(&mut self, point: Vector<Decimal>) -> usize {
        let [x, y] = self.across.map(|axis| axis.dot(point.real()));
        let here = Vector([x, y, 0.0]);
        self.seen.iter().position(|other| (*other - here).length() < APART).unwrap_or_else(|| {
            self.points.push(point);
            self.seen.push(here);
            self.points.len() - 1
        })
    }

    fn turn(&self, corners: [usize; 3]) -> f64 {
        turn(corners.map(|at| self.seen[at]))
    }

    fn length(&self, [a, b]: [usize; 2]) -> f64 {
        (self.seen[b] - self.seen[a]).length()
    }

    /// The points that the line between two others is this `near` to, and how far each is on the way.
    fn on(&self, [a, b]: [usize; 2], near: f64) -> impl Iterator<Item = (f64, usize)> {
        let (from, way, length) = (self.seen[a], self.seen[b] - self.seen[a], self.length([a, b]));
        let others = (0..self.seen.len()).filter(move |point| *point != a && *point != b);
        let parts = others.map(move |point| ((self.seen[point] - from).dot(way) / (length * length), point));
        parts.filter(move |(part, point)| (0.0..=1.0).contains(part) && self.turn([a, b, *point]).abs() < near * length)
    }

    /// Whether two lines cross between their ends.
    fn cross(&self, [a, b]: [usize; 2], [c, d]: [usize; 2]) -> bool {
        let are_apart = |line: [usize; 2], [a, b]: [usize; 2]| {
            let [first, second] = [a, b].map(|end| self.turn([line[0], line[1], end]) > 0.0);
            first != second
        };
        a != c && a != d && b != c && b != d && are_apart([a, b], [c, d]) && are_apart([c, d], [a, b])
    }

    /// Divides lines where they cross each other or go through points.
    fn split(&mut self, given: impl IntoIterator<Item = [Vector<Decimal>; 2]>) -> BTreeSet<[usize; 2]> {
        let mut lines: Vec<[usize; 2]> = Vec::new();
        for [a, b] in given {
            let line = pair(self.number(a), self.number(b));
            if line[0] != line[1] && !lines.contains(&line) {
                lines.push(line);
            }
        }
        for (at, line) in lines.iter().enumerate() {
            for other in lines[at + 1..].iter().filter(|other| self.cross(*line, **other)).collect::<Vec<_>>() {
                let [line, other] = [line, other].map(|ends| ends.map(|end| self.points[end]));
                crossing(line, other).map(|point| self.number(point));
            }
        }
        let mut pieces = BTreeSet::new();
        for [a, b] in lines {
            let mut stops: Vec<(f64, usize)> = [(0.0, a), (1.0, b)].into_iter().chain(self.on([a, b], APART)).collect();
            stops.sort_by(|a, b| a.0.total_cmp(&b.0));
            pieces.extend(stops.windows(2).map(|ends| pair(ends[0].1, ends[1].1)));
        }
        pieces
    }

    /// All pairs of points that no other point is between, the ones to join first in front.
    fn pairs(&self, corners: usize, join: Join) -> impl Iterator<Item = [usize; 2]> {
        let mut order: Vec<usize> = (0..self.points.len()).collect();
        // Points in a row count as in a row although they were calculated.
        let place = |point: &usize| self.points[*point].real().map(|value| (value / APART * 100.0).round() as i64).0;
        order[corners..].sort_by_cached_key(place);
        let pairs = order.iter().enumerate().flat_map(|(at, a)| order[at + 1..].iter().map(|b| pair(*a, *b)));
        // Lines that hardly miss a point make narrow triangles, so they only get the place that is left. Without them
        // there would be gaps.
        let is_late = |pair| self.on(pair, APART).next().is_some();
        let pairs =
            pairs.map(|pair| (is_late(pair), if join == Join::Nearest { self.length(pair) } else { 0.0 }, pair));
        let mut pairs: Vec<_> =
            pairs.filter(|(late, _, pair)| !late || self.on(*pair, ON_IT).next().is_none()).collect();
        pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        pairs.into_iter().map(|(.., pair)| pair)
    }

    /// The triangles that edges enclose without any point in them.
    fn triangles(&self, edges: &[[usize; 2]]) -> Vec<[usize; 3]> {
        // For every point the ones with a lower number that it is joined with.
        let mut below = vec![BTreeSet::new(); self.points.len()];
        edges.iter().for_each(|[a, b]| _ = below[*b].insert(*a));
        let corners = below.iter().enumerate().flat_map(|(c, joined)| {
            let below = &below;
            joined.iter().flat_map(move |b| below[*b].intersection(joined).map(move |a| [*a, *b, c]))
        });
        let forward = |[a, b, c]: [usize; 3]| if self.turn([a, b, c]) > 0.0 { [a, b, c] } else { [a, c, b] };
        let is_empty = |corners: &[usize; 3]| {
            let holds = |point: usize| sides(corners).all(|[a, b]| self.turn([a, b, point]) > 0.0);
            !(0..self.points.len()).any(holds)
        };
        corners.map(forward).filter(is_empty).collect()
    }
}
