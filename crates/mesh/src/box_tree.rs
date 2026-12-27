use crate::{Scalar, Vector};

/// The lowest and the highest coordinates of something.
type Bounds = [Vector; 2];

const NOTHING: Bounds = [Vector([f64::INFINITY; 3]), Vector([f64::NEG_INFINITY; 3])];

fn both([least, most]: Bounds, [low, high]: Bounds) -> Bounds {
    [least.zip(low, f64::min), most.zip(high, f64::max)]
}

fn around<S: Scalar>(points: &[Vector<S>]) -> Bounds {
    points.iter().map(|point| point.real()).fold(NOTHING, |all, point| both(all, [point, point]))
}

fn touch([least, most]: Bounds, [low, high]: Bounds) -> bool {
    (0..3).all(|axis| least[axis] <= high[axis] && low[axis] <= most[axis])
}

/// Finds which of many shapes can be close to another one, without looking at all of them: those whose boxes are.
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
    /// The shape it stands for, if it is no branch.
    item: Option<usize>,
}

impl BoxTree {
    /// Sorts shapes, each given by its points. Something is close to them up to this distance along every axis.
    pub fn new<S: Scalar>(shapes: impl IntoIterator<Item: AsRef<[Vector<S>]>>, distance: f64) -> Self {
        let grown = |[least, most]: Bounds| [least.map(|value| value - distance), most.map(|value| value + distance)];
        let boxes = shapes.into_iter().map(|points| grown(around(points.as_ref())));
        let mut boxes: Vec<(usize, Bounds)> = boxes.enumerate().collect();
        let mut tree = Self { nodes: Vec::with_capacity(2 * boxes.len()) };
        tree.add(&mut boxes);
        tree
    }

    fn add(&mut self, boxes: &mut [(usize, Bounds)]) {
        let bounds = boxes.iter().fold(NOTHING, |all, (_, bounds)| both(all, *bounds));
        let at = self.nodes.len();
        let item = if let [(item, _)] = boxes { Some(*item) } else { None };
        self.nodes.push(Node { bounds, next: 0, item });
        if boxes.len() > 1 {
            let size = bounds[1] - bounds[0];
            let longest = (1..3).fold(0, |longest, axis| if size[axis] > size[longest] { axis } else { longest });
            let middle = |[least, most]: Bounds| least[longest] + most[longest];
            let half = boxes.len() / 2;
            boxes.select_nth_unstable_by(half, |(_, a), (_, b)| middle(*a).total_cmp(&middle(*b)));
            let (low, high) = boxes.split_at_mut(half);
            self.add(low);
            self.add(high);
        }
        self.nodes[at].next = self.nodes.len();
    }

    /// The numbers of all shapes that can be close to these points, in their order.
    pub fn near<S: Scalar>(&self, points: &[Vector<S>]) -> Vec<usize> {
        let bounds = around(points);
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(node) = self.nodes.get(at) {
            if touch(node.bounds, bounds) {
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
