//! Primitives, primitives with finer curves, rings and cones, and text, against the original program.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use common::Given;
use decimal::Decimal;
use ldraw::primitive::{Band, Form, Primitive, Quality, Side, Torus};
use ldraw::{Document, FileKey, Layer, Library, Meaning, flatten};
use tools::{Coverage, MakePrimitive, Settings, Setup, coverage};

/// The settings of the dialog of the original in our words.
fn primitive_settings(given: &Given) -> Setup {
    let number = |name: &str, usual: &str| given.get(name).cloned().unwrap_or_else(|| usual.to_owned());
    let look = match given.get("type").map_or("0", String::as_str) {
        "0" => "circle",
        "1" => "ring",
        "2" => "cone",
        "3" => "torus",
        "4" => "cylinder",
        "-4" => "plain-cylinder",
        "-5" => "sloped-cylinder",
        "-6" => "convex-sloped-cylinder",
        "-7" => "helical-cylinder",
        "-8" => "helical-edge",
        "-9" => "sphere",
        "5" => "disc",
        "6" => "negative-disc",
        "7" => "truncated-negative-disc",
        "8" => "chord",
        "9" => "tangent",
        other => panic!("{other}"),
    };
    let side = ["inside", "outside", "tube"][number("side", "1").parse::<usize>().unwrap()];
    let settings = [
        ("look", look.to_owned()),
        ("detail", "own".into()),
        ("divisions", number("divisions", "16")),
        ("part", "own".into()),
        ("segments", number("segments", "4")),
        ("size", number("size", "1")),
        ("width", number("width", "1")),
        ("side", side.into()),
        ("major", number("major", "2")),
        ("minor", number("minor", "1")),
        ("mixed", "true".into()),
        ("across", number("across", "16")),
        ("clockwise", (number("ccw", "true") == "false").to_string()),
    ];
    settings.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()
}

/// The whole file is compared: header, comments, surfaces, edges and conditional lines.
///
/// proves: GEB-102 GEB-103 GEB-104 GEB-105 GEB-106 GEB-107 GEB-108 GEB-109 GEB-110 GEB-111 GEB-112 GEB-113 GEB-114
/// proves: GEB-115 GEB-116 GEB-117 GEB-125
#[test]
#[ignore = "needs oracle/setup"]
fn primitives() {
    let mut failed = Vec::new();
    for job in oracle::jobs("primitive") {
        let primitive = MakePrimitive::read(&primitive_settings(&job.settings)).unwrap().primitive().unwrap();
        // The sphere is written as 32-bit floats, everything else with 4 places.
        let tolerance = if primitive.name().ends_with("sphe.dat") { 1e-6 } else { 0.0 };
        let differences = job.differences(&primitive.file(None), tolerance);
        if !differences.is_empty() {
            failed.push(format!(
                "{}: {}\n  {}",
                job.name,
                differences.len(),
                differences[..differences.len().min(8)].join("\n  ")
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

/// A shape without what makes no difference: from where it is written, and corners at the same place.
fn canonical(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    let (kind, _colour) = (words.next()?, words.next()?);
    // Spheres are 32-bit floats in the original and have traces of them in the last places.
    let mut points: Vec<[Decimal; 3]> = Vec::new();
    let numbers: Vec<Decimal> = words.map(|word| word.parse::<Decimal>().unwrap().round_places(5)).collect();
    for point in numbers.as_chunks::<3>().0 {
        if kind == "5" || !points.contains(point) {
            points.push(*point);
        }
    }
    match (kind, points.len()) {
        ("2" | "5", _) if points.len() < 2 || points[0] == points[1] => return None,
        ("2", _) => points.sort(),
        ("5", _) => {
            points[..2].sort();
            points[2..].sort();
        }
        (_, ..3) => return None,
        _ => {
            let lowest = (0..points.len()).min_by_key(|at| points[*at]).unwrap();
            points.rotate_left(lowest);
        }
    }
    let kind = if kind == "4" && points.len() == 3 { "3" } else { kind };
    Some(points.iter().fold(kind.to_owned(), |mut text, [x, y, z]| {
        write!(text, " {x} {y} {z}").unwrap();
        text
    }))
}

/// All files of the library that are primitives, with what they say.
fn library_primitives() -> Vec<(String, Document)> {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.reference/library/p/");
    let names = |sub: &'static str| {
        let files = std::fs::read_dir(format!("{folder}{sub}")).unwrap().flatten();
        files
            .map(move |file| format!("{sub}{}", file.file_name().to_string_lossy()))
            .filter(|name| name.ends_with(".dat"))
    };
    let names = ["", "8/", "48/"].into_iter().flat_map(names);
    names.map(|name| (name.clone(), Document::read(&std::fs::read(format!("{folder}{name}")).unwrap()))).collect()
}

/// Why a finer primitive differs from the original on purpose.
fn fixed(name: &str, document: &Document, quality: u32) -> Option<&'static str> {
    let name = name.rsplit('/').next().unwrap();
    if name.ends_with("con0.dat") {
        return Some(
            "control points: the lines of a full cone all bent at its tip, which doesn't say how its side bends",
        );
    }
    if name.ends_with("tang.dat") && !quality.is_multiple_of(16)
        || name.ends_with("ndis.dat") && !quality.is_multiple_of(16)
    {
        return Some("corners: a corner of the polygon in the middle of an edge was skipped, which left a gap");
    }
    let sizes = document.text();
    let says_sizes = sizes.contains("// Major Radius:") && sizes.contains("// Tube(Minor) Radius:");
    (name.starts_with(['t', 'r']) && !says_sizes)
        .then_some("a torus that doesn't say its sizes became one with a tube as thick as the ring")
}

/// Whether two canonical shapes are the same but for the last place of 32-bit floats.
fn is_near(a: &str, b: &str) -> bool {
    let numbers = |line: &str| line.split(' ').map(|word| word.parse::<f64>().unwrap()).collect::<Vec<_>>();
    let (a, b) = (numbers(a), numbers(b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1.1e-5)
}

/// proves: GEB-134
#[test]
#[ignore = "needs oracle/setup"]
fn finer_primitives() {
    let library = library_primitives();
    let mut failed = Vec::new();
    for job in oracle::jobs("substitute") {
        let quality: u32 = job.settings["quality"].parse().unwrap();
        let mut theirs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for file in job.result().split("0 FILE ").skip(1) {
            let (name, lines) = file.split_once('\n').unwrap();
            theirs.insert(name.to_owned(), lines.lines().filter_map(canonical).collect());
        }
        for (name, document) in &library {
            let ours = Primitive::finer(name, document, Quality::new(quality)).map(|primitive| -> BTreeSet<String> {
                primitive.shapes().iter().filter_map(|shape| canonical(&shape.to_string())).collect()
            });
            let theirs = theirs.remove(name);
            let is_known = ours.is_some() == theirs.is_some();
            let (ours, theirs) = (ours.unwrap_or_default(), theirs.unwrap_or_default());
            let only = |a: &BTreeSet<String>, b: &BTreeSet<String>| -> Vec<String> {
                a.difference(b).filter(|line| !b.iter().any(|other| is_near(line, other))).cloned().collect()
            };
            let (more, less) = (only(&ours, &theirs), only(&theirs, &ours));
            let is_same = is_known && more.is_empty() && less.is_empty();
            let is_fixed = fixed(name, document, quality).is_some_and(|reason| match reason.split_once(':') {
                Some(("control points", _)) => more.iter().chain(&less).all(|line| line.starts_with('5')),
                Some(_) => ours.len() > theirs.len(),
                None => ours.is_empty(),
            });
            if !is_same && !is_fixed {
                failed.push(format!("{} {name}: {:?} {:?}", job.name, more.first(), less.first()));
            }
        }
        assert!(theirs.is_empty(), "{theirs:?}");
    }
    assert!(failed.is_empty(), "{}\n{}", failed.len(), failed.join("\n"));
}

fn number(text: &str) -> Decimal {
    text.parse().unwrap()
}

/// proves: GEB-128
#[test]
fn only_some_primitives_fit_the_rules_of_the_library() {
    let is_official = |form: Form, divisions, segments| {
        let [normal, clockwise] =
            [false, true].map(|clockwise| Primitive::new(form.clone(), divisions, segments, clockwise).unwrap());
        assert!(!clockwise.is_official());
        normal.is_official()
    };
    assert!(is_official(Form::Disc, 16, 5) && is_official(Form::Disc, 48, 5));
    assert!(!is_official(Form::Disc, 8, 2) && !is_official(Form::Disc, 32, 8));
    let band = |size, width| Band { size: number(size), width: number(width) };
    assert!(is_official(Form::Ring(band("3", "1")), 16, 4) && is_official(Form::Cone(band("0", "1")), 16, 4));
    assert!(!is_official(Form::Ring(band("3.5", "1")), 16, 4) && !is_official(Form::Cone(band("3", "2")), 16, 4));
    let torus = Torus { side: Side::Outside, across: 16, major: number("2"), minor: number("1") };
    assert!(is_official(Form::Torus(torus.clone()), 16, 4) && !is_official(Form::Torus(torus), 16, 6));
    assert!(is_official(Form::TruncatedNegativeDisc, 16, 4) && !is_official(Form::TruncatedNegativeDisc, 16, 5));
}

/// proves: GEB-134A
#[test]
fn the_quality_is_a_multiple_of_8() {
    let edges = [0, 7, 8, 15, 16, 57, 95, 96, 97, u32::MAX].map(|typed| Quality::new(typed).edges());
    assert_eq!(edges, [8, 8, 8, 8, 16, 56, 88, 96, 96, 96]);
}

/// proves: ADD-015
#[test]
fn a_primitive_is_compared_with_a_sample() {
    let sample = Document::parse("0 A comment\n2 24 0 0 0 1 0 0\n2 24 1 0 0 1 1 0\n5 24 0 0 0 1 0 0 0 1 0 0 0 1\n");
    let text = Document::parse("0 Another\n2 24 0.0 0 0 1.00 0 0\n5 24 9 0 0 1 0 0 0 1 0 0 0 1\n2 24 7 0 0 1 1 0\n");
    let first_other = Some((4, "2 24 7 0 0 1 1 0".to_owned()));
    assert_eq!(coverage(&text, &sample), Some(Coverage { percent: 50.0, first_other }));
    assert_eq!(coverage(&sample, &sample), Some(Coverage { percent: 100.0, first_other: None }));
    assert_eq!(coverage(&text, &Document::parse("0 Only a comment\n")), None);
}

/// The primitive is what gets finer, not the line that refers to it, so the line keeps its faults.
///
/// proves: FMT-098b
#[test]
fn a_finer_primitive_hides_no_faults() {
    let coarse = Document::parse("0 Circle\n2 24 1 0 0 0 0 1\n");
    let finer = Primitive::finer("4-4edge.dat", &coarse, Quality::new(32)).unwrap().file(None);
    let mut library = Library::default();
    library.insert(FileKey::new(Layer::Official, "p/4-4edge.dat"), Document::parse(&finer));
    let drawn = |line: &str| {
        let part = Document::parse(line);
        let is_faulty = matches!(part.line_at(0).unwrap().meaning(), Meaning::Faulty(_));
        (is_faulty, flatten(&part, None, &library).shapes.len())
    };
    assert_eq!(drawn("1 16 0 0 0 1 0 0 0 1 0 0 0 1 4-4edge.dat"), (false, 32));
    assert_eq!(drawn("1 16 0 0 0 1 0 0 0 0 0 0 0 0 4-4edge.dat"), (true, 0));
}

/// What a square around the circle and the circle leave free is always the same, wherever the corners of the circle are.
#[test]
fn a_negative_disc_has_no_gaps() {
    let area = |divisions: u32, segments| {
        let disc = Primitive::new(Form::NegativeDisc, divisions, segments, false).unwrap();
        let triangles = disc.shapes().into_iter().map(|shape| {
            let [a, b, c] = [0, 1, 2].map(|at| shape.points()[at].map(Decimal::to_f64));
            ((b - a).cross(c - a)[1] / 2.0).abs()
        });
        let circle = f64::from(segments) * (std::f64::consts::TAU / f64::from(divisions)).sin() / 2.0;
        triangles.sum::<f64>() + circle
    };
    for divisions in [3, 4, 5, 6, 7, 8, 16, 30, 48, 50] {
        assert!((area(divisions, divisions) - 4.0).abs() < 0.002, "{divisions}: {}", area(divisions, divisions));
    }
}
