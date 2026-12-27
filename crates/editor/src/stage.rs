use std::collections::BTreeSet;

use ldraw::FileKey;
use mesh::Vector;
use viewport::{Camera, FaceMode, Frame, Layer, Look, Scene, StrokeRule, StrokeStyle, View};

use crate::{Display, Editor, FaceStyle, LineStyle, Painter, Subject, Theme, Viewing};

/// The pictures of the part that is worked on, and what is where in them.
#[derive(Default)]
pub struct Stage {
    painter: Painter,
    scene: Scene,
}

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
            hidden: part.hidden(),
            preview: answer.map_or(&nothing, |answer| &answer.changed),
            borders: viewing.eyes.iter().any(|eye| eye.display.faces == FaceStyle::Wireframe),
            dims: viewing.sees_through,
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
                rule: if display.lines == LineStyle::All { StrokeRule::Always } else { StrokeRule::Controls },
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
}
