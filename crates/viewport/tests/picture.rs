//! Draws small scenes and looks at the pixels. Needs a graphics chip, or a program that stands in for one.
#![allow(clippy::unwrap_used, reason = "a test may stop")]

use std::sync::{Arc, LazyLock, Mutex};

use mesh::{Matrix, Placement, Vector};
use viewport::{
    Area, Camera, Covering, Face, FaceMode, Frame, HitKind, Ink, Instance, Layer, Look, Mark, Model, Picture, Renderer,
    Scene, Side, Stroke, StrokeRule, StrokeStyle, Tag, View,
};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NOTHING: [u8; 4] = [0; 4];

fn look() -> Look {
    let [front, back, unknown, held] = [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 1.0, 0.0]];
    Look { faces: FaceMode::Own, lit: false, strokes: Vec::new(), front, back, unknown, held }
}

fn view(camera: Camera, look: Look) -> View {
    let area = Area { x: 0.0, y: 0.0, width: 100.0, height: 80.0 };
    View { frame: Frame { camera, area }, look }
}

/// A square around a point, with its front towards the viewer in front.
fn square(middle: [f32; 3], half: f32, colour: [u8; 4], tag: u64) -> Face {
    let [x, y, z] = middle;
    let corner = |right: f32, down: f32| Vector([x + right * half, y + down * half, z]);
    // Down is positive, so this order goes counter-clockwise for the viewer.
    let corners = [corner(-1.0, -1.0), corner(-1.0, 1.0), corner(1.0, 1.0), corner(1.0, -1.0)];
    let side = Side::Known { clipped: true };
    Face { corners, normals: None, ink: Ink::Fixed(colour), side, mark: Mark::None, tag: Tag(tag) }
}

fn line(from: [f32; 3], to: [f32; 3]) -> Stroke {
    Stroke { ends: [Vector(from), Vector(to)], controls: None, ink: Ink::Edge, tag: Tag(0) }
}

fn style(layer: Layer, width: f32) -> StrokeStyle {
    StrokeStyle { layer, width, colour: None, lift: 0.001, rule: StrokeRule::Always, fade: None }
}

fn scene(faces: Vec<Face>, strokes: Vec<(Layer, Stroke)>) -> Scene {
    let mut model = Model { faces, ..Model::default() };
    strokes.into_iter().for_each(|(layer, stroke)| model.draw(layer, stroke));
    Scene { instances: vec![Instance::plain(Arc::new(model), RED, BLUE)] }
}

/// One for all: some drivers hang when a program opens the graphics chip several times at once.
static RENDERER: LazyLock<Mutex<Renderer>> = LazyLock::new(|| Mutex::new(pollster::block_on(Renderer::new()).unwrap()));

fn drawn(scene: &Scene, view: &View) -> Picture {
    let mut renderer = RENDERER.lock().unwrap_or_else(|failed| failed.into_inner());
    pollster::block_on(renderer.picture(scene, view)).unwrap()
}

fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * picture.width + x) * 4) as usize;
    picture.pixels[at..at + 4].try_into().unwrap()
}

#[test]
fn nearer_surfaces_cover_farther_ones_where_they_are() {
    let scene = scene(vec![square([10.0, 5.0, -3.0], 10.0, GREEN, 1), square([0.0, 0.0, 3.0], 20.0, RED, 2)], vec![]);
    let picture = drawn(&scene, &view(Camera::FRONT, look()));
    assert_eq!(pixel(&picture, 60, 45), GREEN, "right and below the middle");
    assert_eq!(pixel(&picture, 35, 25), RED);
    assert_eq!(pixel(&picture, 5, 5), NOTHING);
    let from_behind = drawn(&scene, &view(Camera::turned(180.0, 0.0), look()));
    assert_eq!(pixel(&from_behind, 40, 45), RED, "from behind the other one is nearer");
}

#[test]
fn pointing_finds_what_the_picture_shows() {
    let tags = [RED, GREEN, BLUE, [255, 255, 0, 255], [0, 255, 255, 255]];
    // Squares through each other, turned and stretched.
    let instances = (0u8..40).map(|at| {
        let near = |step: usize| (usize::from(at) * step % 41) as f64 - 20.0;
        let turn = Matrix::rotation(Vector([1.0, near(7), near(5)]), near(11) * 8.0);
        let placement = Placement { matrix: turn, offset: Vector([near(13), near(17), near(19)]) };
        let colour = usize::from(at) % tags.len();
        let model = Model { faces: vec![square([0.0; 3], 9.0, tags[colour], colour as u64)], ..Model::default() };
        Instance { placement: placement.to(), ..Instance::plain(Arc::new(model), RED, BLUE) }
    });
    let scene = Scene { instances: instances.collect() };
    // The same squares in one model, where a tree finds them.
    let faces = scene.instances.iter().flat_map(|instance| {
        let placed = |face: &Face| Face { corners: face.corners.map(|corner| instance.placement * corner), ..*face };
        instance.model.faces.iter().map(placed)
    });
    let one = Instance::plain(Arc::new(Model { faces: faces.collect(), ..Model::default() }), RED, BLUE);
    let together = Scene { instances: vec![one] };
    let view = view(Camera { scale: 1.3, ..Camera::turned(30.0, 25.0) }, look());
    let picture = drawn(&scene, &view);
    let (mut same, mut covered) = (0, 0);
    for (x, y) in (0..100).flat_map(|x| (0..80).map(move |y| (x, y))) {
        let at = |scene: &Scene| scene.face_at(&view, f64::from(x) + 0.5, f64::from(y) + 0.5, Covering::Every);
        let hit = at(&scene);
        assert_eq!(hit.map(|hit| hit.tag), at(&together).map(|hit| hit.tag));
        let shown = hit.map_or(NOTHING, |hit| tags[hit.tag.0 as usize]);
        covered += u32::from(shown != NOTHING);
        same += u32::from(shown == pixel(&picture, x, y));
    }
    assert!(covered > 2000, "{covered} pixels show something");
    // Only pixels on a border are a mixture.
    assert!(same > 8000 * 85 / 100, "{same} of 8000 pixels agree");
}

#[test]
fn backs_are_shown_as_the_mode_says() {
    let scene = scene(vec![square([0.0; 3], 20.0, [9, 9, 9, 255], 1)], vec![]);
    let shown = |turn: f64, faces: FaceMode, inverted: bool| {
        let mut scene = scene.clone();
        scene.instances[0].inverted = inverted;
        let view = view(Camera::turned(turn, 0.0), Look { faces, ..look() });
        let picked = scene.face_at(&view, 50.0, 40.0, Covering::Every).is_some();
        let colour = pixel(&drawn(&scene, &view), 50, 40);
        assert_eq!(picked, colour != NOTHING, "pointing and drawing agree");
        colour
    };
    assert_eq!(shown(0.0, FaceMode::Sides, false), GREEN);
    assert_eq!(shown(180.0, FaceMode::Sides, false), RED);
    assert_eq!(shown(0.0, FaceMode::Sides, true), RED);
    assert_eq!(shown(180.0, FaceMode::MarkedBack, false), RED);
    assert_eq!(shown(0.0, FaceMode::MarkedBack, false), [9, 9, 9, 255]);
    assert_eq!(shown(0.0, FaceMode::FrontOnly, false), [9, 9, 9, 255]);
    assert_eq!(shown(180.0, FaceMode::FrontOnly, false), NOTHING);
    assert_eq!(shown(180.0, FaceMode::FrontOnly, true), [9, 9, 9, 255]);
}

#[test]
fn a_mirrored_use_shows_its_front_if_it_says_so() {
    let mut scene = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![]);
    // A mirror from front to back leaves the corners where they are, but its surface now faces away.
    scene.instances[0].placement.matrix.0[2] = Vector([0.0, 0.0, -1.0]);
    let sides = view(Camera::FRONT, Look { faces: FaceMode::Sides, ..look() });
    assert_eq!(pixel(&drawn(&scene, &sides), 50, 40), GREEN, "corners still go counter-clockwise");
    scene.instances[0].inverted = true;
    assert_eq!(pixel(&drawn(&scene, &sides), 50, 40), RED);
}

#[test]
fn lines_have_their_width_whatever_the_scale() {
    let scene = scene(vec![], vec![(Layer::Edge, line([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]))]);
    for scale in [1.0, 3.0] {
        let look = Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() };
        let picture = drawn(&scene, &view(Camera { scale, ..Camera::FRONT }, look));
        let rows = (0..80).filter(|y| pixel(&picture, 50, *y) == BLUE).count();
        assert_eq!(rows, 4, "at scale {scale}");
    }
}

#[test]
fn conditional_lines_are_seen_while_their_controls_are_on_one_side() {
    let with = |second: [f32; 3]| {
        let controls = Some([Vector([-5.0, 5.0, 0.0]), Vector(second)]);
        let stroke = Stroke { controls, ..line([-10.0, 0.0, 0.0], [10.0, 0.0, 0.0]) };
        let rule = StrokeRule::Controls;
        let look = Look { strokes: vec![StrokeStyle { rule, ..style(Layer::Conditional, 4.0) }], ..look() };
        pixel(&drawn(&scene(vec![], vec![(Layer::Conditional, stroke)]), &view(Camera::FRONT, look)), 50, 40)
    };
    assert_eq!(with([5.0, 5.0, 0.0]), BLUE);
    assert_eq!(with([5.0, -5.0, 0.0]), NOTHING);
}

#[test]
fn surfaces_hide_lines_behind_them_but_not_on_them() {
    let on = line([-30.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
    let behind = line([-30.0, 10.0, 9.0], [30.0, 10.0, 9.0]);
    let scene = scene(vec![square([0.0; 3], 20.0, RED, 1)], vec![(Layer::Edge, on), (Layer::Edge, behind)]);
    let mut shown = view(Camera::FRONT, Look { strokes: vec![style(Layer::Edge, 4.0)], ..look() });
    let picture = drawn(&scene, &shown);
    assert_eq!(pixel(&picture, 50, 40), BLUE);
    assert_eq!(pixel(&picture, 50, 50), RED);
    assert_eq!(pixel(&picture, 25, 50), BLUE);
    let hits =
        |y: f64, covering| scene.strokes_at(&shown, [50.0, y], 3.0, &[HitKind::Stroke(Layer::Edge)], covering).len();
    let found = [hits(40.0, Covering::Every), hits(50.0, Covering::Every), hits(50.0, Covering::Nothing)];
    assert_eq!(found, [1, 0, 1]);
    shown.look.faces = FaceMode::Hidden;
    assert_eq!(pixel(&drawn(&scene, &shown), 50, 50), BLUE);
}

/// Points before, on and behind a square, and a line that leaves it.
fn table() -> Scene {
    let points = [[-10.0, 0.0, -5.0], [0.0, 0.0, 0.0], [10.0, 0.0, 5.0], [10.0, 5.0, 5.0], [30.0, 0.0, 5.0]];
    let dots = points.map(|at| (Layer::Point, line(at, at)));
    let lines = [(Layer::Edge, line(points[0], points[1])), (Layer::Edge, line(points[1], points[2]))];
    scene(vec![square([0.0; 3], 20.0, [9, 9, 9, 100], 1)], dots.into_iter().chain(lines).collect())
}

#[test]
fn a_rectangle_finds_what_is_all_inside_and_not_behind_something() {
    let (scene, view) = (table(), view(Camera::FRONT, look()));
    let found = |corners: [[f64; 2]; 2], kind: HitKind, covering: Covering| {
        scene.within(&view, corners, &[kind], covering).into_iter().map(|hit| hit.at[0]).collect::<Vec<_>>()
    };
    let (all, point, edge) = ([[100.0, 80.0], [0.0, 0.0]], HitKind::Stroke(Layer::Point), HitKind::Stroke(Layer::Edge));
    let sorted = |mut found: Vec<f64>| {
        found.sort_by(f64::total_cmp);
        found
    };
    assert_eq!(sorted(found(all, point, Covering::Every)), [-10.0, 0.0, 30.0]);
    assert_eq!(sorted(found(all, point, Covering::Opaque)), [-10.0, 0.0, 10.0, 10.0, 30.0]);
    assert_eq!(sorted(found(all, point, Covering::Nothing)).len(), 5);
    assert_eq!(found([[45.0, 35.0], [55.0, 45.0]], point, Covering::Every), [0.0]);
    assert_eq!(found(all, edge, Covering::Every), [-10.0], "one end of the other one is covered");
    assert_eq!(found([[45.0, 35.0], [100.0, 45.0]], edge, Covering::Nothing), [0.0], "one end is outside");
    assert_eq!(found(all, HitKind::Face, Covering::Every), [-20.0]);
    assert_eq!(found([[31.0, 0.0], [100.0, 80.0]], HitKind::Face, Covering::Every), [0.0; 0]);
    assert_eq!(scene.at_point(&view, Vector([10.0, 0.0, 5.0]), &[point, edge]).len(), 2);
    assert!(scene.face_at(&view, 50.0, 40.0, Covering::Opaque).is_none(), "one can see through it");
}
