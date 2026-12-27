//! Moving what is selected, and the pivot around which that happens.

use std::collections::BTreeSet;

use decimal::{Decimal, Tidy};
use ldraw::{LineId, Meaning, Placed, Point, flatten, flatten_lines};
use mesh::{Matrix, Placement, Vector};
use tools::{Grip, Kinds, Selection, pivot};

use crate::history::Step;
use crate::part::{Drag, Part};
use crate::{Editor, Problem};

impl Editor {
    /// Takes hold of what is selected, to move it. `tidy` tells how thoroughly traces of rounding are removed from
    /// the coordinates, see [`Snap::tidy`](crate::Snap::tidy).
    pub fn grab(&mut self, tidy: Tidy) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let (document, selection) = (part.document(), part.selection());
        if selection.is_empty() {
            return Err(Problem::NothingSelected);
        }
        let grip = if self.moves_neighbours {
            Grip::with_neighbours(document, part.file(), self.library(), selection, tidy)
        } else {
            Grip::new(document, selection, tidy)
        };
        self.hold(grip)
    }

    fn hold(&mut self, grip: Grip) -> Result<(), Problem> {
        if grip.is_empty() {
            return Err(Problem::NothingMoves);
        }
        let pivot = self.pivot();
        let part = self.part_mut()?;
        let own_pivot = part.pivot;
        let start = part.history.now().clone();
        let followers = grip.shapes().filter(|line| !start.selection.lines.contains(line)).collect();
        part.drag = Some(Drag { grip, start, pivot, own_pivot, followers, has_moved: false });
        Ok(())
    }

    /// Whether something is held.
    pub fn is_dragging(&self) -> bool {
        self.part().is_some_and(|part| part.drag.is_some())
    }

    /// Puts what is held somewhere else, seen from where it was when it was grabbed. The pivot goes along.
    pub fn drag(&mut self, by: &Placement<Decimal>) -> Result<(), Problem> {
        let part = self.part_mut()?;
        let Some(mut drag) = part.drag.take() else { return Err(Problem::NothingSelected) };
        let start = &drag.start;
        let (next, points) = if *by == Placement::IDENTITY {
            // Not even traces of rounding are gone then.
            (drag.has_moved.then(|| start.document.clone()), start.selection.points.clone())
        } else {
            let applied = start.document.apply(&drag.grip.moved(by)).ok();
            (applied.map(|applied| applied.document), drag.grip.moved_points(by))
        };
        if let Some(document) = next {
            if !drag.has_moved {
                part.history.change(start.clone(), Step::New);
                drag.has_moved = true;
            }
            part.history.adjust(document, points);
            part.version += 1;
            let pivot = carried(&drag.pivot, by);
            part.pivot = drag.own_pivot.map(|_| pivot);
            part.middle.set(Some((part.version, pivot)));
        }
        part.drag = Some(drag);
        Ok(())
    }

    /// Lets go of what is held.
    pub fn release(&mut self) {
        if let Ok(part) = self.part_mut()
            && let Some(drag) = part.drag.take()
        {
            // Something that is where it was isn't a step for undo.
            if drag.has_moved && part.document().is_same(&drag.start.document) {
                part.history.withdraw();
            }
            part.middle.set(None);
        }
    }

    /// Puts what is held back to where it was, and lets go of it. Says whether something was held.
    pub fn put_back(&mut self) -> bool {
        let is_dragging = self.is_dragging();
        // Something is held, so this can't fail.
        let _ = self.drag(&Placement::IDENTITY);
        self.release();
        is_dragging
    }

    /// Moves what is selected in one step.
    pub fn transform(&mut self, by: &Placement<Decimal>, tidy: Tidy) -> Result<(), Problem> {
        self.grab(tidy)?;
        let result = self.drag(by);
        self.release();
        result
    }

    /// Copies what is selected and moves the copies, all in one step. Neighbours don't move from then on.
    pub fn transform_copy(&mut self, by: &Placement<Decimal>, tidy: Tidy) -> Result<(), Problem> {
        let lines = self.selected_lines()?.lines(&Kinds::ALL);
        self.moves_neighbours = false;
        self.insert(lines)?;
        self.grab(tidy)?;
        if let Some(drag) = &mut self.part_mut()?.drag {
            // Goes on with the step that added the copies.
            drag.has_moved = true;
        }
        let result = self.drag(by);
        self.part_mut()?.drag = None;
        result
    }

    /// Where the handles are and which way they point: where they were put, or else in the middle of what is selected
    /// with the axes of the part.
    pub fn pivot_of(&self, part: &Part) -> Placement<Decimal> {
        // Only the part that is worked on has handles.
        if self.part().is_some_and(|active| active.id() == part.id()) { self.pivot() } else { Placement::IDENTITY }
    }

    /// The same for the part that is worked on.
    pub fn pivot(&self) -> Placement<Decimal> {
        let Some(part) = self.part() else { return Placement::IDENTITY };
        if let Some(pivot) = part.pivot {
            return pivot;
        }
        match part.middle.get() {
            Some((version, pivot)) if version == part.version => pivot,
            _ => {
                let pivot = Placement::at(self.middle());
                part.middle.set(Some((part.version, pivot)));
                pivot
            }
        }
    }

    /// Puts the handles somewhere. Without a pivot they follow what is selected.
    pub fn set_pivot(&mut self, pivot: Option<Placement<Decimal>>) -> Result<(), Problem> {
        self.part_mut()?.pivot = pivot;
        Ok(())
    }

    /// The middle of all different points that are selected, those of used files too. The origin if there are none.
    pub fn middle(&self) -> Point {
        let Some(part) = self.part() else { return Point::ZERO };
        let selection = part.selection();
        let shapes = self.selected_shapes(part);
        let points = shapes.iter().flat_map(|placed| placed.shape.points().iter().copied());
        pivot::middle(points.chain(selection.points.values().copied())).unwrap_or(Point::ZERO)
    }

    /// Puts the pivot on something near it.
    pub fn move_pivot(&mut self, spot: pivot::Spot) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let shapes = flatten(part.document(), part.file(), self.library()).shapes;
        let around = pivot::Surroundings { shapes: &shapes, selection: part.selection() };
        let found = spot.find(&self.pivot(), &around);
        self.set_pivot(Some(found.ok_or(Problem::NothingNear)?))
    }

    /// Puts the pivot on a point of a surface: z like the surface and x along its shortest side.
    pub fn set_pivot_on(&mut self, line: LineId, inside: Option<u32>, at: Vector) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let shapes = self.flattened(part, &[line].into());
        let surface = shapes.iter().find(|placed| placed.inside == inside);
        let pivot = surface.and_then(|surface| pivot::on_surface(surface, at.to()));
        self.set_pivot(Some(pivot.ok_or(Problem::NothingNear)?))
    }

    /// Puts the pivot where the first used file is that is selected.
    pub fn set_pivot_on_subpart(&mut self) -> Result<(), Problem> {
        let references = self.selected_references();
        let pivot = references.first().and_then(|(_, placement)| pivot::on_reference(placement));
        self.set_pivot(Some(pivot.ok_or(Problem::NothingSelected)?))
    }

    /// The surface that is seen first along a line, and where that is.
    pub(crate) fn first_surface(&self, through: Vector, along: Vector) -> Option<(LineId, Option<u32>, Vector)> {
        let part = self.part()?;
        let mut shapes = flatten(part.document(), part.file(), self.library()).shapes;
        shapes.retain(|placed| !part.hidden().holds(placed));
        pivot::first_surface(&shapes, through, along).map(|(placed, at)| (placed.line, placed.inside, at))
    }

    /// The used files that are selected, in the order of the part.
    pub(crate) fn selected_references(&self) -> Vec<(LineId, Placement<Decimal>)> {
        let Some(part) = self.part() else { return Vec::new() };
        let selected = part.selection().lines.iter().filter_map(|id| part.document().line(*id));
        let references = selected.filter_map(|line| match line.meaning() {
            Meaning::Reference(reference) => Some((line.id(), reference.placement)),
            _ => None,
        });
        let mut references: Vec<_> = references.collect();
        references.sort_by_key(|(id, _)| part.document().position(*id));
        references
    }

    /// Puts a selected file on the pivot, with its axes on those of the pivot. The other selected files keep their
    /// places relative to it.
    pub fn put_on_pivot(&mut self, line: LineId, keeps_scale: bool) -> Result<(), Problem> {
        let references = self.selected_references();
        let placement = references.iter().find(|(id, _)| *id == line).map(|(_, placement)| *placement);
        let by = placement.and_then(|placement| pivot::onto(&self.pivot(), &placement, keeps_scale));
        let by = by.ok_or(Problem::NothingSelected)?;
        let part = self.part().ok_or(Problem::NoPart)?;
        let selection = Selection { lines: references.iter().map(|(id, _)| *id).collect(), ..Selection::default() };
        self.hold(Grip::new(part.document(), &selection, Tidy::Usual))?;
        let pivot = self.part().and_then(|part| part.pivot);
        let result = self.drag(&by);
        self.release();
        self.set_pivot(pivot)?;
        result
    }

    /// The shapes that some lines of a part draw.
    fn flattened(&self, part: &Part, wanted: &BTreeSet<LineId>) -> Vec<Placed> {
        if wanted.is_empty() {
            return Vec::new();
        }
        flatten_lines(part.document(), part.file(), self.library(), &|id| wanted.contains(&id)).shapes
    }

    /// The selected shapes, also those in used files.
    fn selected_shapes(&self, part: &Part) -> Vec<Placed> {
        let selection = part.selection();
        let wanted = selection.lines.iter().copied().chain(selection.inside.iter().map(|(id, _)| *id)).collect();
        let mut shapes = self.flattened(part, &wanted);
        shapes.retain(|placed| selection.holds(placed));
        shapes
    }
}

/// A pivot after a movement. It turns with what moves, but nothing can stretch it.
fn carried(pivot: &Placement<Decimal>, by: &Placement<Decimal>) -> Placement<Decimal> {
    const EXACT: f64 = 1e-9;
    let real: Matrix = by.matrix.to();
    let product = (real * real.transposed()).0;
    let is_turn = product.iter().zip(Vector::AXES).all(|(row, axis)| (*row - axis).length() < EXACT);
    let matrix = if is_turn { by.matrix * pivot.matrix } else { pivot.matrix };
    Placement { matrix, offset: *by * pivot.offset }
}
