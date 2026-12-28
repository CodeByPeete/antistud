mod look;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use decimal::Decimal;
use ldraw::{FileKey, LineId, Shape};
use mesh::{Bounds, Placement, Vector};
use tools::Axes;
use viewport::{Camera, Layer, Look, Scene};

use crate::painter::{Needs, Painter, Setup, Subject};
use crate::part::Drag;
use crate::{Editor, FaceStyle, Handle, Part, PartId, Viewing};

/// The pictures of a part, and what is where in them.
#[derive(Default)]
pub struct Stage {
    /// Surfaces that belong to a line without being written there: those of the solid body that it makes. Who
    /// calculates them puts them here before [`refresh`](Self::refresh).
    pub bodies: BTreeMap<LineId, Arc<[Shape]>>,
    painter: Painter,
    /// The part that is seen.
    pub(crate) part: Option<PartId>,
    scene: Scene,
    range: Option<Bounds>,
    /// Where the handles are.
    pivot: Placement<Decimal>,
    /// The axes on which something follows the pointer without a pressed button.
    guides: Axes,
    /// Whether the main colour is so yellow that something yellow can't be seen on it.
    is_yellow: bool,
    /// From where conditional lines were seen.
    seen_from: Vec<Vector<f32>>,
}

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
        let nothing = BTreeSet::new();
        // Views that show no part yet will show the one that is worked on.
        let eyes = || viewing.eyes.iter().filter(|eye| eye.part.is_none_or(|shown| shown == part.id()));
        let shows = |what: &dyn Fn(&crate::Display) -> bool| eyes().any(|eye| what(&eye.display));
        let setup = Setup {
            library: Arc::clone(editor.library()),
            palette: Arc::clone(editor.palette()),
            main: viewing.main,
            limit: viewing.data_limit,
            dims: viewing.sees_through,
            needs: Needs {
                borders: shows(&|display| display.borders || display.faces == FaceStyle::Wireframe),
                logos: shows(&|display| display.logos),
                bulges: shows(&|display| display.faces == FaceStyle::Bulges),
            },
        };
        let painting = self.painter.paint(&Subject {
            document: part.shown(),
            file: part.file(),
            selection: part.selection(),
            hidden: part.hidden(),
            preview: part.preview().unwrap_or(&nothing),
            bodies: &self.bodies,
            carry: part.drag.as_ref().filter(|_| part.answer().is_none()).and_then(Drag::carry),
            setup: &setup,
        });
        (self.part, self.scene, self.range) = (Some(part.id()), painting.scene, painting.range);
        self.pivot = editor.pivot_of(part);
        self.guides = part.drag.as_ref().and_then(|drag| drag.instant).map_or(Axes::NONE, Handle::axes);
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
        self.range.map(|range| range.size().0)
    }

    /// The camera that shows the whole part in a picture of this size, looking in the same direction as another one.
    pub fn fitting(&self, camera: Camera, width: f64, height: f64) -> Camera {
        // A part without surfaces and edges is as large as its points.
        let seen = [&Scene::SHAPES[..], &[Layer::Distance, Layer::Angle, Layer::Point]]
            .into_iter()
            .find_map(|layers| Bounds::around(self.scene.points(layers).map(|point| camera.orientation * point)));
        let Some(seen) = seen else { return camera };
        let [across, along, _] = seen.size().map(|size| size.max(1.0)).0;
        Camera {
            centre: camera.orientation.transposed() * seen.middle(),
            scale: 0.72 * (width / across).min(height / along),
            ..camera
        }
    }
}
