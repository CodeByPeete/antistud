//! Tools that cut and find where things meet, compared with the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use ldraw::{Colour, Document, Meaning, ShapeKind, flatten};
use mesh::crossing::{crossing, inner_point, pierces, triangles};
use mesh::{Vector, VertexKey};

type Line = [Vector; 2];

fn lines(text: &str) -> Vec<Line> {
    let document = Document::parse(text);
    let shape = |line: &std::sync::Arc<ldraw::Line>| match line.meaning() {
        Meaning::Shape(shape) if shape.kind() == ShapeKind::Line => {
            Some([shape.points()[0].real(), shape.points()[1].real()])
        }
        _ => None,
    };
    document.lines().filter_map(shape).collect()
}

/// The parts of a line, from 0 to 1, that no other line covers.
fn uncovered(line: &Line, others: &[Line]) -> f64 {
    let [from, to] = *line;
    let length = (to - from).length();
    let way = (to - from).unit().unwrap();
    let mut covered = Vec::new();
    for other in others {
        if other.iter().all(|end| (*end - from).cross(way).length() < 0.002) {
            let [a, b] = other.map(|end| (end - from).dot(way));
            covered.push((a.min(b), a.max(b)));
        }
    }
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end = 0.0_f64;
    let mut open = 0.0;
    for (from, to) in covered {
        open += (from.min(length) - end).max(0.0);
        end = end.max(to.min(length));
    }
    open + (length - end).max(0.0)
}

/// The original goes through surfaces in the order of a hash set, so its lines come in other pieces: those that differ
/// must be covered by the others.
///
/// proves: GEA-130 DLG-040
#[test]
#[ignore = "needs oracle/setup"]
fn crossing_edges() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("isecalc") {
        let scope =
            if job.settings.get("scope").is_some_and(|scope| scope == "0") { "everything" } else { "selection" };
        let setup = BTreeMap::from([("scope".to_owned(), scope.to_owned())]);
        let started = std::time::Instant::now();
        let (document, output) = common::run("crossing-edges", &job, &mut library, &setup);
        let time = started.elapsed();
        let text = document.apply(&output.unwrap().edit).unwrap().document.text();
        let ours = lines(&text);
        let theirs = lines(&job.result());
        println!("{}: {time:?}", job.name);
        if job.name == "u9411-f1.isecalc" {
            assert!(time.as_millis() < 850, "{time:?}");
        }
        let mut differences = job.differences(&text, 5e-6);
        differences.retain(|difference| {
            let (side, line) = difference.split_once(": ").unwrap();
            let others = if side == "only ours" { &theirs } else { &ours };
            lines(line.trim()).iter().any(|line| uncovered(line, others) > 0.01)
        });
        failed.extend(differences.iter().map(|difference| format!("{}\t{difference}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The numbers of lines in our words.
fn line_numbers(ranges: &str) -> String {
    let range = |range: &str| {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        first.parse::<u32>().unwrap()..=last.parse().unwrap()
    };
    ranges.split(',').flat_map(range).map(|number| (number - 1).to_string()).collect::<Vec<_>>().join(" ")
}

/// What the part is after a job, without everything that isn't shown if the job asks for that.
fn done(tool: &str, job: &oracle::Job, library: &mut ldraw::Library, setup: &tools::Setup) -> String {
    let started = std::time::Instant::now();
    let (document, output) = common::run(tool, job, library, setup);
    println!("{}: {:?}", job.name, started.elapsed());
    let output = output.unwrap();
    let applied = document.apply(&output.edit).unwrap();
    if !job.shows_selection {
        return applied.document.text();
    }
    let hide = output.hide.unwrap();
    let added = hide.added.iter().map(|at| applied.inserted[*at]);
    let hidden = hide.lines.iter().copied().chain(added).map(ldraw::Change::Remove).collect();
    applied.document.apply(&hidden).unwrap().document.text()
}

/// Fails if one of these jobs of the original has another result than our tool.
fn check(
    tool: &str,
    jobs: &[oracle::Job],
    tolerance: f64,
    translate: impl Fn(&common::Given) -> Vec<(&'static str, String)>,
) {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in jobs {
        let setup = translate(&job.settings).into_iter().map(|(name, value)| (name.to_owned(), value)).collect();
        let differences = job.differences(&done(tool, job, &mut library, &setup), tolerance);
        if !differences.is_empty() {
            let first: Vec<_> = differences.iter().take(12).map(String::as_str).collect();
            failed.push(format!("{}: {} differences\n  {}", job.name, differences.len(), first.join("\n  ")));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The original keeps only seven digits of the pieces, so they may differ by more than their sixth place.
///
/// proves: GEA-131 GEA-133
#[test]
#[ignore = "needs oracle/setup"]
fn cut_crossing() {
    let mut jobs = oracle::jobs("intersector");
    jobs.retain(|job| !job.settings.contains_key("colourise"));
    check("cut-crossing", &jobs, 5e-5, |given| {
        let words = |(name, value): (&String, &String)| match name.as_str() {
            "hidingOther" => ("alone", value.clone()),
            "ignoreSubfileContent" => ("subfiles", (value == "false").to_string()),
            "hidden" => ("hidden", line_numbers(value)),
            other => panic!("{other}"),
        };
        given.iter().map(words).collect()
    });
}

fn shapes(text: &str) -> Vec<ldraw::Shape> {
    let document = Document::parse(text);
    let shape = |line: &std::sync::Arc<ldraw::Line>| match line.meaning() {
        Meaning::Shape(shape) => Some((**shape).clone()),
        _ => None,
    };
    document.lines().filter_map(shape).collect()
}

/// The original counts what a line through a piece hits on both sides together, so it can't tell inside from outside
/// (D-24). An odd number, which it does see, means that the two sides disagree. Surfaces hit themselves as well, so
/// there it is 14; for lines it is 0 or 1. The pieces themselves are the same.
///
/// proves: GEA-132
#[test]
#[ignore = "needs oracle/setup"]
fn cut_colours() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    let mut compared = 0;
    for job in oracle::jobs("intersector").iter().filter(|job| job.settings.contains_key("colourise")) {
        let text = done("cut-crossing", job, &mut library, &BTreeMap::from([("colours".into(), "true".into())]));
        let before = shapes(&job.part().text());
        let [ours, theirs] = [&text, &job.result()].map(|text| {
            let mut pieces = shapes(text);
            pieces.retain(|piece| !before.contains(piece));
            pieces
        });
        let is_near = |a: &ldraw::Point, b: &ldraw::Point| (*a - *b).real().length() < 1e-4;
        let is_same = |a: &ldraw::Shape, b: &ldraw::Shape| {
            a.kind() == b.kind() && a.points().iter().all(|a| b.points().iter().any(|b| is_near(a, b)))
        };
        let mut differences = job.differences(&text, 5e-5);
        differences.retain(|difference| {
            let (side, line) = difference.split_once(": ").unwrap();
            let others = if side == "only ours" { &theirs } else { &ours };
            !shapes(line.trim()).iter().any(|piece| others.iter().any(|other| is_same(piece, other)))
        });
        failed.extend(differences.iter().map(|difference| format!("{}\t{difference}", job.name)));
        // The looked at point of a piece depends on the order of its corners. Lines often lie on the edge of a surface.
        for (own, piece) in ours.iter().flat_map(|own| theirs.iter().map(move |piece| (own, piece))) {
            let is_same =
                own.kind() == piece.kind() && own.points().iter().zip(piece.points()).all(|(a, b)| is_near(a, b));
            if is_same && piece.kind().is_face() {
                compared += 1;
                if (piece.colour == Colour::Code(14)) != (own.colour == Colour::Code(7)) {
                    failed.push(format!("{}: {piece} and {own}", job.name));
                }
            }
        }
    }
    assert!(compared > 90, "only {compared} pieces have their corners in the same order");
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// How large all surfaces are together.
fn area(text: &str) -> f64 {
    let triangle = |[a, b, c]: [ldraw::Point; 3]| (b - a).cross(c - a).real().length() / 2.0;
    let faces = shapes(text).into_iter().filter(|shape| shape.kind().is_face());
    faces.map(|face| triangles(face.points()).map(triangle).sum::<f64>()).sum()
}

#[test]
#[ignore = "needs oracle/setup"]
fn cutting_loses_nothing() {
    let mut library = oracle::library();
    for job in oracle::jobs("intersector").iter().filter(|job| !job.shows_selection) {
        let after = area(&done("cut-crossing", job, &mut library, &BTreeMap::new()));
        let before = area(&job.part().text());
        // Pieces that are as narrow as a line are left out.
        assert!((before - after).abs() < 1e-5 * before, "{}: {before} became {after}", job.name);
    }
}

fn vertices(text: &str) -> Vec<Vector> {
    let mut points = shapes(text);
    points.retain(|shape| shape.kind() == ShapeKind::Vertex);
    points.iter().map(|shape| shape.points()[0].real()).collect()
}

fn is_among(point: Vector, others: &[Vector]) -> bool {
    others.iter().any(|other| (*other - point).length() < 2e-6)
}

/// The original doesn't round these points.
///
/// proves: GEB-029
#[test]
#[ignore = "needs oracle/setup"]
fn points_in_surfaces() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("linepiercing") {
        let setup = BTreeMap::from([("with".to_owned(), "surfaces".to_owned())]);
        let text = done("crossing-points", &job, &mut library, &setup);
        let (ours, theirs) = (vertices(&text), vertices(&job.result()));
        let mut differences = job.differences(&text, 0.0);
        differences.retain(|difference| {
            let (side, line) = difference.split_once(": ").unwrap();
            let others = if side == "only ours" { &theirs } else { &ours };
            vertices(line.trim()).iter().any(|point| !is_among(*point, others))
        });
        failed.extend(differences.iter().map(|difference| format!("{}\t{difference}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// Two lines may pass each other without touching. Then the original puts the point on the one that a hash set gives it
/// last, unless there are only two lines, and whether they cross at all can depend on it as well.
///
/// proves: GEB-028
#[test]
#[ignore = "needs oracle/setup"]
fn points_on_lines() {
    let mut library = oracle::library();
    for job in oracle::jobs("linecrossing") {
        let mut points = |on: &str| {
            let setup = BTreeMap::from([("on".to_owned(), on.to_owned())]);
            vertices(&done("crossing-points", &job, &mut library, &setup))
        };
        let theirs = vertices(&job.result());
        let chosen = job.settings.get("reference").map_or("last", String::as_str);
        if job.lines.as_ref().is_some_and(|lines| lines.len() == 2) {
            let ours = points(chosen);
            assert!(ours.len() == theirs.len() && ours.iter().all(|point| is_among(*point, &theirs)), "{}", job.name);
            continue;
        }
        let either: Vec<Vector> = points("first").into_iter().chain(points("last")).collect();
        assert!(theirs.iter().all(|point| is_among(*point, &either)), "{} has more", job.name);
        let document = job.part();
        let shapes = flatten(&document, None, &library).shapes;
        let is_chosen = |placed: &&ldraw::Placed| {
            placed.shape.kind() == ShapeKind::Line
                && job.lines.as_ref().is_none_or(|lines| {
                    lines.is_empty() || lines.contains(&(document.position(placed.line).unwrap() + 1))
                })
        };
        let lines = shapes.iter().filter(is_chosen).map(|placed| <[ldraw::Point; 2]>::try_from(placed.shape.points()));
        let lines: Vec<_> = lines.map(Result::unwrap).collect();
        for (at, a) in lines.iter().enumerate() {
            for b in &lines[at + 1..] {
                let ends = a.iter().chain(b).map(|end| VertexKey::new(*end)).collect::<BTreeSet<_>>();
                if let (4, Some(first), Some(last)) = (ends.len(), crossing(*b, *a), crossing(*a, *b)) {
                    let found = [first, last].iter().any(|point| is_among(point.real(), &theirs));
                    assert!(found, "{}: {a:?} and {b:?}", job.name);
                }
            }
        }
    }
}

/// The colour of the surface at a point, if there is one.
fn colour_at(point: Vector, faces: &[ldraw::Shape]) -> Option<Colour> {
    let is_here = |face: &&ldraw::Shape| {
        let corners: Vec<Vector> = face.points().iter().map(|point| point.real()).collect();
        let up = Vector([0.0, 0.0, 1.0]);
        triangles(&corners).any(|half| pierces([point - up, point + up], half))
    };
    faces.iter().find(is_here).map(|face| face.colour)
}

/// The original flips edges by chance until the triangles are less narrow, so they differ each time. It fills the
/// notches around an outline as well. What is compared is the colour in the middle of every triangle of both.
///
/// proves: GEA-136
#[test]
#[ignore = "needs oracle/setup"]
fn pattern() {
    let mut library = oracle::library();
    for job in oracle::jobs("lines2pattern").iter().filter(|job| !job.shows_selection) {
        let before = shapes(&job.part().text());
        let [ours, theirs] = [done("pattern", job, &mut library, &BTreeMap::new()), job.result()].map(|text| {
            let mut faces = shapes(&text);
            faces.retain(|shape| shape.kind().is_face() && !before.contains(shape));
            faces
        });
        println!("{} {}", ours.len(), theirs.len());
        let middle = |face: &ldraw::Shape| inner_point([0, 1, 2].map(|at| face.points()[at].real()));
        for face in &ours {
            assert_eq!(Some(face.colour), colour_at(middle(face), &theirs), "{}: {face}", job.name);
        }
        for face in &theirs {
            let own = colour_at(middle(face), &ours);
            assert!(
                own == Some(face.colour) || own.is_none() && face.colour == Colour::MAIN,
                "{}: {face} {own:?}",
                job.name
            );
        }
        let front = |face: &ldraw::Shape| {
            let [a, b, c] = [0, 1, 2].map(|at| face.points()[at].real());
            (b - a).cross(c - a).0[2] > 0.0
        };
        assert!(ours.iter().chain(&theirs).all(|face| front(face) == front(&ours[0])), "{}", job.name);
    }
}
