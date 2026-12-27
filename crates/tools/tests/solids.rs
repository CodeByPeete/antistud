//! Solid bodies and sweeping along paths, compared with the original.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

#[allow(dead_code, reason = "each test uses some of it")]
mod common;

use std::collections::BTreeMap;
use std::fmt::Write;
use std::time::Instant;

use ldraw::{Colour, Document, Library, Meaning, Place, Shape, ShapeKind};
use mesh::Vector;
use oracle::Job;
use tools::{Input, Selection, Setup, Tool};

/// How far a point may be from a plane that it is on.
const CLOSE: f64 = 2e-4;

/// The part of a job of `oracle/java/Solids.java`.
fn part(job: &Job) -> Document {
    match job.settings.get("text") {
        Some(text) => Document::parse(&text.replace('|', "\r\n")),
        None => job.part(),
    }
}

fn combined(document: &Document) -> Document {
    let selection = Selection::default();
    let input = Input {
        document,
        file: None,
        library: &Library::default(),
        palette: &oracle::palette(),
        selection: &selection,
        place: Place::End,
        progress: &|_| {},
    };
    match Tool::named("combine-solids").unwrap().run(&input, &Setup::new()) {
        Ok(output) => document.apply(&output.edit).unwrap().document,
        Err(_) => document.clone(),
    }
}

/// A flat surface without dents, with the direction of its front.
struct Surface {
    corners: Vec<Vector>,
    normal: Vector,
}

impl Surface {
    fn is_flat_with(&self, other: &Self) -> bool {
        let height = |of: &Self, points: &Self| {
            points.corners.iter().map(|point| of.normal.dot(*point - of.corners[0]).abs()).fold(0.0, f64::max)
        };
        let (large, small) = if self.width() > other.width() { (self, other) } else { (other, self) };
        height(large, small) < CLOSE
    }

    fn longest(&self) -> f64 {
        let count = self.corners.len();
        (0..count).map(|at| (self.corners[at] - self.corners[(at + 1) % count]).length()).fold(0.0, f64::max)
    }

    fn area(&self) -> f64 {
        area(&self.corners).dot(self.normal)
    }

    /// The width of a sliver says how well its direction is known.
    fn width(&self) -> f64 {
        self.area() / self.longest()
    }
}

fn area(corners: &[Vector]) -> Vector {
    let fan = corners.get(1..).unwrap_or_default().windows(2);
    fan.fold(Vector::ZERO, |sum, pair| sum + (pair[0] - corners[0]).cross(pair[1] - corners[0]) * 0.5)
}

/// The area that two surfaces in one plane share.
fn shared(a: &Surface, b: &Surface) -> f64 {
    let mut left = a.corners.clone();
    for at in 0..b.corners.len() {
        let (from, to) = (b.corners[at], b.corners[(at + 1) % b.corners.len()]);
        let inward = b.normal.cross(to - from);
        let height = |point: Vector| inward.dot(point - from);
        let mut next = Vec::new();
        for (at, point) in left.iter().enumerate() {
            let other = left[(at + 1) % left.len()];
            if height(*point) >= 0.0 {
                next.push(*point);
            }
            if height(*point) * height(other) < 0.0 {
                next.push(point.toward(other, height(*point) / (height(*point) - height(other))));
            }
        }
        left = next;
    }
    area(&left).dot(b.normal).max(0.0)
}

/// Where two bodies differ: for every triangle of one of them, by how much its place is covered more often by its own
/// body than by the other one with the same colour and the same front. It is zero for all exactly if the surfaces are
/// the same, however they are divided. Triangles that only rounding made differ by less than their edges are thick.
fn differences(ours: &str, theirs: &str) -> Vec<String> {
    let surfaces = |text: &str| {
        let mut surfaces: BTreeMap<String, Vec<Surface>> = BTreeMap::new();
        for line in Document::parse(text).lines() {
            let Meaning::Shape(shape) = line.meaning() else { continue };
            let corners: Vec<_> = shape.points().iter().map(|point| point.real()).collect();
            if let Some(normal) = area(&corners).unit().filter(|_| shape.kind().is_face()) {
                surfaces.entry(shape.colour.to_string()).or_default().push(Surface { corners, normal });
            }
        }
        surfaces
    };
    let (ours, theirs) = (surfaces(ours), surfaces(theirs));
    let none = Vec::new();
    let mut found = Vec::new();
    for colour in ours.keys().chain(theirs.keys().filter(|colour| !ours.contains_key(*colour))) {
        let sides = [ours.get(colour).unwrap_or(&none), theirs.get(colour).unwrap_or(&none)];
        for (side, name) in ["only ours", "only theirs"].into_iter().enumerate() {
            for surface in sides[side] {
                let covered = |by: &[Surface]| -> f64 {
                    let facing = by.iter().filter(|other| surface.normal.dot(other.normal) > 0.0);
                    facing.filter(|other| surface.is_flat_with(other)).map(|other| shared(surface, other)).sum()
                };
                let more = covered(sides[side]) - covered(sides[1 - side]);
                if more > surface.longest().max(1.0) * CLOSE {
                    let corners: Vec<_> = surface.corners.iter().map(|corner| format!("{:?}", corner.0)).collect();
                    found.push((more, format!("{name} in colour {colour}: {more:.6} of {}", corners.join(" "))));
                }
            }
        }
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.into_iter().map(|(_, text)| text).collect()
}

/// Everything but the triangles that were made.
fn other_lines(text: &str, before: &Document) -> Vec<String> {
    let mut old: Vec<&str> = Vec::new();
    let before = before.text();
    old.extend(before.lines());
    text.lines()
        .filter(|line| !line.starts_with("3 ") || old.contains(line))
        .map(|line| line.trim_end().to_owned())
        .collect()
}

#[test]
#[ignore = "needs oracle/setup"]
fn bodies_are_the_same() {
    let mut failed = String::new();
    for job in oracle::jobs("solids") {
        let part = part(&job);
        let start = Instant::now();
        let ours = combined(&part).text();
        let time = start.elapsed();
        let theirs = job.result();
        let count = |text: &str| text.lines().filter(|line| line.starts_with("3 ")).count();
        println!("{}: {} instead of {} triangles in {time:?}", job.name, count(&ours), count(&theirs));
        let found = differences(&ours, &theirs);
        if !found.is_empty() {
            writeln!(failed, "{}: {}\n  {}", job.name, found.len(), found[..found.len().min(3)].join("\n  ")).unwrap();
        }
        let (a, b) = (other_lines(&ours, &part), other_lines(&theirs, &part));
        if a != b {
            let first = a.iter().zip(&b).find(|(a, b)| a != b);
            writeln!(failed, "{}: other lines: {} {} {first:?}", job.name, a.len(), b.len()).unwrap();
        }
    }
    assert!(failed.is_empty(), "{failed}");
    let _ = (Colour::MAIN, ShapeKind::Line, Shape::line);
}

#[test]
#[ignore = "needs oracle/setup"]
fn shapes_are_led_along_paths_in_the_same_way() {
    common::compare("sweep", "sweep", 1.1e-6, |given| {
        let names = [
            ("maxPathSegmentLength", "longest"),
            ("transitionCount", "changes"),
            ("transitionCurveControl", "curve"),
            ("transitionCurveCenter", "centre"),
            ("pathAngleForLine", "crease"),
            ("rotation", "turn"),
            ("compensation", "widened"),
            ("inverted", "inverted"),
        ];
        let known = |(name, value): (&String, &String)| {
            names.iter().find(|(old, _)| old == name).map(|(_, new)| (*new, value.clone()))
        };
        given.iter().filter_map(known).collect()
    });
}
