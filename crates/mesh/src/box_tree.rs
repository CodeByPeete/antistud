use crate::{Bounds, Scalar, Vector};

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
        let boxes = shapes.into_iter().enumerate().filter_map(|(item, points)| {
            let Bounds { low, high } = around(points.as_ref())?;
            Some((item, Bounds { low: low.map(|value| value - distance), high: high.map(|value| value + distance) }))
        });
        let mut boxes: Vec<_> = boxes.collect();
        let mut tree = Self { nodes: Vec::with_capacity(2 * boxes.len()) };
        tree.add(&mut boxes);
        tree
    }

    fn add(&mut self, boxes: &mut [(usize, Bounds)]) {
        let Some(bounds) = boxes.iter().map(|(_, bounds)| *bounds).reduce(Bounds::joined) else { return };
        let at = self.nodes.len();
        let item = if let [(item, _)] = boxes { Some(*item) } else { None };
        self.nodes.push(Node { bounds, next: 0, item });
        if boxes.len() > 1 {
            let size = bounds.size();
            let longest = (1..3).fold(0, |longest, axis| if size[axis] > size[longest] { axis } else { longest });
            let middle = |bounds: Bounds| bounds.low[longest] + bounds.high[longest];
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
        let mut found = Vec::new();
        let Some(bounds) = around(points) else { return found };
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

fn around<S: Scalar>(points: &[Vector<S>]) -> Option<Bounds> {
    Bounds::around(points.iter().map(|point| point.real()))
}
