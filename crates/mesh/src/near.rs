use crate::Vector;

/// Finds which of many things are near a point, without a look at all of them. More things can be added at any time.
///
/// It keeps trees of boxes, each more than twice as large as the next one, and joins them as new things arrive.
#[derive(Default)]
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

/// The least and the greatest coordinates.
#[derive(Clone, Copy)]
struct Bounds([Vector; 2]);

impl Bounds {
    fn around(all: impl Iterator<Item = Self>) -> Self {
        let nothing = Self([f64::INFINITY, f64::NEG_INFINITY].map(|value| Vector([value; 3])));
        all.fold(nothing, |Self([a, b]), Self([c, d])| Self([a.zip(c, f64::min), b.zip(d, f64::max)]))
    }

    fn distance(self, to: Vector) -> f64 {
        let Self([least, most]) = self;
        (least - to).zip(to - most, |below, above| below.max(above).max(0.0)).length()
    }
}

impl<T> Near<T> {
    /// Adds things with the points that span them.
    pub fn extend<P: IntoIterator<Item = Vector>>(&mut self, things: impl IntoIterator<Item = (P, T)>) {
        let node = |(points, thing): (P, T)| {
            let own = Bounds::around(points.into_iter().map(|point| Bounds([point; 2])));
            Node { thing, own, all: own }
        };
        let mut tree: Vec<_> = things.into_iter().map(node).collect();
        while let Some(last) = self.trees.pop_if(|last| last.len() <= 2 * tree.len()) {
            tree.extend(last);
        }
        arrange(&mut tree);
        self.trees.push(tree);
    }

    /// Shows all things whose box is not farther away than `reach`, the likely nearest ones first. `visit` answers how
    /// far the search still has to reach.
    pub fn search(&self, to: Vector, mut reach: f64, mut visit: impl FnMut(&T) -> f64) {
        for tree in &self.trees {
            search(tree, to, &mut reach, &mut visit);
        }
    }

    /// The nearest thing that is less than `reach` away. `measure` tells how far away a thing is, at most a millionth
    /// less than its box, and what decides between things in the same distance; nothing for one that doesn't count.
    pub fn nearest<K: PartialOrd + Copy>(
        &self,
        to: Vector,
        reach: f64,
        measure: impl Fn(&T) -> Option<(f64, K)>,
    ) -> Option<K> {
        let mut best: Option<(f64, K)> = None;
        self.search(to, reach, |thing| {
            let found = measure(thing).filter(|found| found.0 < reach && best.is_none_or(|best| *found < best));
            best = found.or(best);
            best.map_or(reach, |(distance, _)| distance * (1.0 + 1e-6) + 1e-6)
        });
        best.map(|(_, thing)| thing)
    }
}

/// Sorts things into a tree.
fn arrange<T>(nodes: &mut [Node<T>]) {
    let all = Bounds::around(nodes.iter().map(|node| node.own));
    let Bounds([least, most]) = all;
    let size = most - least;
    let axis = (0..3).max_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap_or(0);
    let place = |node: &Node<T>| node.own.0[0][axis] + node.own.0[1][axis];
    let middle = nodes.len() / 2;
    if middle > 0 {
        nodes.select_nth_unstable_by(middle, |a, b| place(a).total_cmp(&place(b)));
    }
    let (before, rest) = nodes.split_at_mut(middle);
    if let [node, behind @ ..] = rest {
        node.all = all;
        arrange(before);
        arrange(behind);
    }
}

fn search<T>(nodes: &[Node<T>], to: Vector, reach: &mut f64, visit: &mut impl FnMut(&T) -> f64) {
    let (before, rest) = nodes.split_at(nodes.len() / 2);
    let [node, behind @ ..] = rest else { return };
    if node.all.distance(to) > *reach {
        return;
    }
    if node.own.distance(to) <= *reach {
        *reach = visit(&node.thing);
    }
    let distance = |half: &[Node<T>]| half.get(half.len() / 2).map_or(f64::INFINITY, |node| node.all.distance(to));
    let halves = if distance(behind) < distance(before) { [behind, before] } else { [before, behind] };
    halves.into_iter().for_each(|half| search(half, to, reach, visit));
}
