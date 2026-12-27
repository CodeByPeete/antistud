//! Making new shapes out of points.

use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Colour, Placed, Point, Shape, ShapeKind};
use mesh::{Vector, VertexKey};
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
    /// Points that are nearer to each other on the screen count as one, in pixels.
    pub apart_on_screen: f64,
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
            apart_on_screen: 7.0,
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
            apart_on_screen: if self.apart_on_screen < 1.0 { 7.0 } else { self.apart_on_screen.min(9_999.0) },
            apart: self.apart.clamp(Decimal::ZERO, Decimal::ONE),
            ..self
        }
    }

    /// The points in their order without those that are too near to one before them, first on the screen and then in
    /// the part.
    pub fn distinct(&self, points: impl IntoIterator<Item = Point>, shown: impl Fn(Vector) -> [f64; 2]) -> Vec<Point> {
        let sorted = crate::keyed(points).into_values();
        let on_screen = |a: &Point, b: &Point| {
            let ([ax, ay], [bx, by]) = (shown(a.real()), shown(b.real()));
            self.apart_on_screen > 1.0 && (ax - bx).hypot(ay - by) < self.apart_on_screen
        };
        let in_part = |a: &Point, b: &Point| (*a - *b).length() < self.apart;
        without_near(without_near(sorted.collect(), on_screen), in_part)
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
        let is_measure = matches!(kind, ShapeKind::Vertex | ShapeKind::Distance | ShapeKind::Protractor);
        // Conditional lines are the same if their ends are.
        let ends = |points: &[Point]| -> BTreeSet<_> {
            let count = if kind == ShapeKind::Conditional { 2 } else { points.len() };
            points[..count].iter().map(|point| VertexKey::new(*point)).collect()
        };
        let own = ends(points);
        if !is_measure && others.iter().any(|other| other.shape.kind() == kind && ends(other.shape.points()) == own) {
            return refuse("There is one at these points already");
        }
        let is_edge = matches!(kind, ShapeKind::Line | ShapeKind::Conditional | ShapeKind::Distance);
        let colour = if is_edge && self.colour == Colour::MAIN { Colour::EDGE } else { self.colour };
        let shape = |kind, points: &[Point]| Shape::new(kind, colour, points);
        let is_seen = |corners: &[Point]| {
            let front = (corners[1] - corners[0]).cross(corners[2] - corners[0]).real();
            (front.dot(toward) >= 0.0) != (self.turns_away ^ is_clockwise)
        };
        let is_thin = |corners: &[Point]| !self.allows_invalid && is_line(corners);
        let shapes = match (kind, points) {
            (ShapeKind::Triangle | ShapeKind::Protractor, _) if is_thin(points) => {
                return refuse("These points lie on one line");
            }
            (ShapeKind::Triangle, [a, b, c]) if !is_seen(points) => vec![shape(kind, &[*b, *a, *c])],
            (ShapeKind::Quad, &[a, b, c, d]) => {
                let mut corners = [a, b, c, d];
                let was_crossed = dents(&corners) == CROSSED;
                corners = uncrossed(corners);
                let is_dented = dents(&corners) % 2 == 1;
                if !is_seen(&corners) {
                    corners.swap(0, 2);
                }
                let [a, b, c, d] = corners;
                if is_dented && !was_crossed {
                    vec![shape(ShapeKind::Triangle, &[b, c, d]), shape(ShapeKind::Triangle, &[d, a, b])]
                } else if is_dented && !self.allows_invalid {
                    return refuse("This quad would have a dent");
                } else if is_thin(&corners) {
                    return refuse("Three of these points lie on one line");
                } else if !self.allows_invalid && bend(&corners) > self.flatness {
                    return refuse("This quad would be bent too much");
                } else {
                    vec![shape(kind, &corners)]
                }
            }
            _ => vec![shape(kind, points)],
        };
        Ok(shapes.into_iter().flatten().collect())
    }
}

/// How many corners of a crossed quad seem to be dents.
const CROSSED: usize = 2;

/// The directions of a quad at its corners.
fn normals([a, b, c, d]: &[Point; 4]) -> [Vector; 4] {
    let sides = [*b - *a, *c - *b, *d - *c, *a - *d].map(Vector::real);
    [0, 1, 2, 3].map(|at| sides[at].cross(sides[(at + 1) % 4]))
}

/// How many corners of a quad point the other way than the first one.
fn dents(corners: &[Point; 4]) -> usize {
    let normals = normals(corners);
    normals.iter().filter(|normal| normals[0].dot(**normal) < 0.0).count()
}

/// How far the halves of a quad are bent, in degrees.
fn bend(corners: &[Point; 4]) -> f64 {
    let [first, _, third, _] = normals(corners);
    first.angle(third)
}

/// The corners in an order in which the sides of a quad don't cross. The last one stays the last.
pub fn uncrossed(corners: [Point; 4]) -> [Point; 4] {
    let [a, b, c, d] = corners;
    [corners, [b, a, c, d]].into_iter().find(|corners| dents(corners) != CROSSED).unwrap_or([a, c, b, d])
}

fn without_near(points: Vec<Point>, is_near: impl Fn(&Point, &Point) -> bool) -> Vec<Point> {
    let is_new = |(at, point): &(usize, &Point)| !points[..*at].iter().any(|before| is_near(before, point));
    points.iter().enumerate().filter(is_new).map(|(_, point)| *point).collect()
}
