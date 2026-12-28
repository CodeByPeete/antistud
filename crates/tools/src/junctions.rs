use decimal::Decimal;

use crate::draft::{Draft, Extent, Piece};
use crate::join::Edges;
use crate::settings::{Kind, Unit, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Selection, keyed};

/// Farther than anything can be from anything else.
const ANYWHERE: Decimal = Decimal::new(1_000_000, 0);

settings! {
    /// Finds corners of surfaces that lie on an edge of other surfaces, and gives that edge a corner there.
    pub struct CloseTJunctions {
        /// Whether nothing changes.
        only_find: bool = false, "Only find them", Kind::Switch, "Selects the points and changes nothing.";
        /// How far the points may be away from the edge.
        distance: Decimal = Decimal::new(1, 3), "Largest gap",
            Kind::Number { least: Decimal::ZERO, most: ANYWHERE, unit: Unit::Length },
            "With a large one, points on an open border of the part move to far edges too.";
        /// Which points count.
        scope: Extent = Extent::Part, "Work on", Extent::KIND, "";
    }
}

impl Operation for CloseTJunctions {
    const ID: &'static str = "close-t-junctions";
    const TITLE: &'static str = "Close T-junctions";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["T-Junction Finder"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let mut edges = Edges::new(&draft, |_| false);
        let mut found = Vec::new();
        for corner in self.scope.corners(&draft)? {
            if draft.ring(corner).is_some() {
                continue;
            }
            let is_beside = |_, piece: &Piece| piece.corners().contains(&corner);
            let from = draft.point(corner);
            let Some((edge, place)) = edges.nearest(&draft, from, self.distance.to_f64(), is_beside) else { continue };
            if self.only_find {
                found.push(from);
            } else {
                edges.attach(&mut draft, corner, edge, place);
                found.push(place);
            }
        }
        if !self.only_find && !found.is_empty() {
            draft.clean_all();
        }
        let counts = vec![Count::new(found.len(), "T-junction", "T-junctions")];
        let select = Select::These(Selection { points: keyed(found), ..Selection::default() });
        Ok(Output { edit: draft.finish(), select, counts, ..Output::default() })
    }
}
