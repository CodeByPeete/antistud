//! The numbers of a single line, changed one at a time.

use decimal::Decimal;
use ldraw::{Change, LineId, Meaning, Point, Reference, Shape};
use mesh::{Placement, VertexKey};
use tools::{Refusal, Select, drawn, keyed, measure, reshaped};

use crate::{Editor, Problem, Step};

/// References with a smaller determinant are flat. Other programs can't draw them.
const FLAT: Decimal = Decimal::new(1, 6);

impl Editor {
    /// Puts one point of a line somewhere else. Lines that share it follow if neighbours move.
    pub fn set_point(&mut self, line: LineId, at: usize, point: Point, step: Step) -> Result<(), Problem> {
        let moves_neighbours = self.moves_neighbours;
        let part = self.part().ok_or(Problem::NoPart)?;
        let old = self.shape(line)?.points().get(at).copied().ok_or(Problem::NothingMoves)?;
        let (from, mut selection) = (VertexKey::new(old), part.selection().clone());
        let changes = part.document().lines().filter_map(|other| {
            let (shape, is_textured) = drawn(other.meaning())?;
            let mut shape = shape.clone();
            let mut moves = false;
            for (corner, place) in shape.points_mut().iter_mut().enumerate() {
                let is_held = other.id() == line && corner == at;
                if is_held || moves_neighbours && VertexKey::new(*place) == from {
                    (*place, moves) = (point, true);
                }
            }
            moves.then(|| reshaped(other.id(), shape, is_textured))
        });
        let edit = changes.collect();
        if moves_neighbours && selection.points.remove(&from).is_some() {
            selection.points.extend(keyed([point]));
        }
        self.edit(&edit, Select::These(selection), step)
    }

    /// Puts a used file somewhere else, turned and stretched as this says. It must not become flat.
    pub fn set_placement(&mut self, line: LineId, placement: &Placement<Decimal>, step: Step) -> Result<(), Problem> {
        let part = self.part().ok_or(Problem::NoPart)?;
        let Some(Meaning::Reference(reference)) = part.document().line(line).map(|line| line.meaning()) else {
            return Err(Problem::NothingMoves);
        };
        if placement.matrix.determinant().abs() < FLAT {
            return Err(Refusal::Impossible("The subpart would be flat".into()).into());
        }
        let text = Reference { placement: *placement, ..reference.as_ref().clone() }.to_string();
        self.edit(&std::iter::once(Change::Replace(line, text)).collect(), Select::Same, step)
    }

    /// Gives a distance, an angle or an edge another length: its last point moves along its direction.
    pub fn set_length(&mut self, line: LineId, length: Decimal, step: Step) -> Result<(), Problem> {
        let shape = measure::with_length(self.shape(line)?, length);
        self.set_last(line, shape, "This can't be the length", step)
    }

    /// Changes an angle in degrees: its last point turns around the first one. It keeps its distance, or, if `locked`,
    /// the angle at the second point.
    pub fn set_angle(&mut self, line: LineId, degrees: Decimal, locked: bool, step: Step) -> Result<(), Problem> {
        let shape = measure::with_angle(self.shape(line)?, degrees, locked);
        self.set_last(line, shape, "This can't be the angle", step)
    }

    fn set_last(&mut self, line: LineId, shape: Option<Shape>, why: &'static str, step: Step) -> Result<(), Problem> {
        let shape = shape.ok_or(Refusal::Impossible(why.into()))?;
        let at = shape.points().len() - 1;
        self.set_point(line, at, shape.points()[at], step)
    }

    fn shape(&self, line: LineId) -> Result<&Shape, Problem> {
        let line = self.part().ok_or(Problem::NoPart)?.document().line(line);
        line.and_then(|line| drawn(line.meaning())).map(|(shape, _)| shape).ok_or(Problem::NothingMoves)
    }
}
