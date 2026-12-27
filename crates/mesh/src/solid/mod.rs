//! Calculating with solid bodies: joining them, cutting one out of another, keeping what they share.

mod forms;
mod reduce;
mod tree;

pub use reduce::Reduction;

use crate::{Placement, Vector};
use tree::{Beside, Region, Tree};

/// A plane that is the front of a surface.
#[derive(Clone, Copy, Debug)]
struct Plane {
    normal: Vector,
    /// How far it is from the origin, along the normal.
    distance: f64,
}

impl Plane {
    /// The plane through corners that go counter-clockwise around the front. Nothing if they span no surface.
    fn through(corners: &[Vector]) -> Option<Self> {
        let (first, rest) = corners.split_first()?;
        let spanned = rest.windows(2).map(|pair| (pair[0] - *first).cross(pair[1] - *first));
        let normal = spanned.fold(Vector::ZERO, |sum, part| sum + part).unit().filter(|normal| normal.is_finite())?;
        Some(Self { normal, distance: normal.dot(*first) })
    }

    fn flipped(self) -> Self {
        Self { normal: -self.normal, distance: -self.distance }
    }

    /// How far a point is in front of it.
    fn height(self, point: Vector) -> f64 {
        self.normal.dot(point) - self.distance
    }
}

/// A flat surface without dents.
#[derive(Clone, Debug)]
struct Face<T> {
    corners: Vec<Vector>,
    /// Stays the same when the surface is cut, so that small pieces don't lose their direction.
    plane: Plane,
    mark: T,
}

impl<T: Copy> Face<T> {
    fn flipped(mut self) -> Self {
        self.corners.reverse();
        Self { plane: self.plane.flipped(), ..self }
    }
}

/// Three corners, counter-clockwise around the front.
pub type Triangle = [Vector; 3];

/// A body, described by the surfaces around it. Each has a mark, which it keeps in everything made from the body.
///
/// Surfaces must enclose something and show their fronts to the outside; for others the results mean nothing, but
/// there always are some.
#[derive(Clone, Debug)]
pub struct Solid<T> {
    faces: Vec<Face<T>>,
}

impl<T: Copy> Solid<T> {
    /// The body inside these flat surfaces without dents. Those that span nothing are left out.
    pub fn new(faces: impl IntoIterator<Item = (Vec<Vector>, T)>) -> Self {
        let face =
            |(corners, mark): (Vec<Vector>, T)| Plane::through(&corners).map(|plane| Face { corners, plane, mark });
        Self { faces: faces.into_iter().filter_map(face).collect() }
    }

    /// The body put somewhere else. Mirroring keeps its fronts outside.
    pub fn placed(&self, placement: &Placement) -> Self {
        let mirrors = placement.matrix.determinant() < 0.0;
        let place = |face: &Face<T>| {
            let corners: Vec<_> = face.corners.iter().map(|corner| *placement * *corner).collect();
            let normal = placement.matrix.turn_normal(face.plane.normal).unit()?;
            let distance = normal.dot(*corners.first()?);
            let face = Face { corners, plane: Plane { normal, distance }, mark: face.mark };
            Some(if mirrors { face.flipped() } else { face })
        };
        Self { faces: self.faces.iter().filter_map(place).collect() }
    }

    /// The same body with other marks.
    pub fn marked<U: Copy>(&self, change: impl Fn(T) -> U) -> Solid<U> {
        let mark = |face: &Face<T>| Face { corners: face.corners.clone(), plane: face.plane, mark: change(face.mark) };
        Solid { faces: self.faces.iter().map(mark).collect() }
    }

    /// Both bodies together. Points closer to a plane than `tolerance` count as on it. Nothing if the bodies are too
    /// complicated.
    pub fn union(&self, other: &Self, tolerance: f64) -> Option<Self> {
        let mut faces = Tree::new(&other.faces, tolerance)?.part(&self.faces, Region::Outside, &[Beside::Front])?;
        faces.extend(Tree::new(&self.faces, tolerance)?.part(&other.faces, Region::Outside, &Beside::BOTH)?);
        Some(Self { faces })
    }

    /// This body without the other one; `tolerance` as in [`Self::union`].
    pub fn difference(&self, other: &Self, tolerance: f64) -> Option<Self> {
        let mut faces = Tree::new(&other.faces, tolerance)?.part(&self.faces, Region::Outside, &[Beside::Back])?;
        let walls = Tree::new(&self.faces, tolerance)?.part(&other.faces, Region::Inside, &Beside::BOTH)?;
        faces.extend(walls.into_iter().map(Face::flipped));
        Some(Self { faces })
    }

    /// What is in both bodies; `tolerance` as in [`Self::union`].
    pub fn intersection(&self, other: &Self, tolerance: f64) -> Option<Self> {
        let mut faces = Tree::new(&other.faces, tolerance)?.part(&self.faces, Region::Inside, &[Beside::Back])?;
        faces.extend(Tree::new(&self.faces, tolerance)?.part(&other.faces, Region::Inside, &Beside::BOTH)?);
        Some(Self { faces })
    }

    /// Its surfaces as triangles, as they come from the calculation. [`Reduction`] makes fewer.
    pub fn triangles(&self) -> impl Iterator<Item = (Triangle, T)> {
        self.faces.iter().flat_map(|face| {
            let fan = face.corners.get(1..).unwrap_or_default().windows(2);
            fan.map(|pair| ([face.corners[0], pair[0], pair[1]], face.mark))
        })
    }
}
