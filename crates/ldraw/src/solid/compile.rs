use std::collections::HashMap;

use decimal::Decimal;
use mesh::{Placement, Reduction, Sweep, Triangle, Vector};

use super::{Extrusion, Form, Operation, Setting, Solid, swept};
use crate::{Colour, Document, LineId, Meaning, Shape, ShapeKind};

/// Bodies are calculated in thousandths of a unit, which is what the tolerances in files refer to.
const FINE: f64 = 1000.0;
/// The most segments of a full circle in a [`Detail::Draft`].
const DRAFT_SEGMENTS: u8 = 12;

/// Where a surface of a body comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    /// Its colour.
    pub colour: Colour,
    /// The line that made the body it belonged to first.
    pub line: LineId,
}

/// How exactly bodies are calculated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Fast, for following a movement: round bodies have few segments.
    Draft,
    /// As the file says.
    Full,
}

/// A body that a file shows with `0 !LPE CSG_COMPILE`.
#[derive(Clone, Debug)]
pub struct Compiled {
    /// The line that shows it.
    pub line: LineId,
    body: mesh::Solid<Origin>,
    /// Nothing if the file wants the triangles as they come from the calculation.
    reduction: Option<Reduction>,
}

impl Compiled {
    /// Its triangles as they come from the calculation; for each is known where it comes from.
    pub fn triangles(&self) -> impl Iterator<Item = (Triangle, Origin)> {
        self.body.triangles().map(|(corners, origin)| (corners.map(rough), origin))
    }

    /// Its triangles for the part file: as few as possible, unless the file doesn't want that.
    pub fn reduced(&self) -> Vec<(Triangle, Colour)> {
        let body = self.body.marked(|origin| origin.colour);
        let triangles = match &self.reduction {
            Some(reduction) => reduction.triangles(&body),
            None => body.triangles().collect(),
        };
        triangles.into_iter().map(|(corners, colour)| (corners.map(rough), colour)).collect()
    }
}

fn rough(point: Vector) -> Vector {
    point * (1.0 / FINE)
}

/// Calculates the solid bodies of a file from its first line to its last. Names belong to this file only; a name that
/// is used again stands for the newer body from there on. Lines with unknown names make nothing.
pub fn compile(document: &Document, detail: Detail) -> Vec<Compiled> {
    let lines: Vec<_> = document.lines().collect();
    let settings = lines.iter().filter_map(|line| match line.meaning() {
        Meaning::Solid(solid) => match &**solid {
            Solid::Setting(setting) => Some(*setting),
            _ => None,
        },
        _ => None,
    });
    // How triangles are reduced is settled for the whole file.
    let mut reduction = Some(Reduction { join: 0.1, gap: 0.1, straightness: 0.9999 });
    for setting in settings {
        match (setting, &mut reduction) {
            (Setting::Raw, _) => reduction = None,
            (Setting::JoinDistance(value), Some(reduction)) => reduction.join = value,
            (Setting::GapDistance(value), Some(reduction)) => reduction.gap = value,
            (Setting::Straightness(value), Some(reduction)) => reduction.straightness = value,
            _ => {}
        }
    }
    let mut compiled = Vec::new();
    let mut bodies: HashMap<&str, mesh::Solid<Origin>> = HashMap::new();
    let (mut segments, mut tolerance, mut extrusion) = (16, 1e-3, Extrusion::default());
    for (at, line) in lines.iter().enumerate() {
        let Meaning::Solid(solid) = line.meaning() else { continue };
        let place = |placement: &Placement<Decimal>| {
            let placement = placement.to::<f64>();
            Placement { offset: placement.offset * FINE, ..placement }
        };
        match &**solid {
            Solid::Setting(Setting::Quality(value)) => segments = *value,
            Solid::Setting(Setting::PlaneDistance(value)) => tolerance = *value,
            Solid::Setting(Setting::Extrusion(value)) => extrusion = *value,
            Solid::Setting(_) => {}
            Solid::Body { form, name, colour, placement } => {
                let own = Origin { colour: *colour, line: line.id() };
                let segments =
                    usize::from(if detail == Detail::Draft { segments.min(DRAFT_SEGMENTS) } else { segments });
                let body = match form {
                    Form::Cuboid => mesh::Solid::cuboid(Vector([FINE; 3]), own),
                    Form::Quad => mesh::Solid::cuboid(Vector([FINE, 0.5, FINE]), own),
                    Form::Ellipsoid => mesh::Solid::ball(segments, FINE, own),
                    Form::RingedEllipsoid => mesh::Solid::ringed_ball(segments, FINE, own),
                    Form::Cylinder => mesh::Solid::cone(segments, [FINE; 2], FINE, own),
                    Form::Circle => mesh::Solid::cone(segments, [FINE; 2], 1.0, own),
                    Form::Cone => mesh::Solid::cone(segments, [0.0, FINE], FINE, own),
                    Form::Mesh | Form::Extrusion => {
                        let shapes = following(lines[at + 1..].iter().map(|line| line.meaning()), *form);
                        let mut faces = surfaces(&shapes, own);
                        if *form == Form::Extrusion {
                            // Lines that make no sense as paths and shapes make nothing.
                            let swept = swept(shapes, &extrusion.into()).unwrap_or_default();
                            faces.extend(swept.faces.into_iter().map(|corners| (corners, own)));
                        }
                        mesh::Solid::new(faces.into_iter().flat_map(|(corners, origin)| flat(corners, origin)))
                    }
                };
                bodies.insert(name, body.placed(&place(placement)));
            }
            Solid::Copy { source, name, colour, placement } => {
                let Some(body) = bodies.get(&**source) else { continue };
                let copy = body.placed(&place(placement)).marked(|origin| Origin {
                    colour: if origin.colour == Colour::MAIN { *colour } else { origin.colour },
                    line: line.id(),
                });
                bodies.insert(name, copy);
            }
            Solid::Combine { operation, sources: [a, b], name } => {
                let (Some(a), Some(b)) = (bodies.get(&**a), bodies.get(&**b)) else { continue };
                let body = match operation {
                    Operation::Union => a.union(b, tolerance),
                    Operation::Difference => a.difference(b, tolerance),
                    Operation::Intersection => a.intersection(b, tolerance),
                };
                match body {
                    Some(body) => bodies.insert(name, body),
                    None => bodies.remove(&**name),
                };
            }
            Solid::Compile(name) => {
                let body = bodies.get(&**name);
                compiled.extend(body.map(|body| Compiled { line: line.id(), body: body.clone(), reduction }));
            }
        }
    }
    compiled
}

/// The shapes that belong to a body made of the lines after it. Commands for bodies may come first; between shapes
/// only lines without a meaning for the part may stand.
fn following<'a>(lines: impl Iterator<Item = &'a Meaning>, form: Form) -> Vec<&'a Shape> {
    let mut shapes = Vec::new();
    for meaning in lines.skip_while(|meaning| matches!(meaning, Meaning::Solid(_))) {
        let (shape, is_textured) = match meaning {
            Meaning::Shape(shape) => (shape, false),
            Meaning::Textured(inner) => match &**inner {
                Meaning::Shape(shape) => (shape, true),
                _ => continue,
            },
            Meaning::Reference(_) | Meaning::Facing(_) | Meaning::InvertNext | Meaning::Backdrop(_) => break,
            Meaning::Solid(_) => break,
            _ => continue,
        };
        match shape.kind() {
            ShapeKind::Triangle | ShapeKind::Quad => shapes.push(&**shape),
            ShapeKind::Line if form == Form::Extrusion => shapes.push(&**shape),
            ShapeKind::Vertex => {}
            _ if is_textured => {}
            _ => break,
        }
    }
    shapes
}

/// The triangles and quads among shapes.
fn surfaces(shapes: &[&Shape], own: Origin) -> Vec<(Vec<Vector>, Origin)> {
    let faces = shapes.iter().filter(|shape| shape.kind().is_face());
    let face = |shape: &&&Shape| {
        let origin = if shape.colour == Colour::MAIN { own } else { Origin { colour: shape.colour, ..own } };
        (shape.points().iter().map(|point| point.real()).collect(), origin)
    };
    faces.map(|shape| face(&shape)).collect()
}

/// Halves of surfaces with four corners, which don't have to be flat, in the units of the calculation.
fn flat(corners: Vec<Vector>, origin: Origin) -> impl Iterator<Item = (Vec<Vector>, Origin)> {
    let halves = match corners[..] {
        [a, b, c, d] => vec![vec![a, b, c], vec![c, d, a]],
        _ => vec![corners],
    };
    halves.into_iter().map(move |corners| (corners.into_iter().map(|corner| corner * FINE).collect(), origin))
}

impl From<Extrusion> for Sweep {
    fn from(from: Extrusion) -> Self {
        let [longest, curve, centre, turn] =
            [from.segment_length, from.curve, from.centre, from.rotation].map(Decimal::to_f64);
        Self {
            longest,
            changes: from.transitions,
            curve,
            centre,
            crease: 180.0,
            turn,
            widened: from.compensated,
            inverted: from.inverted,
        }
    }
}
