use std::collections::{BTreeMap, BTreeSet};

use ldraw::{
    Change, Colour, Document, Drawn, Edit, FileKey, Found, Library, LineId, Placed, Point, Shape, ShapeKind, flatten,
};
use mesh::crossing::{crossing, meeting_points, piercing, triangles};
use mesh::{Bounds, BoxTree, Vector, VertexKey};

use crate::settings::{choice, settings};
use crate::sound::{rounded_point, sound};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Scope, Selection, keyed};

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
        let files = files_of(input.document, input.file, input.library);
        let faces = shapes.iter().zip(files);
        let faces = faces.filter(|(placed, _)| placed.shape.kind().is_face() && input.is_in(self.scope, placed));
        let faces: Vec<Face<'_>> = faces.map(|(placed, file)| Face { points: placed.shape.points(), file }).collect();
        if faces.is_empty() && self.scope == Scope::Selection {
            return Err(Refusal::NeedsSelection("surfaces".into()));
        }
        let lines = united(&lines_between(&faces, input.progress));
        let lines = lines.into_iter().map(|ends| Shape::line(Colour::EDGE, ends.map(|end| rounded_point(end, PLACES))));
        Ok(added(input, lines.filter_map(sound), ["edge", "edges"]))
    }
}

/// An answer that adds these shapes and selects nothing.
fn added(input: &Input<'_>, shapes: impl Iterator<Item = Shape>, [one, several]: [&'static str; 2]) -> Output {
    let texts: Vec<String> = shapes.map(|shape| shape.to_string()).collect();
    let counts = vec![Count::new(texts.len(), one, several)];
    let changes = if texts.is_empty() { vec![] } else { vec![Change::Insert(input.place, texts)] };
    Output { edit: Edit { changes }, select: Select::These(Selection::default()), counts, ..Output::default() }
}

/// The box around exact points.
pub(crate) fn bounds(points: &[Point]) -> Bounds {
    Bounds::of(points.iter().map(|point| point.real()))
}

/// For every shape of a flattened part a number for the use of a file that it stands in; 0 for the part itself.
fn files_of(document: &Document, file: Option<&FileKey>, library: &Library) -> Vec<usize> {
    let references = document.lines().filter_map(|line| match Drawn::of(line.meaning()) {
        Some(Drawn::Reference(reference)) => Some((line.id(), &reference.name)),
        _ => None,
    });
    let mut below: BTreeMap<LineId, Vec<usize>> = BTreeMap::new();
    let mut last = 0;
    for (line, name) in references {
        if let Found::Here(file, definition) = library.find(name) {
            let files = files_of(definition.document(), Some(&file), library);
            let first = last + 1;
            last = files.iter().map(|file| first + file).max().unwrap_or(last);
            below.insert(line, files.into_iter().map(|file| first + file).collect());
        }
    }
    let shapes = flatten(document, file, library).shapes.into_iter();
    let number = |placed: Placed| Some(*below.get(&placed.line)?.get(placed.inside? as usize)?);
    shapes.map(|placed| number(placed).unwrap_or(0)).collect()
}

/// A surface and the number of the file it stands in.
struct Face<'a> {
    points: &'a [Point],
    file: usize,
}

/// All lines where two of the surfaces go through each other. Surfaces that share an edge don't count, and neither do
/// two surfaces of the same used file, which is right as it is.
fn lines_between(faces: &[Face<'_>], progress: &dyn Fn(f32)) -> Vec<[Point; 2]> {
    let points: Vec<&[Point]> = faces.iter().map(|face| face.points).collect();
    let mut lines = Vec::new();
    for_neighbours(&points, progress, |at, other| {
        let (face, other) = (&faces[at], &faces[other]);
        if face.file == 0 || face.file != other.file {
            lines.extend(meeting_lines(face.points, other.points));
        }
    });
    lines
}

/// Does something with every two surfaces whose boxes touch and that don't share an edge.
pub(crate) fn for_neighbours(faces: &[&[Point]], progress: &dyn Fn(f32), mut each: impl FnMut(usize, usize)) {
    let boxes: Vec<Bounds> = faces.iter().map(|face| bounds(face).grown(TOUCHING)).collect();
    let keys = |face: &&[Point]| face.iter().map(|point| VertexKey::new(*point)).collect::<BTreeSet<_>>();
    let keys: Vec<_> = faces.iter().map(keys).collect();
    let tree = BoxTree::new(&boxes);
    for at in 0..faces.len() {
        progress(at as f32 / faces.len() as f32);
        for other in tree.touching(&boxes[at]).into_iter().filter(|other| *other > at) {
            if keys[at].intersection(&keys[other]).count() != 2 {
                each(at, other);
            }
        }
    }
}

/// The line where two surfaces go through each other; several if one of them is bent.
fn meeting_lines(face: &[Point], other: &[Point]) -> Vec<[Point; 2]> {
    let points = meeting_points(face, other);
    let Some(ends) = farthest(&points, SHORT) else { return vec![] };
    let line = Line::new(ends);
    if points.iter().all(|point| line.distance(point.real()) < SHORT) {
        return vec![ends];
    }
    let halves = triangles(face).flat_map(|half| triangles(other).map(move |other| (half, other)));
    halves.filter_map(|(half, other)| farthest(&meeting_points(&half, &other), SHORT)).collect()
}

/// The two points that are farthest apart. Nothing if that is not more than `least`.
pub(crate) fn farthest(points: &[Point], least: f64) -> Option<[Point; 2]> {
    let pairs = points.iter().enumerate().flat_map(|(at, a)| points[at + 1..].iter().map(move |b| [*a, *b]));
    let pairs = pairs.map(|pair| (length(pair), pair)).filter(|(length, _)| *length > least);
    pairs.max_by(|(a, _), (b, _)| a.total_cmp(b)).map(|(_, pair)| pair)
}

fn length([a, b]: [Point; 2]) -> f64 {
    (b - a).real().length()
}

/// A line between two points, to measure along it.
struct Line {
    start: Vector,
    direction: Vector,
    length: f64,
}

impl Line {
    fn new(ends: [Point; 2]) -> Self {
        let [start, end] = ends.map(Vector::real);
        Self { start, direction: (end - start).unit().unwrap_or(Vector::ZERO), length: (end - start).length() }
    }

    /// How far a point is along the line, from its start.
    fn along(&self, point: Vector) -> f64 {
        (point - self.start).dot(self.direction)
    }

    /// How far away a point is from the line, if that went on forever.
    fn distance(&self, point: Vector) -> f64 {
        (point - self.start).cross(self.direction).length()
    }

    /// Whether both lie on one line and touch.
    fn continues(&self, other: &Self) -> bool {
        let ends = [other.start, other.start + other.direction * other.length];
        let [from, to] = ends.map(|end| self.along(end));
        self.direction.cross(other.direction).length() < PARALLEL
            && ends.iter().all(|end| self.distance(*end) < TOUCHING)
            && from.min(to) < self.length + TOUCHING
            && from.max(to) > -TOUCHING
    }
}

/// Makes one line of all that lie on each other or continue each other.
fn united(lines: &[[Point; 2]]) -> Vec<[Point; 2]> {
    let boxes: Vec<Bounds> = lines.iter().map(|ends| bounds(ends).grown(TOUCHING)).collect();
    let tree = BoxTree::new(&boxes);
    let measured: Vec<Line> = lines.iter().map(|ends| Line::new(*ends)).collect();
    let mut is_done = vec![false; lines.len()];
    let mut result = Vec::new();
    for first in 0..lines.len() {
        if std::mem::replace(&mut is_done[first], true) {
            continue;
        }
        let mut together = vec![first];
        let mut at = 0;
        while let Some(line) = together.get(at).copied() {
            for other in tree.touching(&boxes[line]) {
                if !is_done[other] && measured[line].continues(&measured[other]) {
                    is_done[other] = true;
                    together.push(other);
                }
            }
            at += 1;
        }
        let along = |point: &Point| measured[first].along(point.real());
        let ends = || together.iter().flat_map(|line| lines[*line]);
        let start = ends().min_by(|a, b| along(a).total_cmp(&along(b)));
        let end = ends().max_by(|a, b| along(a).total_cmp(&along(b)));
        result.extend(start.zip(end).map(|(start, end)| [start, end]));
    }
    result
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
        let lines: Vec<[Point; 2]> = selected_or_all(input, &shapes, |kind| kind == ShapeKind::Line)
            .filter_map(|points| <[Point; 2]>::try_from(points).ok())
            .collect();
        let keys: Vec<_> = lines.iter().map(|ends| ends.map(VertexKey::new)).collect();
        let mut found = Vec::new();
        match self.with {
            Meeting::Lines => {
                for (at, line) in lines.iter().enumerate() {
                    (input.progress)(at as f32 / lines.len() as f32);
                    let others = lines.iter().zip(&keys).skip(at + 1);
                    for (other, _) in others.filter(|(_, other)| all_differ(keys[at].iter().chain(*other))) {
                        found.extend(match self.on {
                            Reference::First => crossing(*other, *line),
                            Reference::Last => crossing(*line, *other),
                        });
                    }
                }
            }
            Meeting::Surfaces => {
                let faces = selected_or_all(input, &shapes, ShapeKind::is_face).flat_map(triangles);
                let faces: Vec<[Point; 3]> = faces.collect();
                let boxes: Vec<Bounds> = faces.iter().map(|face| bounds(face).grown(TOUCHING)).collect();
                let tree = BoxTree::new(&boxes);
                for (line, ends) in lines.into_iter().zip(keys) {
                    let near = tree.touching(&bounds(&line)).into_iter().map(|at| faces[at]);
                    let near = near.filter(|face| all_differ(ends.iter().chain(&face.map(VertexKey::new))));
                    found.extend(near.filter_map(|face| piercing(line, face)));
                }
            }
        }
        let points = keyed(found.into_iter().map(|point| point.map(|value| value.round_places(PLACES))));
        let points = points.values().filter_map(|point| Shape::new(ShapeKind::Vertex, Colour::MAIN, &[*point]));
        Ok(added(input, points, ["point", "points"]))
    }
}

/// The points of all selected shapes of some kinds; of all such shapes if none is selected.
fn selected_or_all<'a>(
    input: &Input<'_>,
    shapes: &'a [Placed],
    wanted: impl Fn(ShapeKind) -> bool + Copy,
) -> impl Iterator<Item = &'a [Point]> {
    let shapes = || shapes.iter().filter(move |placed| wanted(placed.shape.kind()));
    let selected: Vec<&Placed> = shapes().filter(|placed| input.is_in(Scope::Selection, placed)).collect();
    let chosen = if selected.is_empty() { shapes().collect() } else { selected };
    chosen.into_iter().map(|placed| placed.shape.points())
}

/// Whether no two of all these points are the same.
fn all_differ<'a>(points: impl Iterator<Item = &'a VertexKey> + Clone) -> bool {
    points.clone().enumerate().all(|(at, point)| points.clone().skip(at + 1).all(|other| other != point))
}
