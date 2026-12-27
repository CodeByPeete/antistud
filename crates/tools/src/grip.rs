use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Document, Edit, LineId, Meaning, Point, Reference, Shape};
use mesh::{Placement, VertexKey};

use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Every different point that moves. Thousands of shapes share them, so each one is calculated only once.
    points: Vec<Point>,
    /// The selected points.
    selected: Vec<Point>,
    shapes: Vec<Held>,
    references: Vec<(LineId, Reference)>,
}

/// A line with a shape that moves, at least with one of its points.
#[derive(Clone, Debug)]
struct Held {
    line: LineId,
    shape: Shape,
    /// Whether it is a `0 !:` line.
    is_textured: bool,
    /// Which of the points in [`Grip::points`] each corner is, if it moves.
    corners: [Option<usize>; 4],
}

impl Grip {
    /// Takes hold of what is selected: its lines, and the lines whose points are all selected. `tidy` tells how
    /// thoroughly traces of rounding are removed from coordinates before they move.
    pub fn new(document: &Document, selection: &Selection, tidy: Tidy) -> Self {
        Self::holding(document, selection, tidy, |shape| {
            let is_held = shape.points().iter().all(|point| selection.points.contains_key(&VertexKey::new(*point)));
            [is_held; 4]
        })
    }

    /// Takes hold of what is selected and of every point in it, wherever else that is used. `inner` are the points of
    /// the selected files.
    pub fn with_neighbours(
        document: &Document,
        selection: &Selection,
        tidy: Tidy,
        inner: impl IntoIterator<Item = Point>,
    ) -> Self {
        let mut held: HashSet<VertexKey> = selection.points.keys().copied().collect();
        held.extend(inner.into_iter().map(VertexKey::new));
        for line in selection.lines.iter().filter_map(|id| document.line(*id)) {
            if let Some((shape, _)) = drawn(line.meaning()) {
                held.extend(ends(shape).iter().map(|point| VertexKey::new(*point)));
            }
        }
        Self::holding(document, selection, tidy, |shape| {
            let mut moves = [false; 4];
            for (point, moves) in shape.points().iter().zip(&mut moves) {
                *moves = held.contains(&VertexKey::new(*point));
            }
            moves
        })
    }

    /// Takes hold of the selected lines, and of the points that `along` picks in all others.
    fn holding(document: &Document, selection: &Selection, tidy: Tidy, along: impl Fn(&Shape) -> [bool; 4]) -> Self {
        let tidied = |point: Point| point.map(|value| value.tidy(tidy));
        let selected = selection.points.values().copied().map(tidied).collect();
        let mut grip = Self { points: Vec::new(), selected, shapes: Vec::new(), references: Vec::new() };
        let mut places: HashMap<Point, usize> = HashMap::new();
        for line in document.lines() {
            let is_selected = selection.lines.contains(&line.id());
            if let Some((shape, is_textured)) = drawn(line.meaning()) {
                let moves = if is_selected { [true; 4] } else { along(shape) };
                let mut corners = [None; 4];
                for ((point, corner), _) in shape.points().iter().zip(&mut corners).zip(moves).filter(|(_, m)| *m) {
                    *corner = Some(*places.entry(*point).or_insert_with(|| {
                        grip.points.push(tidied(*point));
                        grip.points.len() - 1
                    }));
                }
                if corners != [None; 4] {
                    grip.shapes.push(Held { line: line.id(), shape: shape.clone(), is_textured, corners });
                }
            } else if let (Meaning::Reference(reference), true) = (line.meaning(), is_selected) {
                grip.references.push((line.id(), (**reference).clone()));
            }
        }
        grip
    }

    /// Whether nothing would move.
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.references.is_empty()
    }

    /// The Edit that puts everything somewhere else, starting from where it was when the grip was made.
    pub fn moved(&self, by: &Placement<Decimal>) -> Edit {
        let points = put(by, &self.points);
        let shapes = self.shapes.iter().map(|held| {
            let mut shape = held.shape.clone();
            for (point, corner) in shape.points_mut().iter_mut().zip(held.corners) {
                *point = corner.map_or(*point, |at| points[at]);
            }
            if held.is_textured {
                Change::Replace(held.line, format!("0 !: {shape}"))
            } else {
                Change::Reshape(held.line, Arc::new(shape))
            }
        });
        let references = self.references.iter().map(|(line, reference)| {
            let moved = Reference { placement: *by * reference.placement, ..reference.clone() };
            Change::Replace(*line, moved.to_string())
        });
        Edit { changes: shapes.chain(references).collect() }
    }

    /// Where the selected points are after the same movement.
    pub fn moved_points(&self, by: &Placement<Decimal>) -> BTreeMap<VertexKey, Point> {
        keyed(put(by, &self.selected))
    }
}

/// `by * point` for many points. Terms that change nothing are left out, which in most movements are nearly all of them.
fn put(by: &Placement<Decimal>, points: &[Point]) -> Vec<Point> {
    // Far finer than any file, but products still fit into the numbers a processor is quick with.
    const PLACES: i32 = 26;
    let shorter = |value: Decimal| if value.scale() > PLACES { value.round_places(PLACES) } else { value };
    let factors =
        by.matrix.map(shorter).0.map(|row| row.0.map(|factor| (!factor.is_zero(), factor == Decimal::ONE, factor)));
    let put = |point: &Point| {
        let mut result = by.offset;
        for (row, sum) in factors.iter().zip(&mut result.0) {
            for ((_, is_one, factor), value) in row.iter().zip(point.0).filter(|((counts, ..), _)| *counts) {
                *sum = *sum + if *is_one { value } else { *factor * value };
            }
        }
        result
    };
    points.iter().map(put).collect()
}

/// The shape of a line, and whether it is one only for programs that show pictures.
fn drawn(meaning: &Meaning) -> Option<(&Shape, bool)> {
    match meaning {
        Meaning::Shape(shape) => Some((shape, false)),
        Meaning::Textured(inner) => drawn(inner).map(|(shape, _)| (shape, true)),
        _ => None,
    }
}

/// The points that belong to a shape itself. The controls of a conditional line only tell when it is seen.
fn ends(shape: &Shape) -> &[Point] {
    match shape.kind() {
        ldraw::ShapeKind::Conditional => &shape.points()[..2],
        _ => shape.points(),
    }
}
