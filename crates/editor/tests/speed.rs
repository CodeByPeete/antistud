//! How long the usual actions take with the largest official part. Run with `--release -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a test may stop and tell")]

use std::time::{Duration, Instant};

use decimal::Decimal;
use editor::{Editor, Stage, Step, Viewing};
use ldraw::Document;
use mesh::{Matrix, Placement, Vector};
use tools::{Selection, keyed};

/// The quickest of some tries, as others may use the machine too.
fn best(name: &str, limit: Duration, mut work: impl FnMut()) {
    let time = (0..25).map(|_| {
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
    let viewing = Viewing::default();
    best("paint all", Duration::from_millis(250), || {
        let mut stage = Stage::default();
        assert!(stage.refresh(&editor, &viewing).is_empty());
    });
    let mut stage = Stage::default();
    stage.refresh(&editor, &viewing);
    let frame = Duration::from_millis(8);
    best("paint without a change", frame, || drop(stage.refresh(&editor, &viewing)));

    let mut at = 14_000;
    best("type a character and paint", frame, || {
        at += 1;
        let text = format!("{} ", editor.part().unwrap().document().line_at(at).unwrap().text());
        editor.write(at..at + 1, &[&text], Step::New).unwrap();
        stage.refresh(&editor, &viewing);
    });
    best("add a line and paint", frame, || {
        editor.write(at..at, &["2 24 0 0 0 1 1 1"], Step::New).unwrap();
        stage.refresh(&editor, &viewing);
    });
    let point = editor.part().unwrap().document().lines().find_map(|line| match line.meaning() {
        ldraw::Meaning::Shape(shape) => Some(shape.points()[0]),
        _ => None,
    });
    editor.select(Selection { points: keyed(point), ..Selection::default() }).unwrap();
    best("grab a point", frame, || editor.grab(viewing.snap.tidy()).unwrap());
    let mut moved = 0;
    best("drag a point and paint", frame, || {
        moved += 1;
        editor.drag(&Placement::at(Vector([Decimal::new(moved, 1), Decimal::ZERO, Decimal::ZERO]))).unwrap();
        stage.refresh(&editor, &viewing);
    });
    editor.release();
    best("undo and paint", frame, || {
        editor.run(&mut Viewing::default(), "undo").unwrap();
        stage.refresh(&editor, &viewing);
    });

    editor.run(&mut Viewing::default(), "select-all").unwrap();
    best("grab everything", Duration::from_millis(100), || editor.grab(viewing.snap.tidy()).unwrap());
    let quarter = Matrix::rotation(Vector::AXES[2], 11.25).to();
    for (name, matrix) in [("move everything", Matrix::IDENTITY), ("turn everything", quarter)] {
        best(name, frame, || {
            moved += 1;
            let offset = Vector([Decimal::new(moved, 1), Decimal::ZERO, Decimal::ZERO]);
            editor.drag(&Placement { matrix, offset }).unwrap();
        });
    }
}
