use ldraw::Point;
use mesh::Placement;

use crate::Grip;
use crate::settings::{Axes, Kind, Start, settings};
use crate::sound::{rounded, rounded_point};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};

const PLACES: Kind = Kind::Whole { least: 0, most: 32 };

settings! {
    /// Rounds the coordinates and matrices of what is selected.
    pub struct Round {
        /// Places of coordinates.
        coordinates: u32 = 3, "Places of coordinates", PLACES, "";
        /// Places of the matrices of subparts.
        matrices: u32 = 5, "Places of matrices", PLACES, "How exactly subparts are turned and scaled.";
        /// Which coordinates are rounded.
        axes: Axes = Axes::ALL, "Round", Kind::Axes, "";
        /// Whether shapes with common points follow.
        neighbours: bool = false, "Move neighbours too", Kind::Switch, "Shapes that share a point follow with it.",
            start Start::Neighbours;
    }
}

impl Operation for Round {
    const ID: &'static str = "round";
    const TITLE: &'static str = "Round numbers";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["Round Selection"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let grip = Grip::new(input.document, input.selection, self.neighbours);
        if grip.is_empty() {
            return Err(Refusal::NeedsSelection("what you want to round".into()));
        }
        let point = |point: Point| self.axes.choose(rounded_point(point, self.coordinates as i32), point);
        let edit = grip.changed(false, point, |reference| Placement {
            matrix: reference.placement.matrix.map(|value| rounded(value, self.matrices as i32)),
            offset: point(reference.placement.offset),
        });
        let counts = vec![Count::new(edit.changes.len(), "line", "lines")];
        Ok(Output { edit, select: Select::Same, counts, ..Output::default() })
    }
}
