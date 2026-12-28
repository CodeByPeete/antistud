//! What a view shows and how, from what the user chose.

use std::sync::Arc;

use ldraw::ShapeKind;
use mesh::{Bounds, Vector};
use viewport::{
    FaceMode, Frame, Ink, Instance, Layer, Look, Model, Pattern, Shadow, Stroke, StrokeColour, StrokeRule, StrokeStyle,
    Tag, View,
};

use super::Stage;
use crate::theme::Tone;
use crate::{Adding, Addition, Display, FaceStyle, LineStyle, Theme, Viewing};

/// Black lines are not quite black.
const BLACK: Tone = [0.02, 0.03, 0.04];
/// What is held where the part itself is yellow, and the lines on it.
const ON_YELLOW: [Tone; 2] = [[0.118, 0.353, 0.659], [1.0, 1.0, 1.0]];
/// Quads are nearly flat below the first number of degrees, and not allowed from the second one on.
const BENDS: [f32; 2] = [1.0, 3.0];
/// How far studs are apart, and the radius of a stud.
const STUDS: f64 = 20.0;
const STUD: f64 = 6.0;
/// How far guide lines go to each side.
const GUIDE: f32 = 1000.0;
/// Lines of a grid in space to each side.
const GRID_LINES: i32 = 20;

/// Whether everything is shown as if a conditional line was added, which has to be seen by its colour.
fn shows_conditionals(display: &Display, viewing: &Viewing) -> bool {
    let is_added = viewing.adding.as_ref().is_some_and(|adding| adding.what == Addition::Shape(ShapeKind::Conditional));
    display.lines == LineStyle::Conditional || is_added
}

impl Stage {
    /// Whether some view of these tells which conditional lines were seen before.
    pub(super) fn has_memory(viewing: &Viewing) -> bool {
        viewing.eyes.iter().any(|eye| shows_conditionals(&eye.display, viewing))
    }

    /// How a view looks. `eye` is its place in [`Viewing::eyes`].
    pub fn view(&self, frame: Frame, eye: usize, viewing: &Viewing, theme: &Theme) -> View {
        let display = &viewing.eyes[eye].display;
        let is_real = display.faces == FaceStyle::Real;
        let [held, on_held] = if self.is_yellow { ON_YELLOW } else { [theme.held, theme.on_held] };
        let faces = match display.faces {
            FaceStyle::Own => FaceMode::Own,
            FaceStyle::RandomShapes => FaceMode::RandomShapes,
            FaceStyle::RandomSubparts => FaceMode::RandomInstances,
            FaceStyle::Sides => FaceMode::Sides,
            FaceStyle::MarkedBack => FaceMode::MarkedBack,
            FaceStyle::FrontOnly => FaceMode::FrontOnly,
            FaceStyle::Flatness => FaceMode::Flatness,
            FaceStyle::Bulges => FaceMode::Bulges,
            FaceStyle::Real => FaceMode::Real,
            FaceStyle::Wireframe => FaceMode::Hidden,
        };
        let look = Look {
            faces,
            lit: display.lit,
            smooth: display.smooth || is_real,
            strokes: strokes(display, viewing, theme, [held, on_held]),
            front: theme.front,
            back: theme.back,
            unknown: theme.unknown,
            held,
            bends: BENDS,
            seen_from: if shows_conditionals(display, viewing) { self.seen_from.clone() } else { Vec::new() },
            backdrops: display.pictures,
            patterns: self.patterns(frame, display, theme),
            stereo: display.stereo && !is_real,
            density: 1.0,
        };
        let mut own = Model::default();
        if !is_real {
            self.guide(&mut own, frame, display, viewing, theme);
            if let Some(adding) = viewing.adding.as_ref().filter(|_| eye == viewing.active) {
                draw_adding(&mut own, adding);
            }
        }
        let own = (!own.is_empty()).then(|| Instance::plain(Arc::new(own), [0; 4], [0; 4]));
        View { frame, look, own: own.into_iter().collect() }
    }

    /// The baseplate under the part, and the grid behind it.
    fn patterns(&self, frame: Frame, display: &Display, theme: &Theme) -> Vec<Pattern> {
        let mut patterns = Vec::new();
        let colour = |opacity| {
            let [red, green, blue] = theme.ink;
            [red, green, blue, opacity]
        };
        let away = frame.away();
        if display.floor
            && let Some(Bounds { low, high }) = self.range
            && away[1].abs() > 0.05
        {
            let is_dark = theme.ink.iter().sum::<f32>() > 1.5;
            // The studs of the baseplate are where the part would be put onto them: its sides are between them.
            let side = |axis: usize| {
                let middle = f64::midpoint(low[axis], high[axis]);
                let start = (low[axis] / (STUDS / 2.0)).round() * (STUDS / 2.0);
                start + ((middle - start) / STUDS).round() * STUDS
            };
            let origin = Vector([side(0), high[1] + 0.02, side(2)]);
            let reach = (high[0] - low[0]).hypot(high[2] - low[2]) / 2.0;
            patterns.push(Pattern {
                origin,
                axes: [Vector::AXES[0], Vector::AXES[2]],
                step: STUDS,
                strong: 0,
                circles: STUD,
                colour: colour(0.24),
                fade: Some((reach * 1.7).max(75.0)),
                shadow: (away[1] > 0.0).then_some(Shadow {
                    range: [0, 2].map(|axis| [low[axis] - origin[axis] + 2.0, high[axis] - origin[axis] - 2.0]),
                    softness: 42_f64.sqrt(),
                    strength: if is_dark { 0.6 } else { 0.2 },
                }),
                is_before: away[1] < 0.0,
            });
        }
        if display.grid && !display.space_grid {
            let [right, up, _] = frame.camera.orientation.0;
            // Lines are 8 to 80 pixels apart, whatever the size of the part.
            let step = 10_f64.powf((8.0 / frame.camera.scale).log10().ceil()) * display.grid_scale.max(0.01);
            patterns.push(Pattern {
                origin: Vector::ZERO,
                axes: [right, up],
                step,
                strong: 10,
                circles: 0.0,
                colour: colour(0.18),
                fade: None,
                shadow: None,
                is_before: false,
            });
        }
        patterns
    }

    /// Grids through the handles, and lines along the axes on which something is moved without a pressed button.
    fn guide(&self, model: &mut Model, frame: Frame, display: &Display, viewing: &Viewing, theme: &Theme) {
        let pivot = viewing.handling.pivot(self.pivot);
        let origin = pivot.offset.drawn();
        let axes: [Vector<f32>; 3] = pivot.matrix.columns().map(|axis| axis.real().unit().unwrap_or_default().to());
        let mut draw = |axis: usize, middle: Vector<f32>, length: f32, opacity: f32| {
            let [red, green, blue] = theme.axes[axis].map(|part| (part * 255.0) as u8);
            let ends = [middle - axes[axis] * length, middle + axes[axis] * length];
            let ink = Ink::Fixed([red, green, blue, (opacity * 255.0) as u8]);
            model.draw(Layer::Guide, Stroke { ends, controls: None, ink, tag: Tag::default() });
        };
        if let Some(handle) = viewing.handling.instant {
            handle.axes().each().for_each(|axis| draw(axis, origin, GUIDE, 1.0));
        }
        if display.space_grid {
            let step = 10_f64.powf((10.0 / frame.camera.scale).log10().ceil().clamp(-3.0, 1.0)) as f32;
            let length = step * GRID_LINES as f32;
            for axis in 0..3 {
                for beside in [1, 2].map(|other| axes[(axis + other) % 3]) {
                    (-GRID_LINES..=GRID_LINES)
                        .for_each(|at| draw(axis, origin + beside * (step * at as f32), length, 0.35));
                }
                draw(axis, origin, length, 1.0);
            }
        }
    }
}

/// All layers from the lowest to the highest.
fn strokes(display: &Display, viewing: &Viewing, theme: &Theme, [held, on_held]: [Tone; 2]) -> Vec<StrokeStyle> {
    let fixed = |[red, green, blue]: Tone, opacity| StrokeColour::Fixed([red, green, blue, opacity]);
    let style = |layer, width, colour| StrokeStyle { layer, width, colour, rule: StrokeRule::Always, covered: 0.0 };
    let above = |layer, width, colour, covered| StrokeStyle { covered, ..style(layer, width, colour) };
    let is_real = display.faces == FaceStyle::Real;
    let shows_conditionals = shows_conditionals(display, viewing);
    let mut strokes = Vec::new();
    let is_wireframe = display.faces == FaceStyle::Wireframe;
    if is_wireframe || (display.borders && !is_real) {
        if is_wireframe || display.inner_borders {
            strokes.push(style(Layer::InnerBorder, 1.0, fixed(theme.border, 0.7)));
        }
        strokes.push(style(Layer::Border, 1.0, fixed(theme.border, 1.0)));
    }
    if display.logos {
        strokes.push(style(Layer::Logo, 1.5, fixed(theme.ink, 0.75)));
    }
    let width = viewing.line_width;
    let colour = match (display.lines, display.faces) {
        (LineStyle::Black, _) => fixed(BLACK, 1.0),
        (_, FaceStyle::RandomShapes) => StrokeColour::RandomShapes,
        (_, FaceStyle::RandomSubparts) => StrokeColour::RandomInstances,
        (_, FaceStyle::Wireframe) => fixed(theme.ink, 1.0),
        _ => StrokeColour::Own,
    };
    let edges = style(Layer::Edge, width, colour);
    let conditionals = style(Layer::Conditional, width, colour);
    if shows_conditionals {
        let memory = StrokeColour::Memory([theme.ink, theme.was_seen, theme.never_seen]);
        strokes.push(style(Layer::Edge, width.min(1.0), fixed(theme.ink, 0.3)));
        strokes.push(style(Layer::Conditional, width.max(2.0), memory));
    } else if width > 0.0 {
        match display.lines {
            LineStyle::AsSeen | LineStyle::Black | LineStyle::Conditional => {
                strokes.extend([StrokeStyle { rule: StrokeRule::Controls, ..conditionals }, edges]);
            }
            LineStyle::All => strokes.extend([conditionals, edges]),
            LineStyle::Edges => strokes.push(edges),
            LineStyle::Hidden => {}
        }
    }
    if is_real {
        return strokes;
    }
    if display.empty_subparts {
        strokes.push(style(Layer::Empty, 1.0, fixed(theme.ink, 1.0)));
    }
    strokes.push(style(Layer::Guide, 1.5, StrokeColour::Own));
    if display.lines != LineStyle::Hidden && width > 0.0 {
        strokes.push(style(Layer::Distance, 2.0, StrokeColour::Own));
    }
    if width > 0.0 {
        strokes.push(style(Layer::Angle, 2.0, StrokeColour::Own));
    }
    if display.points {
        let covered = if display.covered_points { 0.5 } else { 0.0 };
        strokes.push(above(Layer::Point, 5.0, fixed(theme.point, 1.0), covered));
    }
    let [red, green, blue] = theme.control;
    strokes.push(above(Layer::HeldControl, 3.0, fixed(theme.control, 1.0), 1.0));
    strokes.push(above(Layer::HeldSecondControl, 3.0, fixed([red / 2.0, green / 2.0, blue / 2.0], 1.0), 1.0));
    strokes.push(above(Layer::HeldBorder, 2.5, fixed(on_held, 1.0), 0.35));
    for layer in [Layer::Held, Layer::Preview] {
        strokes.push(above(layer, 7.0, fixed(on_held, 1.0), 1.0));
        strokes.push(above(layer, 4.0, fixed(held, 1.0), 1.0));
    }
    if display.control_points || shows_conditionals {
        strokes.push(above(Layer::Control, 5.0, fixed(theme.control, 1.0), 0.5));
    }
    strokes.push(above(Layer::HeldPoint, 10.0, fixed(on_held, 1.0), 1.0));
    strokes.push(above(Layer::HeldPoint, 7.0, fixed(held, 1.0), 1.0));
    strokes
}

/// Draws what is there of a shape that is on its way into the part, as if the next point was pressed here.
fn draw_adding(model: &mut Model, adding: &Adding) {
    let points: Vec<Vector<f32>> = adding.points.iter().chain(&adding.next).map(|point| point.drawn()).collect();
    let Addition::Shape(kind) = adding.what else { return };
    let pairs: &[[usize; 2]] = match (kind, points.len()) {
        (ShapeKind::Vertex, _) => &[],
        (ShapeKind::Triangle, 3) => &[[0, 1], [1, 2], [2, 0]],
        (ShapeKind::Quad, 3) => &[[0, 1], [1, 2]],
        (ShapeKind::Quad, 4) => &[[0, 1], [1, 2], [2, 3], [3, 0]],
        (ShapeKind::Protractor, 3) => &[[0, 1], [0, 2]],
        (_, 2..) => &[[0, 1]],
        _ => &[],
    };
    let stroke = |ends| Stroke { ends, controls: None, ink: Ink::Edge, tag: Tag::default() };
    for pair in pairs {
        model.draw(Layer::Preview, stroke(pair.map(|at| points[at])));
    }
    if kind == ShapeKind::Conditional {
        for (layer, control) in [Layer::HeldControl, Layer::HeldSecondControl].into_iter().zip(points.iter().skip(2)) {
            model.draw(layer, stroke([points[0], *control]));
        }
    }
    points.iter().for_each(|point| model.draw(Layer::HeldPoint, stroke([*point; 2])));
}
