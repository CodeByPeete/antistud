use mesh::{Placement, Vector};

/// Boxes inside boxes around the things of a [`Model`](crate::Model), to find those at a place without looking at all.
#[derive(Debug, Default)]
pub(super) struct Tree {
    nodes: Vec<Node>,
    /// The things, so that every box holds a range of them.
    order: Vec<u32>,
}

/// A box. The first of the two boxes in it comes right after it.
#[derive(Clone, Copy, Debug)]
struct Node {
    low: Vector<f32>,
    high: Vector<f32>,
    content: Content,
}

#[derive(Clone, Copy, Debug)]
enum Content {
    /// Where the second box is.
    Boxes(u32),
    /// A range of things.
    Things(u32, u32),
}

/// A box on the screen, with how far away it is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Extent {
    pub low: Vector,
    pub high: Vector,
}

/// How many things a box holds before it is divided.
const FULL: usize = 6;

impl Tree {
    /// Puts things into boxes. Each one is given by its corners. One that is endlessly far away counts as very far away,
    /// so that nobody has to calculate with it.
    pub fn new<'a>(things: impl Iterator<Item = &'a [Vector<f32>]>) -> Self {
        let bounds = things.map(|corners| {
            let of =
                |pick: fn(f32, f32) -> f32| corners.iter().copied().reduce(|a, b| a.zip(b, pick)).unwrap_or_default();
            [of(f32::min), of(f32::max)].map(|corner| corner.map(|at| at.clamp(f32::MIN, f32::MAX))).into()
        });
        let bounds: Vec<_> = bounds.collect();
        let mut tree = Self { nodes: Vec::with_capacity(bounds.len() / 2), order: (0..bounds.len() as u32).collect() };
        if !bounds.is_empty() {
            tree.divide(&bounds, 0, bounds.len());
        }
        tree
    }

    fn divide(&mut self, bounds: &[(Vector<f32>, Vector<f32>)], start: usize, end: usize) {
        let things = &mut self.order[start..end];
        let of = |at: &u32| bounds[*at as usize];
        let first = of(&things[0]);
        let (low, high) =
            things.iter().map(of).fold(first, |(low, high), (a, b)| (low.zip(a, f32::min), high.zip(b, f32::max)));
        let node = self.nodes.len();
        self.nodes.push(Node { low, high, content: Content::Things(start as u32, end as u32) });
        if end - start <= FULL {
            return;
        }
        let size = high - low;
        let axis = if size[0] >= size[1] && size[0] >= size[2] {
            0
        } else if size[1] >= size[2] {
            1
        } else {
            2
        };
        let middle = |at: &u32| of(at).0[axis] + of(at).1[axis];
        let half = things.len() / 2;
        things.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
        self.divide(bounds, start, start + half);
        self.nodes[node].content = Content::Boxes(self.nodes.len() as u32);
        self.divide(bounds, start + half, end);
    }

    /// All things whose boxes touch this one, after a movement to where it is.
    pub fn near(&self, to: &Placement, around: &Extent) -> Vec<usize> {
        let mut found = Vec::new();
        let sizes = to.matrix.map(f64::abs);
        let mut open = if self.nodes.is_empty() { Vec::new() } else { vec![0] };
        while let Some(node) = open.pop() {
            let Node { low, high, content } = self.nodes[node];
            let (middle, half) = ((low.real() + high.real()) * 0.5, (high.real() - low.real()) * 0.5);
            let (middle, half) = (*to * middle, sizes * half);
            if !around.touches(&Extent { low: middle - half, high: middle + half }) {
                continue;
            }
            match content {
                Content::Boxes(second) => open.extend([second as usize, node + 1]),
                Content::Things(start, end) => {
                    found.extend(self.order[start as usize..end as usize].iter().map(|at| *at as usize));
                }
            }
        }
        found
    }
}

impl Extent {
    /// The smallest one around some points.
    pub fn around(points: &[Vector]) -> Option<Self> {
        let (first, rest) = points.split_first()?;
        let mut extent = Self { low: *first, high: *first };
        for point in rest {
            extent = Self { low: extent.low.zip(*point, f64::min), high: extent.high.zip(*point, f64::max) };
        }
        Some(extent)
    }

    /// Whether a point is inside.
    pub fn has(&self, point: Vector) -> bool {
        self.touches(&Self { low: point, high: point })
    }

    /// Whether they have something in common.
    pub fn touches(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.low[axis] <= other.high[axis] && self.high[axis] >= other.low[axis])
    }
}
