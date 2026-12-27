use std::collections::BTreeSet;

use ldraw::{FileKey, LineId, Point, flatten_lines};
use mesh::Vector;
use viewport::{Camera, Covering, FaceMode, Frame, HitKind, Layer, Look, Scene, StrokeRule, StrokeStyle, Tag, View};

use crate::{Aim, Display, Editor, FaceStyle, LineStyle, Painter, Subject, Theme, Viewing};

/// The pictures of the part that is worked on, and what is where in them.
#[derive(Default)]
pub struct Stage {
    painter: Painter,
    scene: Scene,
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

impl Target {
    /// The point, if it is one.
    pub fn point(self) -> Option<Point> {
        if let Self::Point(point) = self { Some(point) } else { None }
    }
}

/// How near the pointer has to be to a point or an edge, in pixels.
const REACH: f64 = 8.0;

impl Stage {
    /// Brings the pictures up to date for everything that some view shows. Answers with the files that have to be
    /// loaded to show the rest.
    pub fn refresh(&mut self, editor: &Editor, viewing: &Viewing) -> BTreeSet<FileKey> {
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
            main: viewing.main,
            selection: part.selection(),
            hidden: &part.hidden,
            preview: answer.map_or(&nothing, |answer| &answer.changed),
            borders: viewing.eyes.iter().any(|eye| eye.display.faces == FaceStyle::Wireframe),
        });
        self.scene = painting.scene;
        painting.not_loaded
    }

    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// How wide, high and deep it all is. Nothing if there is nothing.
    pub fn size(&self) -> Option<[f64; 3]> {
        let points = self.scene.points().map(|Vector(point)| [point, point]);
        let around = points.reduce(|[low, high], [point, _]| {
            [[0, 1, 2].map(|at| low[at].min(point[at])), [0, 1, 2].map(|at| high[at].max(point[at]))]
        });
        around.map(|[low, high]| [0, 1, 2].map(|at| high[at] - low[at]))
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
    pub fn view(&self, frame: Frame, display: &Display, viewing: &Viewing, theme: &Theme) -> View {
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
        if display.faces == FaceStyle::Wireframe {
            strokes.extend([Layer::InnerBorder, Layer::Border].map(|layer| style(layer, 1.0, opaque(theme.ink))));
        }
        if display.lines != LineStyle::Hidden {
            strokes.push(style(Layer::Edge, viewing.line_width, None));
            strokes.push(StrokeStyle {
                rule: StrokeRule::Controls,
                ..style(Layer::Conditional, viewing.line_width, None)
            });
        }
        strokes.push(style(Layer::Measure, 1.5, opaque(theme.ink)));
        strokes.push(style(Layer::HeldBorder, 1.5, opaque(theme.on_held)));
        for (layer, width) in [(Layer::Held, 3.0), (Layer::Preview, 3.0)] {
            strokes.push(StrokeStyle { lift: 0.003, ..style(layer, width, opaque(theme.held)) });
        }
        if display.points {
            strokes.push(StrokeStyle { lift: 0.004, ..style(Layer::Point, 5.0, opaque(theme.ink)) });
        }
        strokes.push(StrokeStyle { lift: 1.0, ..style(Layer::HeldPoint, 9.0, opaque(theme.held)) });
        let faces = match display.faces {
            FaceStyle::Sides => FaceMode::Sides,
            FaceStyle::MarkedBack => FaceMode::MarkedBack,
            FaceStyle::FrontOnly => FaceMode::FrontOnly,
            FaceStyle::Wireframe => FaceMode::Hidden,
            _ => FaceMode::Own,
        };
        let look = Look {
            faces,
            lit: display.lit,
            strokes,
            front: theme.front,
            back: theme.back,
            unknown: theme.unknown,
            held: theme.held,
        };
        View { frame, look }
    }

    /// What is under a point of a view.
    pub fn target(&self, editor: &Editor, view: &View, x: f64, y: f64, aim: Aim) -> Option<Target> {
        let line = |tag: Tag| LineId::from_number(tag.0);
        match aim {
            Aim::Points => {
                let hit = *self
                    .scene
                    .strokes_at(view, [x, y], REACH, &[HitKind::Stroke(Layer::Point)], Covering::Every)
                    .first()?;
                nearest_point(editor, line(hit.tag), hit.at).map(Target::Point)
            }
            Aim::Edges => {
                let layers = [Layer::Edge, Layer::Conditional].map(HitKind::Stroke);
                let hit = *self.scene.strokes_at(view, [x, y], REACH, &layers, Covering::Every).first()?;
                Some(Target::Line(line(hit.tag)))
            }
            Aim::Faces | Aim::Subparts => {
                let hit = self.scene.face_at(view, x, y, Covering::Every)?;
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
