use crate::Vector;

/// The smallest box along the axes that holds some points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// Its lowest coordinates.
    pub least: Vector,
    /// Its highest coordinates.
    pub most: Vector,
}

impl Bounds {
    /// Holds nothing.
    pub const EMPTY: Self = Self { least: Vector([f64::INFINITY; 3]), most: Vector([f64::NEG_INFINITY; 3]) };

    /// The box around these points.
    pub fn of(points: impl IntoIterator<Item = Vector>) -> Self {
        points.into_iter().fold(Self::EMPTY, |all, point| all.with(Self { least: point, most: point }))
    }

    /// The box around both.
    pub fn with(self, other: Self) -> Self {
        Self { least: self.least.zip(other.least, f64::min), most: self.most.zip(other.most, f64::max) }
    }

    /// Larger by this much on every side.
    pub fn grown(self, by: f64) -> Self {
        Self { least: self.least.map(|value| value - by), most: self.most.map(|value| value + by) }
    }

    /// Whether both have a point in common.
    pub fn touches(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.least[axis] <= other.most[axis] && other.least[axis] <= self.most[axis])
    }
}

/// Finds which of many boxes touch another one, without looking at all of them.
#[derive(Clone, Debug)]
pub struct BoxTree {
    /// Every branch is followed by all that is in it.
    nodes: Vec<Node>,
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Bounds,
    /// The next node that isn't in this one.
    next: usize,
    /// The box it stands for, if it is no branch.
    item: Option<usize>,
}

impl BoxTree {
    /// Sorts the boxes.
    pub fn new(boxes: &[Bounds]) -> Self {
        let mut tree = Self { nodes: Vec::with_capacity(2 * boxes.len()) };
        tree.add(boxes, &mut (0..boxes.len()).collect::<Vec<_>>());
        tree
    }

    fn add(&mut self, boxes: &[Bounds], items: &mut [usize]) {
        let bounds = items.iter().fold(Bounds::EMPTY, |all, item| all.with(boxes[*item]));
        let at = self.nodes.len();
        match items {
            [] => return,
            [item] => self.nodes.push(Node { bounds, next: 0, item: Some(*item) }),
            _ => {
                self.nodes.push(Node { bounds, next: 0, item: None });
                let size = bounds.most - bounds.least;
                let longest = (1..3).fold(0, |longest, axis| if size[axis] > size[longest] { axis } else { longest });
                let middle = |item: usize| boxes[item].least[longest] + boxes[item].most[longest];
                let half = items.len() / 2;
                items.select_nth_unstable_by(half, |a, b| middle(*a).total_cmp(&middle(*b)));
                let (low, high) = items.split_at_mut(half);
                self.add(boxes, low);
                self.add(boxes, high);
            }
        }
        self.nodes[at].next = self.nodes.len();
    }

    /// The positions of all boxes that touch this one, in their order.
    pub fn touching(&self, bounds: &Bounds) -> Vec<usize> {
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(node) = self.nodes.get(at) {
            if node.bounds.touches(bounds) {
                found.extend(node.item);
                at += 1;
            } else {
                at = node.next;
            }
        }
        found.sort_unstable();
        found
    }
}
