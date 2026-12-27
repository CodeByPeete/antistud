use std::collections::BTreeSet;

use decimal::{Decimal, Tidy};
use ldraw::{Change, Document, Edit, LineId, Meaning, Point, Reference, Shape, ShapeKind, Solid};
use mesh::{Matrix, Placement, VertexKey};

use crate::sound::sound;
use crate::{Selection, keyed};

/// What moves when something is moved, turned or stretched. Made once, it answers for every new place at once, as
/// dragging needs it.
#[derive(Clone, Debug)]
pub struct Grip {
    /// Lines with shapes, and which of their points move.
    shapes: Vec<(LineId, Shape, [bool; 4])>,
    references: Vec<(LineId, Reference)>,
    /// Lines that put a solid body somewhere.
    solids: Vec<(LineId, Solid)>,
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
        let mut grip = Self { shapes: Vec::new(), references: Vec::new(), solids: Vec::new() };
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
                Meaning::Solid(solid) if is_selected => {
                    let mut solid = (**solid).clone();
                    if solid.placement_mut().is_some() {
                        grip.solids.push((line.id(), solid));
                    }
                }
                _ => {}
            }
        }
        grip
    }

    /// Whether nothing would move.
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.references.is_empty() && self.solids.is_empty()
    }

    /// The Edit that puts everything somewhere else, starting from where it was when the grip was made. Surfaces that
    /// are mirrored as a whole keep their front.
    pub fn moved(&self, by: &Placement<Decimal>) -> Edit {
        self.flattened(by, by.matrix)
    }

    /// Like [`Grip::moved`], but files and solid bodies are turned and stretched by another matrix, as they must not
    /// become flat.
    pub fn flattened(&self, by: &Placement<Decimal>, files: Matrix<Decimal>) -> Edit {
        // Cleaning up would undo the very smallest steps.
        let is_tiny = |value: &Decimal| !value.is_zero() && value.abs() < Decimal::new(1, 3);
        let tidy = if by.offset.0.iter().any(is_tiny) { Tidy::Fine } else { Tidy::Usual };
        self.changed(
            files.determinant().is_negative(),
            |point| *by * point.map(|value| value.tidy(tidy)),
            |old| Placement { matrix: files * old.matrix, offset: *by * old.offset },
        )
    }

    /// The Edit that changes every point that is held with one function and the place of every file and solid body with
    /// another. Shapes that become a point or a line go away.
    pub(crate) fn changed(
        &self,
        mirrors: bool,
        point: impl Fn(Point) -> Point,
        placement: impl Fn(Placement<Decimal>) -> Placement<Decimal>,
    ) -> Edit {
        let shapes = self.shapes.iter().map(|(line, shape, moves)| {
            let mut shape = shape.clone();
            let mut is_whole = true;
            for (own, moves) in shape.points_mut().iter_mut().zip(moves) {
                is_whole &= *moves;
                if *moves {
                    *own = point(*own);
                }
            }
            let shape = if mirrors && is_whole { shape.flipped() } else { shape };
            sound(shape).map_or(Change::Remove(*line), |shape| Change::Replace(*line, shape.to_string()))
        });
        let references = self.references.iter().map(|(line, reference)| {
            let reference = Reference { placement: placement(reference.placement), ..reference.clone() };
            Change::Replace(*line, reference.to_string())
        });
        let solids = self.solids.iter().map(|(line, solid)| {
            let mut solid = solid.clone();
            if let Some(own) = solid.placement_mut() {
                *own = placement(*own);
            }
            Change::Replace(*line, solid.to_string())
        });
        shapes.chain(references).chain(solids).collect()
    }

    /// The selection after the same movement: selected points are at their new places.
    pub fn moved_selection(selection: &Selection, by: &Placement<Decimal>) -> Selection {
        let points = keyed(selection.points.values().map(|point| *by * *point));
        Selection { points, ..selection.clone() }
    }
}

/// The points that belong to a shape itself. The controls of a conditional line only tell when it is seen.
fn ends(shape: &Shape) -> &[Point] {
    match shape.kind() {
        ShapeKind::Conditional => &shape.points()[..2],
        _ => shape.points(),
    }
}
