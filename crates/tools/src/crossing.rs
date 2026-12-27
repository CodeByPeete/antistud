use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{Audience, Colour, DEEPEST, Document, Drawn, Found, Library, Outline, Placed, Point, Shape, ShapeKind};
use mesh::crossing::{crossing, meeting_points, piercing, triangles};
use mesh::{BoxTree, Vector, VertexKey};

use crate::groups::groups;
use crate::settings::{choice, settings};
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section};
use crate::{Scope, keyed};

/// Points closer than this are the same end of a line, and shorter lines are left out.
const SHORT: f64 = 0.01;
/// Lines that are this close to each other touch.
const TOUCHING: f64 = 0.001;
/// Lines whose directions differ by less than this go the same way.
const PARALLEL: f64 = 1e-5;
/// Places of new coordinates.
const PLACES: i32 = 6;

settings! {
    /// Adds edges where surfaces go through each other.
    pub struct CrossingEdges {
        /// Which surfaces count.
        scope: Scope = Scope::Selection, "Work on", Scope::KIND, "";
    }
}

impl Operation for CrossingEdges {
    const ID: &'static str = "crossing-edges";
    const TITLE: &'static str = "Edges where parts cross";
    const SECTION: Section = Section::Edges;
    const FORMERLY: &'static [&'static str] = &["Isecalc"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let mut files = Vec::new();
        let mut path = input.file.iter().map(|file| file.path.clone()).collect();
        files_of(input.document, &Outline::new(input.document), input.library, None, &mut path, &mut files);
        let faces = shapes.iter().filter(|placed| placed.shape.kind().is_face()).zip(files);
        let faces = faces.filter(|(placed, _)| input.is_in(self.scope, placed));
        let (faces, files): (Vec<&[Point]>, Vec<_>) = faces.map(|(placed, file)| (placed.shape.points(), file)).unzip();
        if faces.is_empty() && self.scope == Scope::Selection {
            return Err(Refusal::NeedsSelection("surfaces".into()));
        }
        // What a used file does within itself is right as it is.
        let pairs = neighbours(&faces, input.progress).filter(|(a, b)| files[*a].is_none() || files[*a] != files[*b]);
        let lines: Vec<[Point; 2]> = pairs.flat_map(|(a, b)| meeting_lines(faces[a], faces[b])).collect();
        let lines = united(&lines).into_iter().filter_map(|ends| finished(Shape::line(Colour::EDGE, ends)));
        let lines: Vec<Shape> = lines.collect();
        let counts = vec![Count::new(lines.len(), "edge", "edges")];
        Ok(Output { counts, ..Output::replacing([], input.place, &lines) })
    }
}

/// A new shape as it may stand in a part, if anything is left of it.
pub(crate) fn finished(shape: Shape) -> Option<Shape> {
    sound(shape.map(|point| rounded_point(point, PLACES)))
}

/// Which use of a file a surface comes with: how many surfaces there were before it, and how deep it is. Nothing for
/// surfaces of the part itself.
type Use = Option<(usize, usize)>;

/// Tells for every surface, in the order of [`flatten`](ldraw::flatten), which use of a file it comes with.
fn files_of(
    document: &Document,
    outline: &Outline,
    library: &Library,
    own: Use,
    path: &mut Vec<Arc<str>>,
    files: &mut Vec<Use>,
) {
    for item in outline.items.iter().filter(|item| item.audience != Audience::WithTextures) {
        match document.line_at(item.position).and_then(|line| Drawn::of(line.meaning())) {
            Some(Drawn::Shape(shape)) if shape.kind().is_face() => files.push(own),
            Some(Drawn::Reference(reference)) if path.len() < DEEPEST => {
                if let Found::Here(file, definition) = library.find(&reference.name)
                    && !path.contains(&file.path)
                {
                    let own = Some((files.len(), path.len()));
                    path.push(file.path);
                    files_of(definition.document(), definition.outline(), library, own, path, files);
                    path.pop();
                }
            }
            _ => {}
        }
    }
}

/// Every two surfaces that may meet and don't share an edge.
pub(crate) fn neighbours(faces: &[&[Point]], progress: &dyn Fn(f32)) -> impl Iterator<Item = (usize, usize)> {
    let keys = |face: &&[Point]| face.iter().map(|point| VertexKey::new(*point)).collect::<BTreeSet<_>>();
    let keys: Vec<_> = faces.iter().map(keys).collect();
    let tree = BoxTree::new(faces, 2.0 * TOUCHING);
    let pairs = faces.iter().enumerate().flat_map(move |(at, face)| {
        progress(at as f32 / faces.len() as f32);
        tree.near(face).into_iter().filter(move |other| *other > at).map(move |other| (at, other))
    });
    pairs.filter(move |(a, b)| keys[*a].intersection(&keys[*b]).count() != 2)
}

/// The line where two surfaces go through each other; several if one of them is bent.
fn meeting_lines(face: &[Point], other: &[Point]) -> Vec<[Point; 2]> {
    let points = meeting_points(face, other);
    let Some(ends) = farthest(&points, SHORT) else { return vec![] };
    if points.iter().all(|point| along(ends.map(Vector::real), point.real())[1] < SHORT) {
        return vec![ends];
    }
    let halves = triangles(face).flat_map(|half| triangles(other).map(move |other| (half, other)));
    halves.filter_map(|(half, other)| farthest(&meeting_points(&half, &other), SHORT)).collect()
}

/// The two points that are farthest apart. Nothing if that is not more than `least`.
pub(crate) fn farthest(points: &[Point], least: f64) -> Option<[Point; 2]> {
    let pairs = points.iter().enumerate().flat_map(|(at, a)| points[at + 1..].iter().map(move |b| [*a, *b]));
    let pairs = pairs.map(|[a, b]| ((b - a).real().length(), [a, b])).filter(|(length, _)| *length > least);
    pairs.max_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, pair)| pair)
}

/// How far a point is along a line from its start, and how far beside it if the line went on forever.
fn along([start, end]: [Vector; 2], point: Vector) -> [f64; 2] {
    let (way, to_point) = ((end - start).unit().unwrap_or(Vector::ZERO), point - start);
    [to_point.dot(way), to_point.cross(way).length()]
}

/// Whether two lines lie on one straight line and touch.
fn continues([start, end]: [Vector; 2], other: [Vector; 2]) -> bool {
    let [way, direction] = [[start, end], other].map(|[a, b]| (b - a).unit().unwrap_or(Vector::ZERO));
    let [[from, aside], [to, off]] = other.map(|point| along([start, end], point));
    way.cross(direction).length() < PARALLEL
        && aside.max(off) < TOUCHING
        && from.min(to) < (end - start).length() + TOUCHING
        && from.max(to) > -TOUCHING
}

/// Makes one line of all that lie on each other or continue each other.
fn united(lines: &[[Point; 2]]) -> Vec<[Point; 2]> {
    let tree = BoxTree::new(lines, 2.0 * TOUCHING);
    let seen: Vec<[Vector; 2]> = lines.iter().map(|ends| ends.map(Vector::real)).collect();
    let touching = |line: usize| {
        let near = tree.near(&seen[line]).into_iter();
        near.filter(|other| continues(seen[line], seen[*other])).collect::<Vec<_>>()
    };
    let united = groups(lines.len(), touching).into_iter().filter_map(|group| {
        let place = |point: &Point| along(seen[group[0]], point.real())[0];
        let ends = || group.iter().flat_map(|line| lines[*line]);
        let start = ends().min_by(|a, b| place(a).total_cmp(&place(b)))?;
        Some([start, ends().max_by(|a, b| place(a).total_cmp(&place(b)))?])
    });
    united.collect()
}

choice! {
    /// What lines meet.
    pub enum Meeting {
        /// Other lines.
        Lines = "lines", "Other lines";
        /// Surfaces.
        Surfaces = "surfaces", "Surfaces";
    }
}

choice! {
    /// One of two lines.
    pub enum Reference {
        /// The one that comes first in the part.
        First = "first", "The first line";
        /// The one that comes last in the part.
        Last = "last", "The last line";
    }
}

settings! {
    /// Adds points where lines cross each other or go through surfaces.
    pub struct CrossingPoints {
        /// What the lines meet.
        with: Meeting = Meeting::Lines, "Lines cross", Meeting::KIND,
            "Selected ones, or all of them if none are selected.";
        /// On which line a point is if both only pass each other.
        on: Reference = Reference::Last, "Points are on", Reference::KIND,
            "Two lines may pass each other without touching.", when "with" = ["lines"];
    }
}

impl Operation for CrossingPoints {
    const ID: &'static str = "crossing-points";
    const TITLE: &'static str = "Points where lines cross";
    const SECTION: Section = Section::Edges;
    const FORMERLY: &'static [&'static str] =
        &["Intersection points between lines", "Intersection points with surfaces"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let shapes = input.flattened().shapes;
        let lines = selected_or_all(input, &shapes, |kind| kind == ShapeKind::Line);
        let lines: Vec<[Point; 2]> = lines.filter_map(|ends| ends.try_into().ok()).collect();
        let keys: Vec<_> = lines.iter().map(|ends| ends.map(VertexKey::new)).collect();
        let faces = selected_or_all(input, &shapes, ShapeKind::is_face).flat_map(triangles);
        let faces: Vec<[Point; 3]> = if self.with == Meeting::Surfaces { faces.collect() } else { vec![] };
        let tree = BoxTree::new(&faces, TOUCHING);
        let mut found = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            (input.progress)(at as f32 / lines.len() as f32);
            if self.with == Meeting::Surfaces {
                let near = tree.near(line).into_iter().map(|face| faces[face]);
                let near = near.filter(|face| all_differ(&[&keys[at][..], &face.map(VertexKey::new)].concat()));
                found.extend(near.filter_map(|face| piercing(*line, face)));
                continue;
            }
            let others = (at + 1..lines.len()).filter(|other| all_differ(&[keys[at], keys[*other]].concat()));
            found.extend(others.filter_map(|other| match self.on {
                Reference::First => crossing(lines[other], *line),
                Reference::Last => crossing(*line, lines[other]),
            }));
        }
        let points = keyed(found.into_iter().map(|point| point.map(|value| value.round_places(PLACES))));
        let points = points.values().filter_map(|point| Shape::new(ShapeKind::Vertex, Colour::MAIN, &[*point]));
        let points: Vec<Shape> = points.collect();
        let counts = vec![Count::new(points.len(), "point", "points")];
        Ok(Output { counts, ..Output::replacing([], input.place, &points) })
    }
}

/// The points of all selected shapes of some kinds; of all such shapes if none is selected.
fn selected_or_all<'a>(
    input: &Input<'_>,
    shapes: &'a [Placed],
    is_wanted: impl Fn(ShapeKind) -> bool,
) -> impl Iterator<Item = &'a [Point]> {
    let all = shapes.iter().filter(|placed| is_wanted(placed.shape.kind()));
    let (selected, others): (Vec<_>, Vec<_>) = all.partition(|placed| input.is_in(Scope::Selection, placed));
    let chosen = if selected.is_empty() { others } else { selected };
    chosen.into_iter().map(|placed| placed.shape.points())
}

/// Whether no two of these points are the same.
fn all_differ(points: &[VertexKey]) -> bool {
    points.iter().enumerate().all(|(at, point)| !points[at + 1..].contains(point))
}
