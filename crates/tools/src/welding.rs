use std::collections::HashMap;

use ldraw::{Placed, Point};
use mesh::VertexKey;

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

        // With cells of this size, only the cells next to a point can hold one that is close enough.
        let cell = |point: Point| point.real().map(|value| (value / distance).floor()).0;
        // Zero is the same with and without a sign.
        let named = |cell: [f64; 3]| cell.map(|at| (at + 0.0).to_bits());
        let mut cells: HashMap<[u64; 3], Vec<usize>> = HashMap::new();
        let mut result = Self { numbers: HashMap::with_capacity(all.len()), points: Vec::new() };
        for (key, point) in all {
            let near = if distance > 0.0 {
                let [x, y, z] = cell(point);
                let beside = |at: i32| f64::from(at % 3 - 1);
                let around = (0..27)
                    .filter_map(|at| cells.get(&named([x + beside(at / 9), y + beside(at / 3), z + beside(at)])));
                let is_near = |number: &usize| (result.points[*number] - point).real().length() < distance;
                around.flatten().copied().filter(is_near).min()
            } else {
                None
            };
            let number = near.unwrap_or_else(|| {
                let number = result.points.len();
                result.points.push(point);
                if distance > 0.0 {
                    cells.entry(named(cell(point))).or_default().push(number);
                }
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
