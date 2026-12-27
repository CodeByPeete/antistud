use std::collections::BTreeSet;

use decimal::Decimal;
use ldraw::{Change, Document, Edit, LineId, Meaning, Shape};
use mesh::{Placement, VertexKey};

use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Lines with shapes, and which of their points move.
    shapes: Vec<(LineId, Shape, [bool; 4])>,
    references: Vec<(LineId, ldraw::Reference)>,
}

impl Grip {
    /// Takes hold of what is selected. `neighbours` tells whether shapes that aren't selected follow with the points
    /// they share. Selected points always take all their shapes along.
    pub fn new(document: &Document, selection: &Selection, neighbours: bool) -> Self {
        let mut held: BTreeSet<VertexKey> = selection.points.keys().copied().collect();
        let follows = neighbours || !held.is_empty();
        if follows {
            let lines = selection.lines.iter().filter_map(|id| document.line(*id));
            let shapes = lines.filter_map(|line| match line.meaning() {
                Meaning::Shape(shape) => Some(&**shape),
                _ => None,
            });
            held.extend(shapes.flat_map(|shape| ends(shape).iter().map(|point| VertexKey::new(*point))));
        }
        let mut grip = Self { shapes: Vec::new(), references: Vec::new() };
        for line in document.lines() {
            let is_selected = selection.lines.contains(&line.id());
            match line.meaning() {
                Meaning::Shape(shape) if is_selected || follows => {
                    let mut moves = [is_selected; 4];
                    if !is_selected {
                        for (point, moves) in shape.points().iter().zip(&mut moves) {
                            *moves = held.contains(&VertexKey::new(*point));
                        }
                    }
                    if moves[..shape.points().len()].contains(&true) {
                        grip.shapes.push((line.id(), (**shape).clone(), moves));
                    }
                }
                Meaning::Reference(reference) if is_selected => {
                    grip.references.push((line.id(), (**reference).clone()));
                }
                _ => {}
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
        let shapes = self.shapes.iter().map(|(line, shape, moves)| {
            let mut shape = shape.clone();
            for (point, _) in shape.points_mut().iter_mut().zip(moves).filter(|(_, moves)| **moves) {
                *point = *by * *point;
            }
            Change::Replace(*line, shape.to_string())
        });
        let references = self.references.iter().map(|(line, reference)| {
            let mut reference = reference.clone();
            reference.placement = *by * reference.placement;
            Change::Replace(*line, reference.to_string())
        });
        Edit { changes: shapes.chain(references).collect() }
    }

    /// The selection after the same movement: selected points are at their new places.
    pub fn moved_selection(selection: &Selection, by: &Placement<Decimal>) -> Selection {
        let points = keyed(selection.points.values().map(|point| *by * *point));
        Selection { points, ..selection.clone() }
    }
}

/// The points that belong to a shape itself. The controls of a conditional line only tell when it is seen.
fn ends(shape: &Shape) -> &[ldraw::Point] {
    match shape.kind() {
        ldraw::ShapeKind::Conditional => &shape.points()[..2],
        _ => shape.points(),
    }
}
