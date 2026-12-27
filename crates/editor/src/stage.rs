use std::collections::BTreeSet;

use ldraw::{Colour, FileKey, LineId, Point, flatten_lines};
use mesh::Vector;
use viewport::{Camera, FaceMode, Frame, Layer, Look, Scene, StrokeRule, StrokeStyle, Tag, View};

use crate::{Editor, Painter, Subject};

/// The pictures of the part that is worked on, and what is where in them.
#[derive(Default)]
pub struct Stage {
    painter: Painter,
    scene: Scene,
    /// What is shown.
    pub display: Display,
}

/// How surfaces are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FaceStyle {
    /// In their own colours.
    #[default]
    Own,
    /// Front and back in two colours.
    Sides,
    /// Backs in red.
    MarkedBack,
    /// Only fronts.
    FrontOnly,
    /// Not at all, with their borders instead.
    Wireframe,
}

/// What is shown of a part, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// How surfaces are shown.
    pub faces: FaceStyle,
    /// Whether edges are shown.
    pub edges: bool,
    /// Whether all points are shown.
    pub points: bool,
    /// What the main colour looks like.
    pub main: Colour,
}

impl Default for Display {
    fn default() -> Self {
        Self { faces: FaceStyle::Own, edges: true, points: false, main: Colour::Code(7) }
    }
}

/// The colours that belong to the screen and not to the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Lines and points that must be seen on the background.
    pub ink: [f32; 3],
    /// What is held or about to happen.
    pub held: [f32; 3],
    /// Lines on held surfaces.
    pub on_held: [f32; 3],
}

/// What the pointer is looking for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Aim {
    /// Points.
    #[default]
    Points,
    /// Edges and conditional lines.
    Edges,
    /// Surfaces.
    Faces,
    /// Used files.
    Subparts,
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    /// A point of the part or one of its files.
    Point(Point),
    /// A line of the part.
    Line(LineId),
    /// A shape that comes with a reference, see [`Placed::inside`](ldraw::Placed::inside).
    Inside(LineId, u32),
}

/// How near the pointer has to be to a point or an edge, in pixels.
const REACH: f64 = 8.0;

impl Stage {
    /// Brings the pictures up to date. Answers with the files that have to be loaded to show the rest.
    pub fn refresh(&mut self, editor: &Editor) -> BTreeSet<FileKey> {
        let Some(part) = editor.part() else {
            self.scene = Scene::default();
            return BTreeSet::new();
        };
        let answer = part.answer();
        let nothing = BTreeSet::new();
        let painting = self.painter.paint(&Subject {
            document: answer.map_or(part.document(), |answer| &answer.document),
            file: part.file(),
            library: editor.library(),
            palette: editor.palette(),
            main: self.display.main,
            selection: part.selection(),
            hidden: &part.hidden,
            preview: answer.map_or(&nothing, |answer| &answer.changed),
            borders: self.display.faces == FaceStyle::Wireframe,
        });
        self.scene = painting.scene;
        painting.not_loaded
    }

    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// The camera that shows the whole part in a picture of this size, looking in the same direction as another one.
    pub fn fitting(&self, camera: Camera, width: f64, height: f64) -> Camera {
        let around = |axis: Vector| {
            let along = self.scene.points().map(|point| axis.dot(point));
            along.fold(None, |range, at| {
                let (low, high) = range.unwrap_or((at, at));
                Some((at.min(low), at.max(high)))
            })
        };
        let [right, up, away] = camera.orientation.0;
        let (Some(across), Some(along), Some(deep)) = (around(right), around(up), around(away)) else { return camera };
        let middle = |(low, high): (f64, f64)| f64::midpoint(low, high);
        let size = |(low, high): (f64, f64)| (high - low).max(1.0);
        Camera {
            centre: right * middle(across) + up * middle(along) + away * middle(deep),
            scale: 0.72 * (width / size(across)).min(height / size(along)),
            ..camera
        }
    }

    /// How a view looks.
    pub fn view(&self, frame: Frame, theme: &Theme) -> View {
        let opaque = |[red, green, blue]: [f32; 3]| Some([red, green, blue, 1.0]);
        let style = |layer, width, colour| StrokeStyle {
            layer,
            width,
            colour,
            lift: 0.0015,
            rule: StrokeRule::Always,
            fade: None,
        };
        let mut strokes = Vec::new();
        if self.display.faces == FaceStyle::Wireframe {
            strokes.extend([Layer::InnerBorder, Layer::Border].map(|layer| style(layer, 1.0, opaque(theme.ink))));
        }
        if self.display.edges {
            strokes.push(style(Layer::Edge, 1.5, None));
            strokes.push(StrokeStyle { rule: StrokeRule::Controls, ..style(Layer::Conditional, 1.5, None) });
        }
        strokes.push(style(Layer::Measure, 1.5, opaque(theme.ink)));
        strokes.push(style(Layer::HeldBorder, 1.5, opaque(theme.on_held)));
        for (layer, width) in [(Layer::Held, 3.0), (Layer::Preview, 3.0)] {
            strokes.push(StrokeStyle { lift: 0.003, ..style(layer, width, opaque(theme.held)) });
        }
        if self.display.points {
            strokes.push(StrokeStyle { lift: 0.004, ..style(Layer::Point, 5.0, opaque(theme.ink)) });
        }
        strokes.push(StrokeStyle { lift: 1.0, ..style(Layer::HeldPoint, 9.0, opaque(theme.held)) });
        let faces = match self.display.faces {
            FaceStyle::Own => FaceMode::Own,
            FaceStyle::Sides => FaceMode::Sides,
            FaceStyle::MarkedBack => FaceMode::MarkedBack,
            FaceStyle::FrontOnly => FaceMode::FrontOnly,
            FaceStyle::Wireframe => FaceMode::Hidden,
        };
        let look = Look {
            faces,
            lit: true,
            strokes,
            front: [0.2, 0.62, 0.36],
            back: [0.8, 0.22, 0.18],
            unknown: [0.25, 0.42, 0.8],
            held: theme.held,
        };
        View { frame, look }
    }

    /// What is under a point of a view.
    pub fn target(&self, editor: &Editor, view: &View, x: f64, y: f64, aim: Aim) -> Option<Target> {
        let line = |tag: Tag| LineId::from_number(tag.0);
        match aim {
            Aim::Points => {
                let hit = *self.scene.strokes_at(view, x, y, REACH, &[Layer::Point], false).first()?;
                nearest_point(editor, line(hit.tag), hit.at).map(Target::Point)
            }
            Aim::Edges => {
                let layers = [Layer::Edge, Layer::Conditional];
                let hit = *self.scene.strokes_at(view, x, y, REACH, &layers, false).first()?;
                Some(Target::Line(line(hit.tag)))
            }
            Aim::Faces | Aim::Subparts => {
                let hit = self.scene.face_at(view, x, y, &|_| true)?;
                Some(Target::Line(line(hit.tag)))
            }
        }
    }
}

/// The exact point of a line, or of the file it refers to, that is nearest to one on the screen.
fn nearest_point(editor: &Editor, line: LineId, at: Vector) -> Option<Point> {
    let part = editor.part()?;
    let flattened = flatten_lines(part.document(), part.file(), editor.library(), &|id| id == line);
    let points = flattened.shapes.iter().flat_map(|placed| placed.shape.points().iter().copied());
    points.min_by(|a, b| {
        let distance = |point: &Point| (point.real() - at).length();
        distance(a).total_cmp(&distance(b))
    })
}
