use crate::Vector;

/// Finds which of many things are near a point, without a look at all of them. More things can be added at any time.
///
/// It keeps trees of boxes, each at least twice as large as the next one, and joins them as new things arrive.
pub struct Near<T> {
    trees: Vec<Vec<Node<T>>>,
}

/// A thing in the middle of a part of a tree: half of the others are before it, half of them behind it.
struct Node<T> {
    thing: T,
    own: Bounds,
    /// Around the whole part of the tree that this one is in the middle of.
    all: Bounds,
}

#[derive(Clone, Copy)]
struct Bounds {
    least: Vector,
    most: Vector,
}

impl Bounds {
    const EMPTY: Self = Self { least: Vector([f64::INFINITY; 3]), most: Vector([f64::NEG_INFINITY; 3]) };

    fn with(self, other: Self) -> Self {
        Self { least: self.least.zip(other.least, f64::min), most: self.most.zip(other.most, f64::max) }
    }

    fn distance(&self, to: Vector) -> f64 {
        let outside = (self.least - to).zip(to - self.most, f64::max);
        outside.map(|by| by.max(0.0)).length()
    }

    fn middle(&self, axis: usize) -> f64 {
        self.least[axis] + self.most[axis]
    }
}

impl<T> Near<T> {
    /// Things with the points that span them.
    pub fn new<P: IntoIterator<Item = Vector>>(things: impl IntoIterator<Item = (P, T)>) -> Self {
        let mut near = Self { trees: Vec::new() };
        near.extend(things);
        near
    }

    /// Adds things with the points that span them.
    pub fn extend<P: IntoIterator<Item = Vector>>(&mut self, things: impl IntoIterator<Item = (P, T)>) {
        let node = |(points, thing): (P, T)| {
            let spanned = points.into_iter().map(|point| Bounds { least: point, most: point });
            let own = spanned.fold(Bounds::EMPTY, Bounds::with);
            Node { thing, own, all: own }
        };
        let mut tree: Vec<_> = things.into_iter().map(node).collect();
        while let Some(last) = self.trees.pop_if(|last| last.len() < 2 * tree.len()) {
            tree.extend(last);
        }
        if !tree.is_empty() {
            arrange(&mut tree);
            self.trees.push(tree);
        }
    }

    /// Shows all things whose box is not farther away than `reach`, the likely nearest ones first. `visit` answers how
    /// far the search still has to reach.
    pub fn search(&self, to: Vector, mut reach: f64, mut visit: impl FnMut(&T) -> f64) {
        for tree in &self.trees {
            search(tree, to, &mut reach, &mut visit);
        }
    }
}

/// Sorts things into a tree.
fn arrange<T>(nodes: &mut [Node<T>]) {
    if nodes.is_empty() {
        return;
    }
    let around = nodes.iter().fold(Bounds::EMPTY, |all, node| all.with(node.own));
    let size = around.most - around.least;
    let axis = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let middle = nodes.len() / 2;
    nodes.select_nth_unstable_by(middle, |a, b| a.own.middle(axis).total_cmp(&b.own.middle(axis)));
    nodes[middle].all = around;
    let (before, rest) = nodes.split_at_mut(middle);
    arrange(before);
    arrange(&mut rest[1..]);
}

fn search<T>(nodes: &[Node<T>], to: Vector, reach: &mut f64, visit: &mut impl FnMut(&T) -> f64) {
    let middle = nodes.len() / 2;
    let Some(node) = nodes.get(middle).filter(|node| node.all.distance(to) <= *reach) else { return };
    if node.own.distance(to) <= *reach {
        *reach = visit(&node.thing);
    }
    let mut halves = [&nodes[..middle], &nodes[middle + 1..]];
    let distance = |half: &[Node<T>]| half.get(half.len() / 2).map_or(f64::INFINITY, |node| node.all.distance(to));
    halves.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
    for half in halves {
        search(half, to, reach, visit);
    }
}
