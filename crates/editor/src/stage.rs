mod look;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{FileKey, LineId, Point, Shape, flatten_lines};
use mesh::{Placement, Vector};
use viewport::{Camera, Covering, HitKind, Layer, Look, Scene, Tag, View};

use crate::{Aim, Editor, FaceStyle, Needs, Painter, Part, Subject, Viewing};

/// The pictures of a part, and what is where in them.
#[derive(Default)]
pub struct Stage {
    /// Surfaces that belong to a line without being written there: those of the solid body that it makes. Who
    /// calculates them puts them here before [`refresh`](Self::refresh).
    pub bodies: BTreeMap<LineId, Arc<[Shape]>>,
    painter: Painter,
    scene: Scene,
    range: Option<[Vector; 2]>,
    /// Where the handles are.
    pivot: Placement<Decimal>,
    /// Whether the main colour is so yellow that something yellow can't be seen on it.
    is_yellow: bool,
    /// From where conditional lines were seen.
    seen_from: Vec<Vector<f32>>,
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
    /// Brings the pictures of the part that is worked on up to date for everything that some view shows. Answers with
    /// the files that have to be loaded to show the rest.
    pub fn refresh(&mut self, editor: &Editor, viewing: &Viewing) -> BTreeSet<FileKey> {
        match editor.part() {
            Some(part) => self.refresh_part(editor, part, viewing),
            None => {
                *self = Self::default();
                BTreeSet::new()
            }
        }
    }

    /// The same for one of the open parts.
    pub fn refresh_part(&mut self, editor: &Editor, part: &Part, viewing: &Viewing) -> BTreeSet<FileKey> {
        let answer = part.answer();
        let nothing = BTreeSet::new();
        let shows = |what: &dyn Fn(&crate::Display) -> bool| viewing.eyes.iter().any(|eye| what(&eye.display));
        let painting = self.painter.paint(&Subject {
            document: answer.map_or(part.document(), |answer| &answer.document),
            file: part.file(),
            library: editor.library(),
            palette: editor.palette(),
            main: viewing.main,
            selection: part.selection(),
            hidden: &part.hidden,
            preview: answer.map_or(&nothing, |answer| &answer.changed),
            bodies: &self.bodies,
            limit: viewing.data_limit,
            needs: Needs {
                borders: shows(&|display| display.borders || display.faces == FaceStyle::Wireframe),
                logos: shows(&|display| display.logos),
                bulges: shows(&|display| display.faces == FaceStyle::Bulges),
            },
        });
        (self.scene, self.range) = (painting.scene, painting.range);
        self.pivot = editor.pivot();
        let [red, green, blue, _] = editor.palette().surface(viewing.main).unwrap_or_default();
        self.is_yellow = red > 200 && green > 150 && blue < 130;
        painting.not_loaded
    }

    /// Remembers from where the part was looked at, for views that tell which conditional lines were seen so far. Call
    /// it for the views of the part before they are drawn.
    pub fn look_around(&mut self, viewing: &Viewing, cameras: impl Iterator<Item = Camera>) {
        /// The square of the smallest distance between two directions: about two degrees.
        const NEAR: f32 = 0.001;
        if !Self::has_memory(viewing) {
            self.seen_from.clear();
            return;
        }
        for camera in cameras {
            let direction: Vector<f32> = camera.orientation[2].to();
            let distance = |other: &Vector<f32>| (*other - direction).dot(*other - direction);
            if self.seen_from.iter().all(|other| distance(other) > NEAR) {
                if self.seen_from.len() == Look::MEMORY {
                    // The one that differs least from the one before it is missed least.
                    let gap = |at: &usize| 1.0 - self.seen_from[*at].dot(self.seen_from[*at - 1]);
                    let least = (1..Look::MEMORY).min_by(|a, b| gap(a).total_cmp(&gap(b)));
                    least.map(|at| self.seen_from.remove(at));
                }
                self.seen_from.push(direction);
            }
        }
    }

    /// Everything that can be seen.
    pub const fn scene(&self) -> &Scene {
        &self.scene
    }

    /// How wide, high and deep it all is. Nothing if there is nothing.
    pub fn size(&self) -> Option<[f64; 3]> {
        self.range.map(|[low, high]| (high - low).0)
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
