//! How long the usual actions take with the largest official part. Run with `--release -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a test may stop and tell")]

use std::time::{Duration, Instant};

use decimal::Decimal;
use editor::{Editor, Stage, Step, Viewing};
use ldraw::Document;
use mesh::{Placement, Vector};
use tools::{Selection, keyed};

/// The quickest of some tries, as others may use the machine too.
fn best(name: &str, limit: Duration, mut work: impl FnMut()) {
    let time = (0..7).map(|_| {
        let start = Instant::now();
        work();
        start.elapsed()
    });
    let time = time.min().unwrap();
    println!("{name:40} {time:>12.2?}");
    assert!(time < limit, "{name} took {time:?}");
}

#[test]
#[ignore = "needs oracle/setup"]
fn large_parts_answer_within_a_frame() {
    let job = oracle::jobs("flatten").into_iter().find(|job| job.name.starts_with("4510086c")).unwrap();
    let bytes = std::fs::read(&job.input).unwrap();
    best("read", Duration::from_millis(250), || drop(Document::read(&bytes)));
    let document = Document::read(&bytes);
    let mut editor = Editor::new();
    editor.set_palette(oracle::palette());
    let mut library = oracle::library();
    oracle::load(&mut library, &document);
    editor.update_library(|own| *own = library);
    editor.open("4510086c.dat", None, document);
    best("paint all", Duration::from_millis(250), || {
        let mut stage = Stage::default();
        assert!(stage.refresh(&editor).is_empty());
    });
    let mut limits = editor.limits;
    best("find all problems", Duration::from_millis(100), || {
        // Other limits, so that nothing is known from before.
        limits.warning += 0.001;
        editor.limits = limits;
        editor.issues();
    });
    println!("{} problems", editor.issues().len());
    let mut stage = Stage::default();
    stage.refresh(&editor);
    let frame = Duration::from_millis(8);
    best("paint without a change", frame, || drop(stage.refresh(&editor)));

    let mut at = 14_000;
    best("type a character, check and paint", frame, || {
        at += 1;
        let text = format!("{} ", editor.part().unwrap().document().line_at(at).unwrap().text());
        editor.write(&[(at..at + 1, vec![&text])], Step::New).unwrap();
        stage.refresh(&editor);
        editor.issues();
    });
    best("add a line and paint", frame, || {
        editor.write(&[(at..at, vec!["2 24 0 0 0 1 1 1"])], Step::New).unwrap();
        stage.refresh(&editor);
    });
    let point = editor.part().unwrap().document().lines().find_map(|line| match line.meaning() {
        ldraw::Meaning::Shape(shape) => Some(shape.points()[0]),
        _ => None,
    });
    editor.select(Selection { points: keyed(point), ..Selection::default() }).unwrap();
    best("change a point in all lines", frame, || {
        editor.tie_point(point).unwrap();
    });
    editor.select(Selection { points: keyed(point), ..Selection::default() }).unwrap();
    best("grab a point", frame, || editor.grab().unwrap());
    let mut moved = 0;
    best("drag a point, check and paint", frame, || {
        moved += 1;
        editor.drag(&Placement::at(Vector([Decimal::new(moved, 1), Decimal::ZERO, Decimal::ZERO]))).unwrap();
        editor.issues();
        stage.refresh(&editor);
    });
    editor.release();
    best("undo and paint", frame, || {
        editor.run(&mut Viewing::default(), "undo").unwrap();
        stage.refresh(&editor);
    });
}
