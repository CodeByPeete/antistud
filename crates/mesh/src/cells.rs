use std::collections::HashMap;

use crate::Vector;

/// Finds points close to another one without looking at all of them.
pub(crate) struct Cells {
    /// Space is divided into cubes with sides of this length.
    size: f64,
    numbers: HashMap<[u64; 3], Vec<usize>>,
}

impl Cells {
    /// For points that are at most `reach` away along each axis.
    pub(crate) fn new(reach: f64) -> Self {
        Self { size: reach, numbers: HashMap::new() }
    }

    fn cell(&self, point: Vector, beside: Vector) -> [u64; 3] {
        // As floats, since far out there are more cells than whole numbers.
        point.zip(beside, |value, beside| ((value / self.size).floor() + beside).to_bits()).0
    }

    /// Remembers a point by a number.
    pub(crate) fn add(&mut self, point: Vector, number: usize) {
        self.numbers.entry(self.cell(point, Vector::ZERO)).or_default().push(number);
    }

    /// The numbers of all points within reach and of some others.
    pub(crate) fn near(&self, point: Vector) -> impl Iterator<Item = usize> {
        const BESIDE: [f64; 3] = [-1.0, 0.0, 1.0];
        let beside = BESIDE.iter().flat_map(|x| BESIDE.iter().flat_map(|y| BESIDE.map(|z| Vector([*x, *y, z]))));
        beside.filter_map(move |beside| self.numbers.get(&self.cell(point, beside))).flatten().copied()
    }
}
