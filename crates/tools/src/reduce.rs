use std::collections::{BTreeSet, HashSet};

use crate::draft::{Corner, Draft};
use crate::settings::{Kind, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section};
use crate::triangles::split_quad;

/// How many degrees a surface may turn.
const TURN: f64 = 3.0;

settings! {
    /// Leaves out points that the form of a part doesn't need.
    pub struct Reduce {
        /// Whether edges between two colours stay.
        keep_colours: bool = false, "Keep patterns", Kind::Switch, "Edges between two colours stay where they are.";
    }
}

/// A point beside this one that it can be moved to without changing the form: both have only the two surfaces between
/// them in common, and all others at the point stay as they face and don't become a line.
fn target(draft: &Draft, corner: Corner, keep_colours: bool) -> Option<Corner> {
    let faces: Vec<_> = draft.faces_at(corner).map(|(_, face)| face).collect();
    let beside: BTreeSet<_> =
        faces.iter().flat_map(|face| face.corners()).copied().filter(|other| *other != corner).collect();
    if faces.is_empty() || beside.len() != faces.iter().map(|face| face.corners().len() - 2).sum() {
        return None;
    }
    let ring = draft.sorted(beside);
    if !faces.iter().all(|face| face.is_own()) {
        return None;
    }
    if keep_colours && faces.iter().any(|face| face.shape.colour != faces[0].shape.colour) {
        return None;
    }
    let normal = |corners: [Corner; 3]| {
        let [a, b, c] = corners.map(|corner| draft.point(corner));
        (b - a).cross(c - a)
    };
    let stays = |to: Corner| {
        faces.iter().filter(|face| !face.corners().contains(&to)).all(|face| {
            let corners = face.corners();
            let at = corners.iter().position(|other| *other == corner).unwrap_or(0);
            let [b, c] = [1, 2].map(|step| corners[(at + step) % corners.len()]);
            let facing = |at| normal([at, b, c]).unit();
            facing(corner).zip(facing(to)).is_some_and(|(before, after)| before.angle(after) <= TURN)
        })
    };
    ring.iter().copied().find(|to| {
        let beside: HashSet<_> = draft.faces_at(*to).flat_map(|(_, face)| face.corners()).collect();
        draft.faces_between([corner, *to]).len() == 2
            && ring.iter().filter(|other| *other != to && beside.contains(other)).count() == 2
            && stays(*to)
    })
}

impl Operation for Reduce {
    const ID: &'static str = "reduce";
    const TITLE: &'static str = "Use fewer triangles";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["Mesh Reducer"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        for id in draft.own_faces() {
            if let Some(halves) = draft.get(id).and_then(|piece| split_quad(&piece.shape)) {
                draft.swap(id, halves);
            }
        }
        let mut count = 0;
        loop {
            let before = count;
            for corner in draft.corners().collect::<Vec<_>>() {
                if let Some(to) = target(&draft, corner, self.keep_colours) {
                    let to = draft.point(to);
                    draft.move_corners(&[(corner, to)].into());
                    count += 1;
                }
            }
            if count == before {
                break;
            }
            draft.clean_all();
        }
        if count == 0 {
            return Err(Refusal::Impossible("The form of the part needs all its points".into()));
        }
        let counts = vec![Count::new(count, "point left out", "points left out")];
        Ok(Output { edit: draft.finish(), counts, ..Output::default() })
    }
}
