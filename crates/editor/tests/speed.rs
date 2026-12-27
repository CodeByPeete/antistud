//! How long the usual actions take with the largest official part. Run with `--release -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::print_stdout, reason = "a test may stop and tell")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use decimal::Decimal;
use editor::{Editor, Stage, Step, Theme, Viewing};
use ldraw::Document;
use mesh::{Matrix, Placement, Vector};
use tools::{Selection, keyed};
use viewport::{Area, Covering, Frame, HitKind, Instance, Layer, Scene, Shot};

/// The quickest of some tries, as others may use the machine too.
fn best(name: &str, limit: Duration, mut work: impl FnMut()) {
    let time = (0..50).map(|_| {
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
    let quick = Duration::from_millis(1);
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
    let (width, height) = (1000.0, 800.0);
    let frame_of_view = Frame {
        camera: stage.fitting(viewing.eye().camera, width, height),
        area: Area { x: 0.0, y: 0.0, width, height },
    };
    let view = stage.view(frame_of_view, &viewing.eye().display, &viewing, &Theme::default());
    let points = [HitKind::Stroke(Layer::Point)];
    let [x, y] = [width / 2.0, height / 2.0];
    let hover = |scene: &Scene| scene.strokes_at(&view, [x, y], 8.0, &points, Covering::Every);
    best("point under the pointer, asked first", frame, || {
        let copy = |instance: &Instance| Instance { model: Arc::new((*instance.model).clone()), ..instance.clone() };
        assert!(!hover(&Scene { instances: stage.scene().instances.iter().map(copy).collect() }).is_empty());
    });
    best("point under the pointer", quick, || drop(hover(stage.scene())));
    best("surface under the pointer", quick, || {
        std::hint::black_box(stage.scene().face_at(&view, x, y, Covering::Every));
    });
    for kind in [points[0], HitKind::Face] {
        best("all in a rectangle", frame, || {
            assert!(stage.scene().within(&view, [[0.0; 2], [width, height]], &[kind], Covering::Every).len() > 20_000);
        });
    }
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

#[test]
#[ignore = "needs oracle/setup"]
fn large_parts_are_drawn_within_a_frame() {
    let mut renderer = pollster::block_on(viewport::Renderer::new()).unwrap();
    let mut editor = Editor::new();
    editor.set_palette(oracle::palette());
    let mut library = oracle::library();
    for (name, colour) in [("solid", 1), ("glass", 33)] {
        let document = Document::read(format!("1 {colour} 0 0 0 1 0 0 0 1 0 0 0 1 4510086c.dat").as_bytes());
        oracle::load(&mut library, &document);
        editor.update_library(|own| *own = library.clone());
        editor.open(name, None, document);
        let viewing = Viewing::default();
        let mut stage = Stage::default();
        assert!(stage.refresh(&editor, &viewing).is_empty());
        let (width, height) = (1440.0, 900.0);
        let camera = stage.fitting(viewing.eye().camera, width, height);
        let frame = Frame { camera, area: Area { x: 0.0, y: 0.0, width, height } };
        let view = stage.view(frame, &viewing.eye().display, &viewing, &Theme::default());
        best(&format!("draw in {name}"), Duration::from_millis(16), || {
            pollster::block_on(renderer.picture([1440, 900], &[Shot { scene: stage.scene(), view: &view }])).unwrap();
        });
    }
}
