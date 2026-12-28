//! Making new shapes out of points.

use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, Placed, Point, Shape, ShapeKind};
use mesh::{Cells, Scalar, Vector, VertexKey};
use serde::{Deserialize, Serialize};

use crate::Refusal;
use crate::sound::is_line;

/// How new shapes are made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// The colour of new shapes. Edges are never in the main colour.
    #[serde(skip)]
    pub colour: Colour,
    /// Whether the back of new surfaces shows to the viewer.
    #[serde(skip)]
    pub turns_away: bool,
    /// Whether surfaces may be lines, or bent as far as they want.
    pub allows_invalid: bool,
    /// How far the halves of a quad may be bent, in degrees.
    pub flatness: f64,
    /// Points that are nearer to each other in the part count as one.
    pub apart: Decimal,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            colour: Colour::MAIN,
            turns_away: false,
            allows_invalid: false,
            flatness: 3.0,
            apart: Decimal::new(1, 3),
        }
    }
}

impl Rules {
    /// The same with numbers that make sense. For what comes from outside.
    #[must_use]
    pub fn repaired(self) -> Self {
        Self {
            flatness: self.flatness.clamp(0.01, 179.999_9),
            apart: self.apart.clamp(Decimal::ZERO, Decimal::ONE),
            ..self
        }
    }

    /// The shapes through some points, or why there can't be any. `toward` points to the viewer, who sees the front of
    /// surfaces. `is_clockwise` tells how the part marks fronts, and `others` are the shapes it has already.
    pub fn shapes(
        &self,
        kind: ShapeKind,
        points: &[Point],
        toward: Vector,
        is_clockwise: bool,
        others: &[Placed],
    ) -> Result<Vec<Shape>, Refusal> {
        let refuse = |why: &'static str| Err(Refusal::Impossible(why.into()));
        let keys: BTreeSet<_> = points.iter().map(|point| VertexKey::new(*point)).collect();
        if keys.len() != kind.count() {
            return refuse("Two of these points are the same");
        }
        let is_edge = matches!(kind, ShapeKind::Line | ShapeKind::Conditional | ShapeKind::Distance);
        let colour = if is_edge && self.colour == Colour::MAIN { Colour::EDGE } else { self.colour };
        let shape = |kind, points: &[Point]| Shape::new(kind, colour, points);
        let is_measure = matches!(kind, ShapeKind::Vertex | ShapeKind::Distance | ShapeKind::Protractor);
        let ends = |shape: &Shape| shape.ends().iter().map(|point| VertexKey::new(*point)).collect::<BTreeSet<_>>();
        let own = shape(kind, points).map(|shape| ends(&shape));
        let is_same = |other: &Placed| other.shape.kind() == kind && Some(ends(&other.shape)) == own;
        if !is_measure && others.iter().any(is_same) {
            return refuse("There is one at these points already");
        }
        let is_seen = |corners: &[Point]| {
            let front = Vector::normal([corners[0], corners[1], corners[2]]).real();
            (front.dot(toward) >= 0.0) != (self.turns_away ^ is_clockwise)
        };
        // Two corners change places to turn a surface to the viewer.
        let facing = |corners: &[Point]| {
            let mut corners = corners.to_vec();
            if !is_seen(&corners) {
                let last = corners.len() - 2;
                corners.swap(0, last);
            }
            shape(kind, &corners)
        };
        let shapes = match (kind, points) {
            (ShapeKind::Triangle | ShapeKind::Protractor, _) if !self.allows_invalid && is_line(points) => {
                return refuse("These points lie on one line");
            }
            (ShapeKind::Triangle, _) => vec![facing(points)],
            (ShapeKind::Quad, &[a, b, c, d]) => {
                let corners = uncrossed([a, b, c, d]);
                match dent(&corners) {
                    Some(at) if corners == [a, b, c, d] => {
                        // The line from the dent to the opposite corner is inside.
                        let [a, b, c, d] = [0, 1, 2, 3].map(|step| corners[(at + step) % 4]);
                        let halves = if is_seen(&[a, b, c]) { [[a, b, c], [a, c, d]] } else { [[b, a, c], [c, a, d]] };
                        halves.map(|half| shape(ShapeKind::Triangle, &half)).to_vec()
                    }
                    _ if self.allows_invalid => vec![facing(&corners)],
                    Some(_) => return refuse("This quad would have a dent"),
                    None if is_line(&corners) => return refuse("Three of these points lie on one line"),
                    None if bend(&corners) > self.flatness => return refuse("This quad would be bent too much"),
                    None => vec![facing(&corners)],
                }
            }
            _ => vec![shape(kind, points)],
        };
        Ok(shapes.into_iter().flatten().collect())
    }
}

/// The directions of a quad at its corners, beginning with the second one.
fn normals([a, b, c, d]: &[Point; 4]) -> [Vector; 4] {
    let sides = [*b - *a, *c - *b, *d - *c, *a - *d].map(Vector::real);
    [0, 1, 2, 3].map(|at| sides[at].cross(sides[(at + 1) % 4]))
}

/// Which corners of a quad point the other way than the second one, beginning with that, and how many there are.
pub(crate) fn turned(corners: &[Point; 4]) -> ([bool; 4], usize) {
    let normals = normals(corners);
    let turned = normals.map(|normal| normals[0].dot(normal) < 0.0);
    (turned, turned.iter().filter(|is_turned| **is_turned).count())
}

/// The corner of a quad at which it has a dent: the only one that points another way than the others.
pub(crate) fn dent(corners: &[Point; 4]) -> Option<usize> {
    let (turned, count) = turned(corners);
    let other = turned.iter().position(|is_turned| *is_turned == (count == 1)).filter(|_| count % 2 == 1);
    other.map(|at| (at + 1) % 4)
}

/// How far the halves of a quad are bent, in degrees.
fn bend(corners: &[Point; 4]) -> f64 {
    let [first, _, third, _] = normals(corners);
    first.angle(third)
}

/// The corners in an order in which the sides of a quad don't cross. The last one stays the last.
pub fn uncrossed(corners: [Point; 4]) -> [Point; 4] {
    let [a, b, c, d] = corners;
    // Two corners of a crossed quad point the other way than the others.
    [corners, [b, a, c, d]].into_iter().find(|corners| turned(corners).1 != 2).unwrap_or([a, c, b, d])
}

/// The points without those that are less than a distance away from one before them, as `place` tells where they are.
pub fn distinct<S: Scalar>(mut points: Vec<Point>, distance: S, place: impl Fn(Point) -> Vector<S>) -> Vec<Point> {
    let mut cells = Cells::new(distance.real());
    let mut before = Vec::with_capacity(points.len());
    points.retain(|point| {
        let place = place(*point);
        let square = |way: Vector<S>| way.dot(way);
        let is_new = !cells.near(place.real()).any(|at: usize| square(before[at] - place) < distance * distance);
        cells.add(place.real(), before.len());
        before.push(place);
        is_new
    });
    points
}
