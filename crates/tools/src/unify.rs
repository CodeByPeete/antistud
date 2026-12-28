use std::collections::{BTreeMap, BTreeSet, HashSet};

use decimal::Decimal;
use ldraw::Point;
use mesh::{Near, Vector};

use crate::draft::{Corner, Draft, Extent, Piece};
use crate::settings::{Kind, Unit, choice, settings};
use crate::tool::{Count, Input, Operation, Output, Refusal, Section, Select};
use crate::{Selection, keyed};

choice! {
    /// What points are joined with.
    pub enum Onto {
        /// With each other, in the middle between them.
        Own = "own", "Each other";
        /// With points of the files that the part uses, which stay where they are.
        Files = "files", "Points of used files";
        /// First with each other, then with those of files.
        Both = "both", "Both";
    }
}

const LENGTH: Kind = Kind::Number { least: Decimal::ZERO, most: Decimal::new(1000, 0), unit: Unit::Length };

settings! {
    /// Joins points that are nearly at the same place.
    pub struct JoinClosePoints {
        /// What they are joined with.
        onto: Onto = Onto::Own, "Join with", Onto::KIND, "";
        /// Points of the part that are nearer to each other are joined.
        distance: Decimal = Decimal::new(5, 3), "Nearer than", LENGTH, "", when "onto" = ["own", "both"];
        /// Points that are nearer to one of a file go there.
        file_distance: Decimal = Decimal::new(5, 3), "Nearer to files than", LENGTH, "", when "onto" = ["files", "both"];
        /// Which points count.
        scope: Extent = Extent::Part, "Work on", Extent::KIND, "";
    }
}

/// Points that are nearer to each other than the distance: with each of `with` those of `others` that aren't in a group
/// yet and don't come before it. Only a point that `begins` gets others.
fn groups(
    draft: &Draft,
    with: &[Corner],
    others: &[Corner],
    distance: Decimal,
    begins: impl Fn(&Corner) -> bool,
) -> Vec<(Corner, Vec<Corner>)> {
    let mut near = Near::default();
    near.extend(others.iter().map(|corner| ([draft.point(*corner).real()], *corner)));
    // The exact comparison follows, so the search reaches a little farther.
    let reach = distance.to_f64() * 1.000_001;
    let mut taken = HashSet::new();
    let mut groups = Vec::new();
    for one in with {
        if !taken.insert(*one) || !begins(one) {
            continue;
        }
        let at = draft.point(*one);
        let mut group = Vec::new();
        near.search(at.real(), reach, |other| {
            let way = draft.point(*other) - at;
            if way.dot(way) < distance * distance && taken.insert(*other) {
                group.push(*other);
            }
            reach
        });
        if !group.is_empty() {
            groups.push((*one, group));
        }
    }
    groups
}

impl Operation for JoinClosePoints {
    const ID: &'static str = "unify";
    const TITLE: &'static str = "Join close points";
    const SECTION: Section = Section::Clean;
    const FORMERLY: &'static [&'static str] = &["Unificator"];

    fn run(&self, input: &Input<'_>) -> Result<Output, Refusal> {
        let mut draft = Draft::new(input);
        let chosen = self.scope.corners(&draft)?;
        let uses =
            |corner: Corner, is_wanted: &dyn Fn(&Piece) -> bool| draft.at(corner).any(|(_, piece)| is_wanted(piece));
        let is_own = |corner: &Corner| uses(*corner, &Piece::is_own);
        // Controls of conditional lines in files are no points to join with, unless the part has something there.
        let is_in_file = |corner: &Corner| {
            uses(*corner, &|piece| !piece.is_own())
                && uses(*corner, &|piece| piece.is_own() || piece.ends().contains(corner))
        };
        let mut own: Vec<_> = chosen.iter().copied().filter(is_own).collect();
        let in_files: Vec<_> = chosen.into_iter().filter(is_in_file).collect();
        let fixed: HashSet<_> = in_files.iter().copied().collect();
        let mut joined = BTreeSet::new();
        let mut count = 0;
        let mut join = |draft: &mut Draft, moves: &BTreeMap<Corner, Point>| {
            count += moves.keys().filter(|corner| !joined.contains(*corner)).count();
            draft.move_corners(moves);
            joined.extend(moves.values().filter_map(|place| draft.corner(*place)));
        };
        if self.onto != Onto::Files {
            let begins = |corner: &Corner| self.onto == Onto::Own || !fixed.contains(corner);
            let mut moves = BTreeMap::new();
            for (one, mut group) in groups(&draft, &own, &own, self.distance, begins) {
                group.push(one);
                let Some(middle) = Vector::mean(group.iter().map(|corner| draft.point(*corner))) else { continue };
                moves.extend(group.into_iter().map(|corner| (corner, middle)));
            }
            join(&mut draft, &moves);
            own.retain(|corner| !moves.contains_key(corner));
            own.extend(moves.values().filter_map(|middle| draft.corner(*middle)));
        }
        if self.onto != Onto::Own {
            own.retain(|corner| !fixed.contains(corner));
            let groups = groups(&draft, &in_files, &own, self.file_distance, |_| true);
            let to = |(one, group): (Corner, Vec<Corner>)| group.into_iter().map(move |own| (own, one));
            let moves = groups.into_iter().flat_map(to).map(|(own, one)| (own, draft.point(one))).collect();
            join(&mut draft, &moves);
        }
        let points = draft.round_corners(joined, 6);
        draft.clean_all();
        let counts = vec![Count::new(count, "point joined", "points joined")];
        let select = Select::These(Selection { points: keyed(points), ..Selection::default() });
        Ok(Output { edit: draft.finish(), select, counts, ..Output::default() })
    }
}
