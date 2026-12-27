use std::collections::HashMap;

use ldraw::{Placed, Point};
use mesh::{Scalar, Vector, VertexKey};

/// Finds points that are close to others without comparing every two of them.
pub struct Nearby<S> {
    distance: S,
    /// With cells as large as the distance, only those next to a point can hold one that is close enough.
    cells: HashMap<[i64; 3], Vec<(usize, Vector<S>)>>,
}

impl<S: Scalar> Nearby<S> {
    /// Knows no points yet. Without a distance none is ever close to another one.
    pub fn new(distance: S) -> Self {
        Self { distance, cells: HashMap::new() }
    }

    fn cell(&self, point: Vector<S>) -> [i64; 3] {
        point.map(|value| (value.real() / self.distance.real()).floor() as i64).0
    }

    /// Adds a point under a number.
    pub fn put(&mut self, number: usize, point: Vector<S>) {
        if self.distance > S::ZERO {
            self.cells.entry(self.cell(point)).or_default().push((number, point));
        }
    }

    /// The numbers of all points that are less than the distance away.
    pub fn around(&self, point: Vector<S>) -> impl Iterator<Item = usize> {
        let cell = self.cell(point);
        let beside = move |at: [i64; 3]| [0, 1, 2].map(|axis| cell[axis].saturating_add(at[axis] - 1));
        let near = (0..27).filter_map(move |at| self.cells.get(&beside([at / 9, at / 3 % 3, at % 3]))).flatten();
        let square = self.distance * self.distance;
        near.filter(move |(_, other)| (*other - point).dot(*other - point) < square).map(|(number, _)| *number)
    }
}

/// Gives numbers to the points of shapes, so that points close to each other have the same number.
pub struct Welding {
    numbers: HashMap<VertexKey, usize>,
    /// The point that stands for each number.
    points: Vec<Point>,
}

impl Welding {
    /// Joins points less than `distance` apart. The first one, by x, y and z, stands for all of them.
    pub fn new<'a>(shapes: impl IntoIterator<Item = &'a Placed>, distance: f64) -> Self {
        let corners = shapes.into_iter().flat_map(|placed| placed.shape.points());
        let mut all: Vec<(VertexKey, Point)> = corners.map(|point| (VertexKey::new(*point), *point)).collect();
        all.sort_by_key(|(key, _)| *key);
        all.dedup_by_key(|(key, _)| *key);

        let mut nearby = Nearby::new(distance);
        let mut result = Self { numbers: HashMap::with_capacity(all.len()), points: Vec::new() };
        for (key, point) in all {
            let number = nearby.around(point.real()).min().unwrap_or_else(|| {
                let number = result.points.len();
                result.points.push(point);
                nearby.put(number, point.real());
                number
            });
            result.numbers.insert(key, number);
        }
        result
    }

    /// The numbers of the corners of a shape, in its order.
    pub fn corners(&self, placed: &Placed) -> Vec<usize> {
        placed.shape.points().iter().map(|point| self.numbers[&VertexKey::new(*point)]).collect()
    }

    /// How many numbers there are.
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// The point that stands for a number.
    pub fn point(&self, number: usize) -> Point {
        self.points[number]
    }
}
