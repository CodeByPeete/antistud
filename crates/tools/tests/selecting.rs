//! Selects like the original program, and compares what is selected afterwards.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Document, Drawn, LineId, Placed, Point, ShapeKind, flatten};
use mesh::{Vector, VertexKey};
use oracle::Job;
use tools::{Growth, Kinds, Reach, Selecting, Selection};

/// Something that is selected: a line of the part itself, a shape of a file in it, or a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Thing {
    Line(usize),
    Inside(usize, u32),
    Point(VertexKey),
}

/// A part and what a job says about it.
struct Case {
    document: Document,
    shapes: Vec<Placed>,
    /// Numbers of lines that use a file with something in it.
    full: BTreeSet<usize>,
    selection: Selection,
    hidden: Selection,
    kinds: Kinds,
    growth: Growth,
    reach: Reach,
}

fn point(text: &str) -> Point {
    let numbers: Vec<Decimal> = text.split_whitespace().map(|word| word.parse().unwrap()).collect();
    Vector(numbers.try_into().unwrap())
}

impl Case {
    fn number(&self, line: LineId) -> usize {
        self.document.position(line).unwrap() + 1
    }

    fn name(&self, thing: &Thing) -> String {
        match thing {
            Thing::Line(number) => format!("line {number}"),
            Thing::Inside(number, place) => format!("inside {number} {place}"),
            Thing::Point(key) => {
                let mut points = self.shapes.iter().flat_map(|placed| placed.shape.points());
                match points.find(|point| VertexKey::new(**point) == *key) {
                    Some(Vector([x, y, z])) => format!("point {x} {y} {z}"),
                    None => "a point no shape has".to_owned(),
                }
            }
        }
    }

    /// Puts both programs' answers in the same form: files are given by all of their shapes, and points that come with
    /// a file selected as a whole, or are hidden, are left out. So is where an empty file begins, which is a point for
    /// the original.
    fn normal(&self, things: BTreeSet<Thing>) -> BTreeSet<Thing> {
        let drawn = |placed: &&Placed| placed.shape.kind() != ShapeKind::Vertex;
        let is_there =
            |placed: &Placed, number| placed.inside.is_some_and(|place| things.contains(&Thing::Inside(number, place)));
        let lines = self.document.lines().map(|line| Drawn::of(line.meaning()));
        let files = lines.enumerate().filter_map(|(at, drawn)| match drawn {
            Some(Drawn::Reference(file)) if !self.full.contains(&(at + 1)) => {
                Some(VertexKey::new(file.placement.offset))
            }
            _ => None,
        });
        let mut dropped: BTreeSet<_> = files.collect();
        for shapes in self.shapes.chunk_by(|a, b| a.line == b.line) {
            let number = self.number(shapes[0].line);
            let is_whole = shapes.iter().filter(drawn).all(|placed| is_there(placed, number));
            let gone = shapes.iter().filter(|placed| is_whole || self.hidden.holds(placed));
            dropped.extend(gone.flat_map(|placed| placed.shape.points()).map(|point| VertexKey::new(*point)));
        }
        let mut things = things;
        things.retain(|thing| match thing {
            Thing::Point(key) => !dropped.contains(key),
            Thing::Line(number) => !self.full.contains(number),
            Thing::Inside(..) => true,
        });
        things
    }

    fn ours(&self, selection: &Selection) -> BTreeSet<Thing> {
        let own = self.shapes.iter().filter(|placed| placed.inside.is_none());
        let vertices = own.filter(|placed| placed.shape.kind() == ShapeKind::Vertex).map(|placed| placed.line);
        let vertices: BTreeSet<LineId> = vertices.collect();
        let lines = selection.lines.difference(&vertices).map(|line| Thing::Line(self.number(*line)));
        let of_files = self.shapes.iter().filter(|placed| placed.shape.kind() != ShapeKind::Vertex);
        let of_files = of_files.filter(|placed| selection.holds(placed));
        let inside = of_files.filter_map(|placed| Some(Thing::Inside(self.number(placed.line), placed.inside?)));
        self.normal(lines.chain(inside).chain(selection.points.keys().map(|key| Thing::Point(*key))).collect())
    }

    fn theirs(&self, text: &str) -> BTreeSet<Thing> {
        let thing = |line: &str| {
            let (kind, rest) = line.split_once(' ')?;
            Some(match kind {
                "line" => Thing::Line(rest.parse().unwrap()),
                "inside" => {
                    let (line, place) = rest.split_once(' ').unwrap();
                    Thing::Inside(line.parse().unwrap(), place.parse().unwrap())
                }
                _ => Thing::Point(VertexKey::new(point(rest))),
            })
        };
        self.normal(text.lines().filter_map(thing).collect())
    }
}

/// Fails if `select` answers something else than the original in one of the jobs of `original`.
fn compare(original: &str, select: impl Fn(&Selecting<'_>, &Case) -> Selection) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs(original) {
        let document = job.part();
        oracle::add_neighbours(&mut library, &job);
        oracle::load(&mut library, &document);
        let case = case(&job, document, &library);
        let selecting = Selecting::new(&case.document, None, &library, &case.selection, &case.hidden);
        let (ours, theirs) = (case.ours(&select(&selecting, &case)), case.theirs(&job.result()));
        let only = |who: &str, a: &BTreeSet<Thing>, b| {
            a.difference(b).map(|thing| format!("only {who}: {}", case.name(thing))).collect::<Vec<_>>()
        };
        let found = job.unexpected([only("ours", &ours, &theirs), only("theirs", &theirs, &ours)].concat());
        if !found.is_empty() {
            let first = found.iter().take(8).map(String::as_str).collect::<Vec<_>>().join("\n  ");
            failed.push(format!("{}: {} differences of {}\n  {first}", job.name, found.len(), theirs.len()));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

fn case(job: &Job, document: Document, library: &ldraw::Library) -> Case {
    let shapes = flatten(&document, None, library).shapes;
    let from_files = shapes.iter().filter(|placed| placed.inside.is_some());
    let mut case = Case {
        full: from_files.filter_map(|placed| document.position(placed.line)).map(|position| position + 1).collect(),
        shapes,
        document,
        selection: Selection::default(),
        hidden: Selection::default(),
        kinds: Kinds::ALL,
        growth: Growth::default(),
        reach: Reach::Alike,
    };
    let line = |document: &Document, number: &str| document.line_at(number.parse::<usize>().unwrap() - 1).unwrap().id();
    let marked = |document: &Document, text: &str| {
        let mut selection = Selection::default();
        for word in text.split(',') {
            let (number, place) = word.split_once('#').unzip();
            let line = line(document, number.unwrap_or(word));
            let _ = match place {
                Some(place) => selection.inside.insert((line, place.parse().unwrap())),
                None => selection.lines.insert(line),
            };
        }
        selection
    };
    let (mut angle, growth) = (Decimal::ZERO, &mut case.growth);
    for (name, value) in &job.settings {
        let is_on = value == "true";
        match name.as_str() {
            "select" => {
                let marked = marked(&case.document, value);
                (case.selection.lines, case.selection.inside) = (marked.lines, marked.inside);
            }
            "points" => case.selection.points = tools::keyed(value.split(';').map(point)),
            "hide" => case.hidden = marked(&case.document, value),
            "vertices" => case.kinds.points = is_on,
            "lines" => case.kinds.lines = is_on,
            "triangles" => case.kinds.triangles = is_on,
            "quads" => case.kinds.quads = is_on,
            "condlines" => case.kinds.conditionals = is_on,
            "scope" => case.reach = [Reach::Alike, Reach::Connected, Reach::Touching][value.parse::<usize>().unwrap()],
            "colour" => growth.same_colour = is_on,
            "type" => growth.same_kind = is_on,
            "orientation" => growth.same_direction = is_on,
            "angle" => angle = value.parse().unwrap(),
            "distance" => growth.joins = is_on,
            "equalDistance" => growth.distance = value.parse().unwrap(),
            "hidden" => growth.hidden = is_on,
            "noSubfiles" => growth.without_subparts = is_on,
            "wholeSubfiles" => growth.whole_subparts = is_on,
            "edgeAdjacency" => growth.by_edges = is_on,
            "edgeStop" => growth.stops_at_edges = is_on,
            _ => unreachable!("{name}"),
        }
    }
    growth.angle = angle;
    case
}

/// proves: GEA-020 GEA-021
#[test]
#[ignore = "needs oracle/setup"]
fn everything() {
    compare("select-all", |part, case| part.all(case.kinds, true));
    compare("select-shown", |part, case| part.all(case.kinds, false));
}

/// proves: GEA-023
#[test]
#[ignore = "needs oracle/setup"]
fn the_rest() {
    compare("select-inverse", |part, case| part.inverse(case.kinds));
}

/// proves: GEA-024 GEA-025
#[test]
#[ignore = "needs oracle/setup"]
fn same_colours() {
    compare("select-colours", |part, case| part.same_colours(case.kinds, true));
    compare("select-shown-colours", |part, case| part.same_colours(case.kinds, false));
}

/// proves: GEA-039
#[test]
#[ignore = "needs oracle/setup"]
fn points_without_shapes() {
    compare("select-isolated", |part, _| part.isolated());
}

/// proves: GEA-026 GEA-027 GEA-028 GEA-029 GEA-030 GEA-031 GEA-032 GEA-033 GEA-034 GEA-035 GEA-036 GEA-037
#[test]
#[ignore = "needs oracle/setup"]
fn what_belongs_together() {
    compare("select-grown", |part, case| part.grown(case.reach, case.kinds, &case.growth));
}

fn grown(text: &str, start: usize, reach: Reach, growth: &Growth) -> Vec<usize> {
    let document = Document::read(text.as_bytes());
    let mut selection = Selection::default();
    selection.lines.extend(document.line_at(start).map(|line| line.id()));
    let library = ldraw::Library::default();
    let part = Selecting::new(&document, None, &library, &selection, &Selection::default());
    let result = part.grown(reach, Kinds::ALL, growth);
    result.lines.iter().filter_map(|line| document.position(*line)).collect()
}

/// The original takes everything then.
#[test]
fn without_a_surface_there_is_no_direction() {
    let growth = Growth { same_direction: true, ..Growth::default() };
    let none = grown("3 1 0 0 0 1 0 0 0 1 0\n2 1 0 0 0 1 0 0", 1, Reach::Alike, &growth);
    assert_eq!(none, Vec::<usize>::new());
}

/// The original never takes surfaces with four corners, and goes on to others in an order that is left to chance.
#[test]
fn a_direction_leads_over_surfaces_with_four_corners() {
    let growth = Growth { same_direction: true, angle: Decimal::new(10, 0), ..Growth::default() };
    let text = "4 1 0 0 0 1 0 0 1 1 0 0 1 0\n4 1 1 0 0 2 0 0 2 1 0 1 1 0\n4 1 2 0 0 3 0 0 3 1 0 2 1 0\n4 1 3 0 0 3 0 9 3 1 9 3 1 0";
    assert_eq!(grown(text, 0, Reach::Touching, &growth), [0, 1]);
    assert_eq!(grown(text, 0, Reach::Connected, &growth), [0, 1, 2]);
}
