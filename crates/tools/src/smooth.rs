use std::collections::BTreeMap;

use decimal::Decimal;
use mesh::Vector;

use crate::draft::{Draft, Extent};
use crate::settings::{Axes, Kind, Unit, settings};
use crate::sound::tidied;
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Selection, keyed};

settings! {
    /// Moves points towards the middle of the points around them. Points on an open border stay.
    pub struct Smooth {
        /// How far they move, from staying to all the way; below zero they move away.
        factor: Decimal = Decimal::ONE, "Strength",
            Kind::Number { least: Decimal::new(-1, 0), most: Decimal::ONE, unit: Unit::None },
            "1 moves a point all the way to the middle; below 0 it moves away.";
        /// How often it is done.
        times: u32 = 1, "Times", Kind::Whole { least: 1, most: 9999 }, "";
        /// The coordinates that change.
        axes: Axes = Axes::ALL, "Along", Kind::Axes, "";
        /// Which points move.
        scope: Extent = Extent::Selection, "Work on", Extent::KIND, "";
    }
}

impl Operation for Smooth {
    const ID: &'static str = "smooth";
    const TITLE: &'static str = "Smooth";
    const SECTION: Section = Section::Faces;
    const FORMERLY: &'static [&'static str] = &[];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let rings = self.scope.corners(&draft)?.into_iter().filter_map(|corner| Some((corner, draft.ring(corner)?)));
        let rings: Vec<_> = rings.filter(|(_, ring)| !ring.is_empty()).collect();
        if rings.is_empty() {
            return Err(Refusal::Impossible("No point has surfaces all around it".into()));
        }
        let mut points = draft.points().to_vec();
        for step in 0..self.times {
            let smoothed = rings.iter().filter_map(|(corner, ring)| {
                let middle = Vector::mean(ring.iter().map(|other| points[*other]))?;
                let old = points[*corner];
                Some((*corner, self.axes.choose(middle * self.factor + old * (Decimal::ONE - self.factor), old)))
            });
            for (corner, point) in smoothed.collect::<Vec<_>>() {
                points[corner] = point;
            }
            (input.progress)((step + 1) as f32 / self.times as f32);
        }
        let place = |corner: usize| self.axes.choose(tidied(points[corner]), points[corner]);
        let moves: BTreeMap<_, _> = rings.iter().map(|(corner, _)| (*corner, place(*corner))).collect();
        draft.move_corners(&moves);
        let counts = vec![Count::new(moves.len(), "point moved", "points moved")];
        let select = Select::These(Selection { points: keyed(moves.into_values()), ..Selection::default() });
        Ok(Output { edit: draft.finish(), select, counts, ..Output::default() })
    }
}
