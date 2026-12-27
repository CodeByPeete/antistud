use std::collections::{HashMap, HashSet, VecDeque};

use super::{Face, Solid, Triangle};
use crate::Vector;

/// Neighbouring surfaces are flat together if the cosine between their fronts is at least this.
const FLAT: f64 = 1.0 - 1e-7;
/// Triangles lower than this part of their longest side are none.
const THINNEST: f64 = 1e-9;

/// Smaller differences come from the calculation itself.
const SMALLEST: f64 = 1e-6;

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
        let (points, corners) = weld(&solid.faces, self.join);
        let mut net = Net { points, faces: Vec::new(), around: Vec::new() };
        let mut rings: Vec<(Vec<usize>, &Face<T>)> = corners.into_iter().zip(&solid.faces).collect();
        rings.retain(|(ring, _)| ring.len() > 2);
        close_gaps(&mut rings, &net.points, self.gap);
        net.around.resize_with(net.points.len(), Vec::new);
        for (ring, face) in rings {
            let normal = face.plane.normal;
            let fan = || ring[1..].windows(2).map(|pair| [ring[0], pair[0], pair[1]]).collect();
            for corners in fill(&net.points, &ring, normal).unwrap_or_else(fan) {
                net.add(Part { corners, normal, mark: face.mark });
            }
        }
        net.simplify(self);
        let parts = net.faces.iter().flatten();
        parts.map(|part| (part.corners.map(|corner| net.points[corner]), part.mark)).collect()
    }
}

/// Numbers the corners of surfaces; close ones get the same number. No surface has one twice in a row.
fn weld<T>(faces: &[Face<T>], distance: f64) -> (Vec<Vector>, Vec<Vec<usize>>) {
    let distance = distance.max(SMALLEST);
    let mut points: Vec<Vector> = Vec::new();
    let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut number = |point: Vector| {
        let [x, y, z] = point.map(|value| (value / distance).floor() as i64).0;
        let near = (-1..=1).flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| [x + a, y + b, z + c])));
        let is_same = |other: &&usize| (points[**other] - point).0.iter().all(|value| value.abs() <= distance);
        let found = near.filter_map(|cell| cells.get(&cell)).flatten().find(is_same);
        found.copied().unwrap_or_else(|| {
            points.push(point);
            cells.entry([x, y, z]).or_default().push(points.len() - 1);
            points.len() - 1
        })
    };
    let ring = |face: &Face<T>| {
        let mut ring: Vec<_> = face.corners.iter().map(|corner| number(*corner)).collect();
        ring.dedup();
        while ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        ring
    };
    let rings = faces.iter().map(ring).collect();
    (points, rings)
}

fn edges(ring: &[usize]) -> impl Iterator<Item = [usize; 2]> {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| [*a, *b])
}

/// Adds corners of other surfaces to edges they lie on. Only edges without a surface on the other side have any.
fn close_gaps<T>(rings: &mut [(Vec<usize>, &Face<T>)], points: &[Vector], distance: f64) {
    let all: HashSet<[usize; 2]> = rings.iter().flat_map(|(ring, _)| edges(ring)).collect();
    let is_open = |[a, b]: [usize; 2]| !all.contains(&[b, a]);
    let mut open: Vec<usize> = all.iter().filter(|edge| is_open(**edge)).flatten().copied().collect();
    open.sort_by(|a, b| points[*a][0].total_cmp(&points[*b][0]).then(a.cmp(b)));
    open.dedup();
    for (ring, _) in rings {
        let between = |[a, b]: [usize; 2]| {
            let (start, way) = (points[a], points[b] - points[a]);
            let length = way.length();
            let [low, high] = [start[0].min(points[b][0]) - distance, start[0].max(points[b][0]) + distance];
            let first = open.partition_point(|corner| points[*corner][0] < low);
            let near = open[first..].iter().take_while(|corner| points[**corner][0] <= high);
            let place = |corner: &usize| {
                let from = points[*corner] - start;
                let along = from.dot(way) / length;
                let is_between = along > 0.0 && along < length && from.cross(way).length() <= distance * length;
                (is_between && *corner != a && *corner != b).then_some((along, *corner))
            };
            let mut found: Vec<_> = if is_open([a, b]) { near.filter_map(place).collect() } else { Vec::new() };
            found.sort_by(|a, b| a.0.total_cmp(&b.0));
            found
        };
        let closed = edges(ring).flat_map(|edge| {
            let more = between(edge).into_iter().map(|(_, corner)| corner);
            std::iter::once(edge[0]).chain(more)
        });
        let closed: Vec<usize> = closed.collect();
        // A thin surface could meet the same corner on both sides; it stays as it is.
        if closed.iter().collect::<HashSet<_>>().len() == closed.len() {
            *ring = closed;
        }
    }
}

/// Divides a flat surface with these corners into triangles of a good shape. Nothing if it isn't simple.
fn fill(points: &[Vector], ring: &[usize], normal: Vector) -> Option<Vec<[usize; 3]>> {
    let (_, axis) =
        Vector::AXES.iter().map(|axis| (axis.dot(normal).abs(), axis)).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let right = axis.cross(normal).unit()?;
    let up = normal.cross(right);
    let mut ring: Vec<(usize, [f64; 2])> =
        ring.iter().map(|corner| (*corner, [right.dot(points[*corner]), up.dot(points[*corner])])).collect();
    let area = |[a, b, c]: [[f64; 2]; 3]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let square = |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2);
    let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
    while ring.len() > 2 {
        let count = ring.len();
        let shape = |at: usize| {
            let own = [(at + count - 1) % count, at, (at + 1) % count];
            let [a, b, c] = own.map(|at| ring[at].1);
            let longest = square(a, b).max(square(b, c)).max(square(c, a));
            let limit = longest * THINNEST;
            let size = area([a, b, c]);
            let holds =
                |point: [f64; 2]| [[a, b], [b, c], [c, a]].iter().all(|[from, to]| area([*from, *to, point]) >= -limit);
            let is_ear = size > limit && (0..count).all(|at| own.contains(&at) || !holds(ring[at].1));
            is_ear.then_some((size / longest, at))
        };
        let (_, best) = (0..count).filter_map(shape).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
        triangles.push([(best + count - 1) % count, best, (best + 1) % count].map(|at| ring[at].0));
        ring.remove(best);
    }
    Some(triangles)
}

struct Part<T> {
    corners: [usize; 3],
    normal: Vector,
    mark: T,
}

/// Triangles that know their neighbours.
struct Net<T> {
    points: Vec<Vector>,
    faces: Vec<Option<Part<T>>>,
    /// The triangles at each point.
    around: Vec<Vec<usize>>,
}

/// The surfaces around a point that are flat together and have the same mark.
struct Region<T> {
    normal: Vector,
    mark: T,
    /// The sides that are opposite to the point.
    edges: Vec<[usize; 2]>,
}

impl<T> Region<T> {
    /// The corners around it in their order, and whether they go all the way round. Nothing if it is torn.
    fn ring(&self) -> Option<(Vec<usize>, bool)> {
        let next: HashMap<usize, usize> = self.edges.iter().map(|[a, b]| (*a, *b)).collect();
        let ends: HashSet<usize> = next.values().copied().collect();
        if next.len() != self.edges.len() || ends.len() != self.edges.len() {
            return None;
        }
        let start = self.edges.iter().map(|[a, _]| *a).find(|a| !ends.contains(a));
        let mut ring = vec![start.or_else(|| self.edges.first().map(|edge| edge[0]))?];
        while let Some(corner) = ring.last().and_then(|last| next.get(last)).filter(|corner| **corner != ring[0]) {
            ring.push(*corner);
        }
        let is_closed = start.is_none();
        (ring.len() == self.edges.len() + usize::from(!is_closed)).then_some((ring, is_closed))
    }
}

impl<T: Copy + PartialEq> Net<T> {
    fn add(&mut self, part: Part<T>) {
        for corner in part.corners {
            self.around[corner].push(self.faces.len());
        }
        self.faces.push(Some(part));
    }

    /// Takes out every point that nothing needs.
    fn simplify(&mut self, limits: &Reduction) {
        let mut waiting: VecDeque<usize> = (0..self.points.len()).collect();
        let mut is_waiting = vec![true; self.points.len()];
        while let Some(point) = waiting.pop_front() {
            is_waiting[point] = false;
            let Some(parts) = self.without(point, limits) else { continue };
            let mut neighbours: Vec<usize> = Vec::new();
            for face in std::mem::take(&mut self.around[point]) {
                for corner in self.faces[face].take().map_or([point; 3], |part| part.corners) {
                    self.around[corner].retain(|other| *other != face);
                    neighbours.push(corner);
                }
            }
            for corner in neighbours {
                if corner != point && !std::mem::replace(&mut is_waiting[corner], true) {
                    waiting.push_back(corner);
                }
            }
            parts.into_iter().for_each(|part| self.add(part));
        }
    }

    fn regions(&self, point: usize) -> Vec<Region<T>> {
        let mut regions: Vec<Region<T>> = Vec::new();
        for Part { corners: [a, b, c], normal, mark } in
            self.around[point].iter().filter_map(|at| self.faces[*at].as_ref())
        {
            let edge = if *a == point {
                [*b, *c]
            } else if *b == point {
                [*c, *a]
            } else {
                [*a, *b]
            };
            match regions.iter_mut().find(|region| region.mark == *mark && region.normal.dot(*normal) >= FLAT) {
                Some(region) => region.edges.push(edge),
                None => regions.push(Region { normal: *normal, mark: *mark, edges: vec![edge] }),
            }
        }
        regions
    }

    /// The triangles that can replace those around a point, or nothing if the point is needed.
    fn without(&self, point: usize, limits: &Reduction) -> Option<Vec<Part<T>>> {
        let regions = self.regions(point);
        let at = self.points[point];
        let mut parts = Vec::new();
        let mut border = None;
        // Whether a side of a surface there already is where the edges on both sides of the point become one.
        let mut is_joined = false;
        for region in &regions {
            let (ring, is_closed) = region.ring()?;
            // Joining may have moved corners a little out of the plane.
            let flat = limits.gap.max(limits.join).max(SMALLEST);
            if ring.iter().any(|corner| region.normal.dot(self.points[*corner] - at).abs() > flat) {
                return None;
            }
            if is_closed && regions.len() > 1 {
                return None;
            }
            if let (false, [first, .., last]) = (is_closed, &ring[..]) {
                let ends = [*first.min(last), *first.max(last)];
                if *border.get_or_insert(ends) != ends {
                    return None;
                }
                is_joined |= ring.len() == 2;
            }
            let filled = if ring.len() > 2 { fill(&self.points, &ring, region.normal)? } else { Vec::new() };
            let sides: HashSet<[usize; 2]> = edges(&ring).flat_map(|[a, b]| [[a, b], [b, a]]).collect();
            let is_taken = |edge| !sides.contains(&edge) && self.is_edge(edge, point);
            if filled.iter().any(|corners| edges(corners).any(is_taken)) {
                return None;
            }
            parts.extend(filled.into_iter().map(|corners| Part { corners, normal: region.normal, mark: region.mark }));
        }
        if let Some([a, b]) = border {
            let directions = [at - self.points[a], self.points[b] - at].map(Vector::unit);
            let [Some(there), Some(on)] = directions else { return None };
            if there.dot(on) <= limits.straightness || (!is_joined && self.is_edge([a, b], point)) {
                return None;
            }
        }
        (!regions.is_empty()).then_some(parts)
    }

    /// Whether a triangle that doesn't touch `beside` has this side.
    fn is_edge(&self, [a, b]: [usize; 2], beside: usize) -> bool {
        let faces = self.around[a].iter().filter_map(|face| self.faces[*face].as_ref());
        faces.filter(|face| !face.corners.contains(&beside)).any(|face| face.corners.contains(&b))
    }
}
