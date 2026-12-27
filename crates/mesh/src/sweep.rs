use crate::{Matrix, Vector};

/// Ends of a path that are at most this far apart, along all axes together, belong together.
const JOINED: f64 = 0.1;
/// Lengths below this are none.
const TINY: f64 = 1e-6;
/// Corners of a surface closer than this are the same.
const SAME_CORNER: f64 = 1e-3;
/// Up to this angle in degrees between its halves a surface with four corners stays whole.
const BENT: f64 = 0.95;
/// Nothing is made if it would have more surfaces than this.
const MOST_FACES: f64 = 200_000.0;

/// A line from one point to another.
pub type Segment = [Vector; 2];

/// A shape made of lines, in the coordinates of the line that gives its place, size and direction: that one goes from
/// the first path straight to the second.
#[derive(Clone, Copy, Debug)]
pub struct Profile<'a> {
    /// The lines of the shape.
    pub segments: &'a [Segment],
    /// The line that gives its place.
    pub direction: Segment,
}

/// How a shape is led along two paths. Its place and size follow the first path, its turning the second one.
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    /// Longer pieces of a path are divided.
    pub longest: f64,
    /// How often the first shape changes into the second or back on the way.
    pub changes: u32,
    /// How abrupt a change is: 1 is even, larger numbers make an S.
    pub curve: f64,
    /// Where the middle of a change is, from 0 to 1.
    pub centre: f64,
    /// Where the path bends by more than this angle in degrees, there are edges across it.
    pub crease: f64,
    /// By how many degrees the shape is turned from the start to the end.
    pub turn: f64,
    /// Whether the shape is widened in bends, so that what is between them keeps its width.
    pub widened: bool,
    /// Whether fronts and backs are swapped.
    pub inverted: bool,
}

/// What a shape leaves behind on its way.
#[derive(Clone, Debug, Default)]
pub struct Swept {
    /// Surfaces with three or four corners.
    pub faces: Vec<Vec<Vector>>,
    /// Edges across the path and along it.
    pub edges: Vec<Segment>,
}

/// Where the shape is at one point of the paths.
struct Frame {
    matrix: Matrix,
    origin: Vector,
    /// How much the paths bend here, in degrees.
    angle: f64,
}

impl Sweep {
    /// Leads a shape along two paths while it changes into another one. The lines of a path may be in any order and
    /// direction. `ridges` names points of the shape that leave an edge along the path: each by its line and which end
    /// of that it is.
    ///
    /// Nothing if the paths or the shapes don't have equally many lines, a direction has no length, or there would be
    /// too many surfaces.
    pub fn along(&self, paths: [&[Segment]; 2], shapes: [Profile<'_>; 2], ridges: &[(usize, usize)]) -> Option<Swept> {
        let (first, _) = chained(paths[0]);
        let (second, is_circle) = chained(paths[1]);
        let [from, to] = [self.normal(&shapes[0])?, self.normal(&shapes[1])?];
        if first.len() != second.len() || from.len() != to.len() {
            return None;
        }
        let mut pairs = self.divided(first.into_iter().zip(second).collect(), from.len())?;
        let count = pairs.len();
        let (start, end) = (*pairs.first()?, *pairs.last()?);
        // The way back from the end tells how the shape stands there.
        pairs.push([end[0], end[1]].map(|[a, b]| [b, a]));

        let mut result = Swept::default();
        let place = |frame: &Frame, step: usize| -> Vec<Segment> {
            let part = self.change(step, count);
            let (sin, cos) = (self.turn.to_radians() * step as f64 / count as f64).sin_cos();
            let turned =
                |point: Vector| Vector([point[0] * cos - point[1] * sin, point[0] * sin + point[1] * cos, point[2]]);
            let point = |(a, b): (Vector, Vector)| frame.matrix * turned(a.toward(b, part)) + frame.origin;
            from.iter().zip(&to).map(|(a, b)| [point((a[0], b[0])), point((a[1], b[1]))]).collect()
        };
        let mut frame = self.frame(pairs[if is_circle { count - 1 } else { 0 }], start, start[0][0], 1.0);
        let mut here = place(&frame, 0);
        for step in 1..=count {
            if frame.angle > self.crease {
                result.edges.extend(&here);
            }
            let origin = pairs[step][0][0];
            frame = match (step == count, is_circle) {
                (false, _) => self.frame(pairs[step - 1], pairs[step], origin, 1.0),
                (true, true) => self.frame(pairs[step - 1], start, origin, 1.0),
                (true, false) => self.frame(pairs[step], pairs[step], origin, -1.0),
            };
            let next = place(&frame, step);
            result
                .edges
                .extend(ridges.iter().filter_map(|(at, end)| Some([here.get(*at)?[*end], next.get(*at)?[*end]])));
            result.faces.extend(here.iter().zip(&next).flat_map(|(a, b)| surface(*a, *b)));
            here = next;
        }
        if frame.angle > self.crease {
            result.edges.extend(&here);
        }
        Some(result)
    }

    /// The lines of a shape, seen from its direction: that goes from the origin to -1 on the y axis.
    fn normal(&self, shape: &Profile<'_>) -> Option<Vec<Segment>> {
        let [origin, end] = shape.direction;
        let way = end - origin;
        let size = 1.0 / Some(way.length()).filter(|length| *length > 0.0)?;
        let (sin, cos) = (-way[0]).atan2(-way[1]).sin_cos();
        let side = if self.inverted { -1.0 } else { 1.0 };
        let point = |point: Vector| {
            let [x, y, z] = ((point - origin) * size).0;
            Vector([side * (x * cos - y * sin), x * sin + y * cos, z])
        };
        Some(shape.segments.iter().map(|segment| segment.map(point)).collect())
    }

    /// Cuts lines that are too long on either path, on both alike.
    fn divided(&self, pairs: Vec<(Segment, Segment)>, sides: usize) -> Option<Vec<[Segment; 2]>> {
        let pieces =
            |[a, b]: Segment| if self.longest > 0.0 { ((b - a).length() / self.longest).floor() + 1.0 } else { 1.0 };
        let counts: Vec<f64> = pairs.iter().map(|(a, b)| pieces(*a).max(pieces(*b))).collect();
        if counts.iter().sum::<f64>() * sides as f64 > MOST_FACES {
            return None;
        }
        let cut = |((a, b), count): ((Segment, Segment), f64)| {
            let piece = move |[from, to]: Segment, at: usize| {
                let step = (to - from) * (1.0 / count);
                let start = from + step * at as f64;
                [start, start + step]
            };
            (0..count as usize).map(move |at| [piece(a, at), piece(b, at)])
        };
        Some(pairs.into_iter().zip(counts).flat_map(cut).collect())
    }

    /// How much of the second shape there is after some of so many steps, from 0 to 1.
    fn change(&self, step: usize, count: usize) -> f64 {
        let way = (step as f64 * f64::from(self.changes)) % (2 * count) as f64 / count as f64;
        let way = if way > 1.0 { 2.0 - way } else { way };
        if self.curve == 1.0 || self.curve.abs() < TINY {
            return way;
        }
        let at = |way: f64| 1.0 / (1.0 + (-self.curve * (way - self.centre)).exp());
        (at(way) - at(0.0)) / (at(1.0) - at(0.0))
    }

    /// How the shape stands between two pieces of the paths. `side` is -1 if they were followed backwards.
    fn frame(&self, before: [Segment; 2], after: [Segment; 2], origin: Vector, side: f64) -> Frame {
        let (old, new) = (upright(before), upright(after));
        let normal = unit_or_zero(new + old);
        let cosine = normal.dot(old).min(1.0);
        let across = after[0][0] - after[1][0];
        let size = across.length();
        if size < TINY {
            return Frame { matrix: Matrix([Vector::ZERO; 3]), origin, angle: 2.0 * cosine.acos().to_degrees() };
        }
        let widening = if self.widened && cosine > TINY { size / cosine } else { size };
        let columns = [normal * (side * widening), across, normal.cross(across) * side];
        Frame { matrix: Matrix::from_columns(columns), origin, angle: 2.0 * cosine.acos().to_degrees() }
    }
}

fn unit_or_zero(vector: Vector) -> Vector {
    if vector.length() > TINY { vector.unit().unwrap_or(Vector::ZERO) } else { Vector::ZERO }
}

/// The direction at right angles to what is between two pieces of the paths.
fn upright([[a, b], [c, d]]: [Segment; 2]) -> Vector {
    unit_or_zero(unit_or_zero((d - a).cross(b - a)) + unit_or_zero((d - c).cross(a - c)))
}

/// The lines of a path one behind the other, each from where the one before it ended, and whether they come back to
/// where they started. A circle starts with its first line.
fn chained(lines: &[Segment]) -> (Vec<Segment>, bool) {
    // For both ends of every line the end of another one that belongs to it.
    let near = |at: usize, end: usize| {
        let distance = |other: usize, side: usize| {
            (lines[at][end] - lines[other][side]).0.iter().map(|value| value.abs()).sum::<f64>()
        };
        let others = (0..lines.len()).filter(|other| *other != at).flat_map(|other| [(other, 0), (other, 1)]);
        let nearest = others.map(|(other, side)| (distance(other, side), (other, side)));
        let (distance, next) = nearest.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (distance <= JOINED).then_some(next)
    };
    let mut next: Vec<[Option<(usize, usize)>; 2]> = (0..lines.len()).map(|at| [near(at, 0), near(at, 1)]).collect();
    let is_circle = next.iter().flatten().all(Option::is_some);
    if let Some((line, end)) = next.first().and_then(|ends| ends[0]).filter(|_| is_circle) {
        next[line][end] = None;
        next[0][0] = None;
    }
    let mut is_used = vec![false; lines.len()];
    let mut path = Vec::with_capacity(lines.len());
    let free =
        (0..lines.len()).flat_map(|line| [(line, 0), (line, 1)]).filter(|(line, end)| next[*line][*end].is_none());
    // Last what is left of further circles.
    for start in free.chain((0..lines.len()).map(|line| (line, 0))) {
        let mut at = Some(start);
        while let Some((line, end)) = at.filter(|(line, _)| !std::mem::replace(&mut is_used[*line], true)) {
            path.push([lines[line][end], lines[line][1 - end]]);
            at = next[line][1 - end];
        }
    }
    (path, is_circle)
}

/// What a line covers on its way from one place to the next.
fn surface([a, b]: Segment, [c, d]: Segment) -> Vec<Vec<Vector>> {
    let is_same = |a: Vector, b: Vector| (a - b).length() < SAME_CORNER;
    match [is_same(a, b), is_same(c, d), is_same(a, c), is_same(b, d)] {
        [false, false, false, false] => {
            let halves = [(c - a).cross(d - a), (d - a).cross(b - a)].map(Vector::unit);
            let is_flat =
                matches!(halves, [Some(one), Some(other)] if one.cross(other).length() < BENT.to_radians().sin());
            if is_flat { vec![vec![a, b, d, c]] } else { vec![vec![a, d, c], vec![a, b, d]] }
        }
        [true, false, false, false] => vec![vec![a, d, c]],
        [false, true, false, false] | [false, false, false, true] => vec![vec![a, b, c]],
        [false, false, true, false] => vec![vec![a, b, d]],
        _ => vec![],
    }
}
