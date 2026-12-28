//! Where the handles are: finding a good place and good directions for them.
//!
//! A pivot is a [`Placement`] whose offset is the place and whose columns are the directions of x, y and z.

use std::collections::BTreeMap;

use decimal::Decimal;
use ldraw::{Placed, Point, ShapeKind};
use mesh::{Matrix, Placement, Scalar, Vector, VertexKey, nearest_on_segment, nearest_on_triangle};

use crate::Selection;

/// The shapes among which the nearest one is looked for. Of each kind only the selected ones count, if there are any.
#[derive(Clone, Copy, Debug)]
pub struct Surroundings<'a> {
    /// Everything the part draws.
    pub shapes: &'a [Placed],
    /// What is selected.
    pub selection: &'a Selection,
}

/// The kinds that are looked at together, the first ones first.
const EDGED: [&[ShapeKind]; 4] = [
    &[ShapeKind::Line, ShapeKind::Distance],
    &[ShapeKind::Triangle, ShapeKind::Protractor],
    &[ShapeKind::Quad],
    &[ShapeKind::Conditional],
];

impl<'a> Surroundings<'a> {
    fn of(&self, kinds: &'static [ShapeKind]) -> impl Iterator<Item = &'a Placed> {
        let selection = self.selection;
        let of_kind = self.shapes.iter().filter(move |placed| kinds.contains(&placed.shape.kind()));
        let any = of_kind.clone().any(|placed| selection.holds(placed));
        of_kind.filter(move |placed| !any || selection.holds(placed))
    }

    /// The nearest point.
    pub fn point(&self, to: Point) -> Option<Point> {
        let selected = self.selection.points.values().copied();
        let all = self.shapes.iter().flat_map(|placed| placed.shape.points().iter().copied());
        nearest(selected.map(|point| (point, point)), to).or_else(|| nearest(all.map(|point| (point, point)), to))
    }

    /// The nearest edge: a line or a side of a surface.
    pub fn edge(&self, to: Point) -> Option<[Point; 2]> {
        let edges = EDGED.into_iter().flat_map(|kinds| self.of(kinds)).flat_map(|placed| placed.shape.sides());
        let real = to.real();
        nearest(edges.map(|edge| (edge, nearest_on_segment(real, edge.map(Vector::real)))), to)
    }

    /// The nearest surface.
    pub fn face(&self, to: Point) -> Option<&'a Placed> {
        let faces = [&[ShapeKind::Triangle][..], &[ShapeKind::Quad]].into_iter().flat_map(|kinds| self.of(kinds));
        let real = to.real();
        nearest(faces.map(|placed| (placed, on_face(real, placed.shape.points().iter().map(|p| p.real())))), to)
    }

    /// The common direction of all surfaces that have every one of these points.
    pub fn normal(&self, at: &[Point]) -> Option<Point> {
        let keys = |points: &[Point]| points.iter().map(|point| VertexKey::new(*point)).collect::<Vec<_>>();
        let wanted = keys(at);
        let beside = self.shapes.iter().filter(|placed| {
            let has = keys(placed.shape.points());
            placed.shape.kind().is_face() && wanted.iter().all(|key| has.contains(key))
        });
        beside.filter_map(normal).fold(Point::ZERO, |sum, normal| sum + normal).unit()
    }
}

/// The first of some things whose point is nearest to another one.
fn nearest<T, S: Scalar>(things: impl Iterator<Item = (T, Vector<S>)>, to: Point) -> Option<T> {
    let to = to.real();
    let measured = things.map(|(thing, at)| (thing, (at.real() - to).length()));
    measured.min_by(|(_, a), (_, b)| a.total_cmp(b)).map(|(thing, _)| thing)
}

/// The nearest point on a surface.
fn on_face<S: Scalar>(to: Vector<S>, corners: impl Iterator<Item = Vector<S>>) -> Vector<S> {
    let corners: Vec<_> = corners.collect();
    match corners[..] {
        [a, b, c] => nearest_on_triangle(to, [a, b, c]),
        [a, b, c, d] => {
            let halves = [[a, b, c], [c, d, a]].map(|half| nearest_on_triangle(to, half));
            let distance = |point: Vector<S>| (to - point).dot(to - point);
            if distance(halves[1]) < distance(halves[0]) { halves[1] } else { halves[0] }
        }
        _ => to,
    }
}

/// The surface that is met first by somebody who looks along a line from far away, and where that is.
pub fn first_surface(shapes: &[Placed], through: Vector, along: Vector) -> Option<(&Placed, Vector)> {
    let met = |[a, b, c]: [Vector; 3]| {
        let (u, v, way) = (b - a, c - a, through - a);
        let (across, turned) = (along.cross(v), way.cross(u));
        let size = u.dot(across);
        let (at_u, at_v) = (way.dot(across) / size, along.dot(turned) / size);
        (at_u >= 0.0 && at_v >= 0.0 && at_u + at_v <= 1.0).then(|| v.dot(turned) / size)
    };
    let faces = shapes.iter().filter(|placed| matches!(placed.shape.kind(), ShapeKind::Triangle | ShapeKind::Quad));
    let met = faces.filter_map(|placed| {
        let points: Vec<_> = placed.shape.points().iter().map(|point| point.real()).collect();
        let parts = points[1..].windows(2).filter_map(|pair| met([points[0], pair[0], pair[1]]));
        parts.min_by(f64::total_cmp).map(|depth| (placed, depth))
    });
    let (placed, depth) = met.min_by(|(_, a), (_, b)| a.total_cmp(b))?;
    Some((placed, through + along * depth))
}

/// The direction from the front of a surface to its back. Without a known front, corners go counter-clockwise.
fn normal(placed: &Placed) -> Option<Point> {
    let normal = match *placed.shape.points() {
        [a, b, c] => (c - a).cross(b - a).unit(),
        [a, b, c, d] => (d - b).cross(c - a).unit(),
        _ => None,
    };
    normal.map(|normal| if placed.clockwise == Some(true) { -normal } else { normal })
}

/// The point in the middle of all different points.
pub fn middle(points: impl IntoIterator<Item = Point>) -> Option<Point> {
    let different: BTreeMap<VertexKey, Point> = crate::keyed(points);
    let count = Decimal::from(different.len() as i32);
    let sum = different.into_values().fold(Point::ZERO, |sum, point| sum + point);
    let [x, y, z] = sum.0;
    Some(Vector([x.checked_div(count)?, y.checked_div(count)?, z.checked_div(count)?]))
}

/// Three axes at right angles with z in this direction. Nothing if it has no length.
pub fn facing(z: Point) -> Option<Matrix<Decimal>> {
    const PARALLEL: f64 = 0.00001;
    let z = z.unit()?;
    let sign = if z[0] > Decimal::ZERO { Decimal::ONE } else { -Decimal::ONE };
    let [across, _, along] = Vector::AXES.map(|axis| z.cross(axis * sign));
    let x = if along.real().length() > PARALLEL { along } else { across }.unit()?;
    Some(Matrix::from_columns([x, z.cross(x), z]))
}

/// Commands that put a pivot somewhere, seen from where it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// On the nearest point.
    Point,
    /// On the nearest edge, with z along it.
    Edge,
    /// On the nearest surface.
    Face,
    /// Where it is, with z like the surfaces at the nearest point.
    PointNormal,
    /// Where it is, with z from the origin to the nearest point.
    PointDirection,
    /// Where it is, with z like the surfaces at the nearest edge.
    EdgeNormal,
    /// Where it is, with z like the nearest surface.
    FaceNormal,
}

impl Spot {
    /// The pivot after going there. Nothing if there is nothing to go to.
    pub fn find(self, pivot: &Placement<Decimal>, around: &Surroundings<'_>) -> Option<Placement<Decimal>> {
        let at = pivot.offset;
        let toward = |z: Option<Point>| facing(z.unwrap_or(Point::AXES[2]));
        let (offset, matrix) = match self {
            Self::Point => (around.point(at)?, None),
            Self::Edge => {
                let edge = around.edge(at)?;
                (nearest_on_segment(at, edge), facing(edge[1] - edge[0]))
            }
            Self::Face => (on_face(at, around.face(at)?.shape.points().iter().copied()), None),
            Self::PointNormal => (at, toward(around.normal(&[around.point(at)?]))),
            Self::PointDirection => (at, toward(around.point(at)?.unit())),
            Self::EdgeNormal => (at, toward(around.normal(&around.edge(at)?))),
            Self::FaceNormal => (at, toward(normal(around.face(at)?))),
        };
        Some(Placement { matrix: matrix.unwrap_or(pivot.matrix), offset })
    }
}

/// A pivot on a surface: z like the surface, x along its shortest side.
pub fn on_surface(surface: &Placed, at: Point) -> Option<Placement<Decimal>> {
    let z = normal(surface)?;
    let shortest = surface.shape.sides().min_by(|a, b| {
        let length = |[from, to]: &[Point; 2]| (*to - *from).real().length();
        length(a).total_cmp(&length(b))
    });
    let along = shortest.map(|[from, to]| to - from)?;
    let x = (along - z * z.dot(along)).unit()?;
    Some(Placement { matrix: Matrix::from_columns([x, z.cross(x), z]), offset: at })
}

/// A pivot at the origin of a used file, with its axes: x as it is, y and z at right angles to it.
pub fn on_reference(placement: &Placement<Decimal>) -> Option<Placement<Decimal>> {
    let [x, y, z] = placement.matrix.columns();
    let x = x.unit()?;
    let y = (y - x * x.dot(y)).unit()?;
    let z = (z - x * x.dot(z) - y * y.dot(z)).unit()?;
    Some(Placement { matrix: Matrix::from_columns([x, y, z]), offset: placement.offset })
}

/// A pivot after a movement. It turns with what moves, but nothing can stretch it.
pub fn carried(pivot: &Placement<Decimal>, by: &Placement<Decimal>) -> Placement<Decimal> {
    const EXACT: f64 = 1e-9;
    let real: Matrix = by.matrix.to();
    let product = (real * real.transposed()).0;
    let is_turn = product.iter().zip(Vector::AXES).all(|(row, axis)| (*row - axis).length() < EXACT);
    let matrix = if is_turn { by.matrix * pivot.matrix } else { pivot.matrix };
    Placement { matrix, offset: *by * pivot.offset }
}

/// The movement that puts a used file on a pivot, its axes on those of the pivot. It keeps its size only if asked to.
pub fn onto(
    pivot: &Placement<Decimal>,
    placement: &Placement<Decimal>,
    keeps_scale: bool,
) -> Option<Placement<Decimal>> {
    let base = if keeps_scale {
        let [x, y, z] = placement.matrix.columns();
        Matrix::from_columns([x.unit()?, y.unit()?, z.unit()?])
    } else {
        placement.matrix
    };
    Some(*pivot * Placement { matrix: base, offset: placement.offset }.inverse()?)
}
