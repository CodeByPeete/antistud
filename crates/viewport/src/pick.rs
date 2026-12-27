use mesh::{Placement, Vector};

use crate::View;
use crate::scene::{Face, FaceMode, Ink, Instance, Layer, Look, Scene, Side, Tag};

/// What was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitKind {
    /// A surface.
    Face,
    /// A stroke of this layer.
    Stroke(Layer),
}

/// Something under a point of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// What it belongs to.
    pub tag: Tag,
    /// What it is.
    pub kind: HitKind,
    /// Where exactly, in the part.
    pub at: Vector<f64>,
    /// How far away that is.
    pub depth: f64,
    /// How many pixels beside it the point is.
    pub distance: f64,
}

/// How much farther away something may be than the surface in front of it and still count as on it, in pixels.
const COVER: f64 = 1.5;

impl Scene {
    /// The surface a point of the picture shows. `sees` decides which tags count.
    pub fn face_at(&self, view: &View, x: f64, y: f64, sees: &dyn Fn(Tag) -> bool) -> Option<Hit> {
        if view.look.faces == FaceMode::Hidden {
            return None;
        }
        let mut nearest: Option<Hit> = None;
        self.each_face(view, |instance, face, corners| {
            let tag = instance.tag.unwrap_or(face.tag);
            let Some(depth) = depth_at(corners, x, y) else { return };
            if nearest.is_none_or(|hit| depth < hit.depth) && sees(tag) && is_seen(&view.look, instance, face, corners)
            {
                let flat = view.frame.unproject(x, y);
                let at = flat + view.frame.away() * depth;
                nearest = Some(Hit { tag, kind: HitKind::Face, at, depth, distance: 0.0 });
            }
        });
        nearest
    }

    /// The strokes of these layers within some pixels of a point, the nearest one first. What is behind a surface is
    /// left out, unless `through` is set.
    pub fn strokes_at(&self, view: &View, x: f64, y: f64, reach: f64, layers: &[Layer], through: bool) -> Vec<Hit> {
        let frame = &view.frame;
        let mut hits = Vec::new();
        for instance in self.instances.iter().filter(|instance| view.shows(instance)) {
            for layer in layers {
                for stroke in instance.model.layer(*layer) {
                    let [a, b] = stroke.ends.map(|end| frame.project((instance.placement * end).real()));
                    let (part, distance) = nearest_on_segment(a, b, x, y);
                    if distance > reach {
                        continue;
                    }
                    let [a, b] = stroke.ends.map(|end| (instance.placement * end).real());
                    let at = a.toward(b, part);
                    let depth = frame.project(at)[2];
                    let tag = instance.tag.unwrap_or(stroke.tag);
                    hits.push(Hit { tag, kind: HitKind::Stroke(*layer), at, depth, distance });
                }
            }
        }
        if !through && !hits.is_empty() {
            // A steep surface hides a stroke on it only if it is in front of the stroke itself, not of the pointer.
            hits.retain(|hit| !self.covers(view, hit.at));
        }
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.depth.total_cmp(&b.depth)));
        hits
    }

    /// Whether a surface hides a point of the part.
    pub fn covers(&self, view: &View, point: Vector<f64>) -> bool {
        let [x, y, depth] = view.frame.project(point).0;
        let margin = COVER / view.frame.camera.scale;
        self.face_at(view, x, y, &|_| true).is_some_and(|hit| hit.depth < depth - margin)
    }

    /// All corners of surfaces and ends of strokes, to find the size of what is seen.
    pub fn points(&self) -> impl Iterator<Item = Vector<f64>> {
        self.instances.iter().flat_map(|instance| {
            let faces = instance.model.faces.iter().flat_map(|face| face.corners);
            let edges = [Layer::Edge, Layer::Conditional].map(|layer| instance.model.layer(layer)).into_iter();
            let ends = edges.flatten().flat_map(|stroke| stroke.ends);
            faces.chain(ends).map(|point| (instance.placement * point).real())
        })
    }

    fn each_face(&self, view: &View, mut visit: impl FnMut(&Instance, &Face, &[Vector<f64>; 4])) {
        for instance in self.instances.iter().filter(|instance| view.shows(instance)) {
            let placement: Placement = instance.placement.to();
            for face in &instance.model.faces {
                let corners = face.corners.map(|corner| view.frame.project(placement * corner.real()));
                visit(instance, face, &corners);
            }
        }
    }
}

/// Whether the look shows this surface from here at all.
fn is_seen(look: &Look, instance: &Instance, face: &Face, [a, b, c, d]: &[Vector<f64>; 4]) -> bool {
    let clipped = instance.clipped && face.side == Side::Known { clipped: true };
    // A transparent surface is seen from both sides.
    let is_clear = match face.ink {
        Ink::Main => instance.main[3] < 255,
        Ink::Fixed([.., opacity]) => opacity < 255,
        Ink::Edge => false,
    };
    if look.faces != FaceMode::FrontOnly || !clipped || is_clear {
        return true;
    }
    // On the screen y points down, so corners that go counter-clockwise around the front have a negative area here.
    let area = (*c - *a).cross(*d - *b)[2] + (*b - *a).cross(*c - *a)[2];
    (area < 0.0) != instance.inverted
}

/// How far away a surface with corners on the screen is at a point, if it is there at all.
fn depth_at(corners: &[Vector<f64>; 4], x: f64, y: f64) -> Option<f64> {
    let [a, b, c, d] = corners;
    // Most surfaces are somewhere else.
    let outside = |axis: usize, value: f64| {
        corners.iter().all(|corner| corner[axis] < value) || corners.iter().all(|corner| corner[axis] > value)
    };
    if outside(0, x) || outside(1, y) {
        return None;
    }
    let one = |a: &Vector, b: &Vector, c: &Vector| {
        let cross = |p: &Vector, q: &Vector| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
        let (u, v, w) = (cross(b, c), cross(c, a), cross(a, b));
        let sum = u + v + w;
        let inside = (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0);
        (inside && sum != 0.0).then(|| (u * a[2] + v * b[2] + w * c[2]) / sum)
    };
    one(a, b, c).or_else(|| one(a, c, d))
}

/// The nearest place on a line on the screen, as a part of its length, and the distance to it.
fn nearest_on_segment(a: Vector, b: Vector, x: f64, y: f64) -> (f64, f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let part = if length > 0.0 { (((x - a[0]) * dx + (y - a[1]) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    (part, (a[0] + dx * part - x).hypot(a[1] + dy * part - y))
}
