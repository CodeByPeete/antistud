//! Tools that improve what is there, against the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::BTreeMap;

use common::{Given, change, compare, compare_some, run};
use decimal::Decimal;
use ldraw::{Document, Library, Meaning, Palette, Place, Placed, flatten};
use mesh::{Vector, VertexKey};
use tools::{Fonts, Input, Refusal, Select, Selection, SettingValue, Setup, Tool, keyed};

/// A choice that the original knows as a number.
fn choice(of: &[&str], value: &str) -> String {
    of[value.parse::<usize>().unwrap()].to_owned()
}

/// The opposite of a switch.
fn not(value: &str) -> String {
    (value == "false").to_string()
}

fn rectangles(given: &Given) -> Vec<(&'static str, String)> {
    let translate = |(name, value): (&String, &String)| match name.as_str() {
        "maximumAngle" => ("angle", value.clone()),
        "colourise" => ("coloured", value.clone()),
        "noQuadConversation" => ("triangles", not(value)),
        "noBorderedQuadToRectConversation" => ("rectangles", not(value)),
        "noRectConversationOnAdjacentCondlines" => ("beside_conditional", not(value)),
        "noDecimalsInRectPrims" => ("any_matrix", not(value)),
        "scope" => ("scope", choice(&["part", "selection"], value)),
        _ => unreachable!("{name}"),
    };
    given.iter().map(translate).collect()
}

/// proves: GEA-110 GEA-111 GEA-112 GEA-113 GEA-114 GEA-115 GEA-116 GEA-117 GEA-118 GEA-118a GEA-119
#[test]
#[ignore = "needs oracle/setup"]
fn joins_into_rectangles() {
    compare("join-rectangles", "rectifier", 1e-9, rectangles);
}

/// proves: GEB-004 GEA-120
#[test]
#[ignore = "needs oracle/setup"]
fn splits_quads() {
    compare("split-triangles", "splitquads", 1e-9, |_| vec![]);
}

/// proves: GEA-120 GEA-121
#[test]
#[ignore = "needs oracle/setup"]
fn takes_rectangles_apart() {
    compare("split-triangles", "unrectifier", 1e-9, |given| {
        let quads = given.get("split").cloned().unwrap_or_else(|| "true".into());
        vec![("scope", "part".into()), ("primitives", "true".into()), ("quads", quads)]
    });
}

/// proves: GEB-001 GEB-002
#[test]
#[ignore = "needs oracle/setup"]
fn splits_lines() {
    compare("split-lines", "splitlines", 1e-9, |given| {
        given.get("parts").map(|n| ("parts", n.clone())).into_iter().collect()
    });
}

/// Whole samples in which a coloured triangle has several neighbours of its colour are left out: there the original
/// turns one triangle twice, so that surfaces lie over each other. The jobs named `pairs` use parts of them.
///
/// proves: GEB-005
#[test]
#[ignore = "needs oracle/setup"]
fn turns_diagonals() {
    compare("turn-diagonal", "flip", 1e-9, |_| vec![]);
}

/// proves: GEB-018 DLG-143 DLG-144 DLG-145 DLG-146
#[test]
#[ignore = "needs oracle/setup"]
fn joins_close_points() {
    compare("unify", "unificator", 1e-9, |given| {
        let translate = |(name, value): (&String, &String)| match name.as_str() {
            "vertexThreshold" => ("distance", value.clone()),
            "subvertexThreshold" => ("file_distance", value.clone()),
            "snapOn" => ("onto", choice(&["own", "files", "both"], value)),
            "scope" => ("scope", choice(&["part", "selection"], value)),
            _ => unreachable!("{name}"),
        };
        given.iter().map(translate).collect()
    });
}

/// Whether every edge of surfaces that goes from a point belongs to two of them.
fn is_closed(shapes: &[Placed], at: VertexKey) -> bool {
    let mut edges = BTreeMap::new();
    for placed in shapes.iter().filter(|placed| placed.shape.kind().is_face()) {
        let corners: Vec<_> = placed.shape.points().iter().map(|point| VertexKey::new(*point)).collect();
        for (place, _) in corners.iter().enumerate().filter(|(_, key)| **key == at) {
            for step in [1, corners.len() - 1] {
                *edges.entry(corners[(place + step) % corners.len()]).or_insert(0) += 1;
            }
        }
    }
    edges.values().all(|count| *count == 2)
}

/// The original looks at surfaces of used files as if they weren't moved to their place, so it can't tell whether they
/// close around a point. Only at such points another answer is right.
///
/// proves: GEB-019
#[test]
#[ignore = "needs oracle/setup"]
fn finds_t_junctions() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("tjunction").into_iter().filter(|job| job.settings["mode"] == "0") {
        // In 32-bit floats, points a little farther away than the limit of .001 can be nearer than it.
        let setup = [("only_find", "true"), ("distance", ".001001")];
        let setup = setup.map(|(name, value)| (name.to_owned(), value.to_owned())).into();
        let (document, output) = run("close-t-junctions", &job, &mut library, &setup);
        let output = output.unwrap();
        let Select::These(ours) = output.select else { panic!("{}: nothing is selected", job.name) };
        assert!(output.edit.is_empty(), "{}", job.name);
        let point = |line: &str| {
            let numbers = line.strip_prefix("point ")?.split(' ').map(|number| number.parse().unwrap());
            Some(Vector(numbers.collect::<Vec<_>>().try_into().unwrap()))
        };
        let theirs = keyed(job.result().lines().filter_map(point));
        let shapes = flatten(&document, None, &library).shapes;
        let is_explained = |key: &VertexKey, by_us: bool| {
            let is_there = |placed: &Placed| placed.shape.points().iter().any(|other| VertexKey::new(*other) == *key);
            let mut inside = shapes.iter().filter(|placed| placed.shape.kind().is_face() && placed.inside.is_some());
            inside.any(is_there) && is_closed(&shapes, *key) != by_us
        };
        let points = ours.points.iter().map(|(key, point)| (key, point, true));
        let points = points.chain(theirs.iter().map(|(key, point)| (key, point, false)));
        let single = points.filter(|(key, ..)| !(ours.points.contains_key(key) && theirs.contains_key(key)));
        let wrong = single.filter(|(key, _, by_us)| !is_explained(key, *by_us));
        let wrong =
            wrong.map(|(_, point, by_us)| format!("only {}: {}", if by_us { "ours" } else { "theirs" }, point.write()));
        failed.extend(job.unexpected(wrong.collect()).iter().map(|wrong| format!("{}: {wrong}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// The original calculates the new places in 32-bit floats. When one move follows from another one this grows, so
/// there are jobs with single points for moves over any distance.
///
/// proves: GEB-020 GEB-021
#[test]
#[ignore = "needs oracle/setup"]
fn closes_t_junctions() {
    let translate = |given: &Given| {
        let reach = if given["mode"] == "1" { ".001" } else { "1000000" };
        vec![("distance", reach.into()), ("scope", "selection".into())]
    };
    compare_some("close-t-junctions", "tjunction", 1e-4, |given| given["mode"] != "0", translate);
}

/// Where no point can be left out, the original only divides all quads.
///
/// proves: GEB-022 DLG-045
#[test]
#[ignore = "needs oracle/setup"]
fn uses_fewer_triangles() {
    let mut library = oracle::library();
    let mut failed = Vec::new();
    for job in oracle::jobs("meshreduce") {
        let setup = [("keep_colours".to_owned(), job.settings.contains_key("mode").to_string())].into();
        let (before, output) = match run("reduce", &job, &mut library, &setup) {
            (_, Err(Refusal::Impossible(_))) => run("split-triangles", &job, &mut library, &Setup::new()),
            reduced => reduced,
        };
        let text = before.apply(&output.unwrap_or_default().edit).unwrap().document.text();
        failed.extend(job.differences(&text, 1e-9).iter().map(|difference| format!("{}: {difference}", job.name)));
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// proves: GEB-006
#[test]
#[ignore = "needs oracle/setup"]
fn divides_into_quads() {
    compare("subdivide", "catmull", 1e-9, |_| vec![("into", "quads".into())]);
}

/// proves: GEB-007
#[test]
#[ignore = "needs oracle/setup"]
fn divides_into_triangles() {
    compare("subdivide", "loop", 1e-9, |_| vec![("into", "triangles".into())]);
}

/// proves: GEB-008 DLG-122 DLG-123 DLG-124
#[test]
#[ignore = "needs oracle/setup"]
fn smooths() {
    compare("smooth", "smooth", 1e-9, |given| {
        let names = ["axes", "factor", "times"];
        names.into_iter().filter_map(|name| Some((name, given.get(name)?.clone()))).collect()
    });
}

/// proves: GEB-026 GEB-027
#[test]
#[ignore = "needs oracle/setup"]
fn converts_lines() {
    compare("convert-lines", "linetocondline", 0.0, |_| vec![("to", "conditional".into())]);
    compare("convert-lines", "condlinetoline", 0.0, |_| vec![("to", "plain".into())]);
}

/// The settings of a job that moves points to `target`, if it is one.
fn joining(given: &Given) -> Vec<(&'static str, String)> {
    let to = match given["to"].as_str() {
        "AVERAGE" => "middle",
        "LAST_SELECTED" => "place",
        "NEAREST_VERTEX" => "point",
        "NEAREST_EDGE" | "NEAREST_EDGE_SPLIT" => "edge",
        _ if given.contains_key("direction") => "ahead",
        _ => "face",
    };
    let points = ["direction", "place"].into_iter().filter_map(|name| Some((name, given.get(name)?.clone())));
    let split = given["to"].ends_with("SPLIT").to_string();
    [("to", to.to_owned()), ("split", split)].into_iter().chain(points).collect()
}

/// proves: GEB-011 GEB-012 GEB-013 GEB-017
#[test]
#[ignore = "needs oracle/setup"]
fn joins_points() {
    let is_exact = |given: &Given| given["to"] != "NEAREST_FACE" && !given["to"].contains("EDGE");
    compare_some("join-points", "merge", 1e-9, |given| is_exact(given) || given.contains_key("direction"), joining);
}

/// The original calculates these places in 32-bit floats.
///
/// proves: GEB-014 GEB-015 GEB-016
#[test]
#[ignore = "needs oracle/setup"]
fn moves_points_to_edges_and_surfaces() {
    let is_near = |given: &Given| given["to"].contains("EDGE") || given["to"] == "NEAREST_FACE";
    compare_some("join-points", "merge", 1e-4, |given| is_near(given) && !given.contains_key("direction"), joining);
}

/// Only the first of several points comes nearer than all before it, but each goes to its own nearest point.
///
/// proves: GEB-013
#[test]
fn every_point_goes_to_its_own_nearest_one() {
    let part = "2 24 0 0 0 10 0 0\n2 24 0 5 0 10 7 0\n";
    let document = Document::read(part.as_bytes());
    let points = keyed([[0, 0, 0], [10, 0, 0]].map(|point| Vector(point.map(Decimal::from))));
    let input = Input {
        document: &document,
        file: None,
        library: &Library::default(),
        palette: &Palette::default(),
        selection: &Selection { points, ..Selection::default() },
        place: Place::End,
        fonts: &Fonts::default(),
        progress: &|_| {},
    };
    let setup = [("to".to_owned(), "point".to_owned())].into();
    let output = Tool::named("join-points").unwrap().run(&input, &setup).unwrap();
    assert_eq!(document.apply(&output.edit).unwrap().document.text(), "2 24 0 5 0 10 7 0\n2 24 0 5 0 10 7 0\n");
}

/// proves: GEB-025
#[test]
fn removes_broken_shapes() {
    let whole =
        ["2 24 0 0 0 1 0 0", "3 1 0 0 0 1 0 0 0 1 0", "4 1 0 0 0 1 0 0 1 1 0 0 1 0", "5 24 0 0 0 1 0 0 0 1 0 0 0 1"];
    let broken = [
        "2 24 1 0 0 1 0 0",
        "5 24 1 0 0 1 0 0 0 1 0 0 0 1",
        "3 1 0 0 0 1 0 0 1 0 0",
        "3 1 0 0 0 1 0 0 2 0 0",
        "4 1 0 0 0 1 0 0 1 0 0 0 0 0",
        "4 1 0 0 0 1 0 0 2 0 0 3 0 0",
        "5 24 0 0 0 1 0 0 0 1 0 0 1 0",
    ];
    let part = [&whole[..], &broken, &["4 7 0 0 0 1 0 0 1 0 0 0 1 0"]].concat().join("\n");
    let (text, _) = change("remove-broken", &part, &[]).unwrap();
    assert_eq!(text.lines().collect::<Vec<_>>(), [&whole[..], &["3 7 0 0 0 1 0 0 0 1 0"]].concat());
    assert_eq!(change("remove-broken", &text, &[]).unwrap().0, text);
}

/// The weights of the original pull everything towards the origin.
///
/// proves: GEB-006 GEB-007
#[test]
fn divides_alike_anywhere() {
    let net = |by: i32| {
        let cell = |at: i32| {
            let (x, z) = (by + at % 3 * 4, by + at / 3 * 4);
            format!("4 16 {x} {by} {z} {} {by} {z} {} {by} {} {x} {by} {}\n", x + 4, x + 4, z + 4, z + 4)
        };
        (0..9).map(cell).collect::<String>()
    };
    for into in ["quads", "triangles"] {
        let [here, there] = [0, 100].map(|by| {
            let text = change("subdivide", &net(by), &[("into", into)]).unwrap().0;
            let number = |number: Decimal| ((number.to_f64() - f64::from(by)) * 1e4).round() as i64;
            let document = Document::read(text.as_bytes());
            let shapes = document.lines().filter_map(|line| match line.meaning() {
                Meaning::Shape(shape) => Some(shape.points().to_vec()),
                _ => None,
            });
            shapes.flatten().map(|point| point.0.map(number)).collect::<Vec<_>>()
        });
        assert_eq!(here, there, "{into}");
        assert!(here.iter().all(|[_, y, _]| *y == 0), "{into}: a flat net stays flat");
    }
}
