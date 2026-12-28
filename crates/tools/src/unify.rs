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

/// Points that are joined with another one: those of `others` that are nearer to it than the distance. The first one of
/// `with` that is near enough gets a point, and what was joined with another one gets no points itself.
fn groups(
    draft: &Draft,
    with: impl Iterator<Item = Corner>,
    others: &[Corner],
    distance: Decimal,
    is_free: impl Fn(Corner, Corner) -> bool,
) -> Vec<(Corner, Vec<Corner>)> {
    let near = Near::new(others.iter().map(|corner| ([draft.point(*corner).real()], *corner)));
    let mut taken: HashSet<Corner> = HashSet::new();
    let mut groups = Vec::new();
    // The exact comparison follows, so the search reaches a little farther.
    let reach = distance.to_f64() * 1.000_001;
    for one in with {
        if taken.contains(&one) {
            continue;
        }
        let at = draft.point(one);
        let mut group = Vec::new();
        near.search(at.real(), reach, |other| {
            let way = draft.point(*other) - at;
            if !taken.contains(other) && is_free(one, *other) && way.dot(way) < distance * distance {
                group.push(*other);
            }
            reach
        });
        if !group.is_empty() {
            taken.extend(&group);
            groups.push((one, group));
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
        let is_fixed: HashSet<_> = in_files.iter().copied().collect();
        let mut joined = BTreeSet::new();
        let mut count = 0;
        if self.onto != Onto::Files {
            let with = own.iter().copied().filter(|corner| self.onto == Onto::Own || !is_fixed.contains(corner));
            let place: BTreeMap<_, _> = own.iter().enumerate().map(|(place, corner)| (*corner, place)).collect();
            let mut moves = BTreeMap::new();
            for (one, mut group) in groups(&draft, with, &own, self.distance, |one, other| place[&one] < place[&other])
            {
                group.push(one);
                let Some(middle) = Vector::mean(group.iter().map(|corner| draft.point(*corner))) else { continue };
                moves.extend(group.into_iter().map(|corner| (corner, middle)));
            }
            count += moves.len();
            draft.move_corners(&moves);
            joined.extend(moves.values().filter_map(|middle| draft.corner(*middle)));
            own.retain(|corner| !moves.contains_key(corner));
            own.extend(&joined);
        }
        if self.onto != Onto::Own {
            own.retain(|corner| !is_fixed.contains(corner));
            let groups = groups(&draft, in_files.into_iter(), &own, self.file_distance, |_, _| true);
            let to = |one: Corner| draft.point(one);
            let moves: BTreeMap<Corner, Point> =
                groups.into_iter().flat_map(|(one, group)| group.into_iter().map(move |own| (own, to(one)))).collect();
            count += moves.len();
            draft.move_corners(&moves);
            joined.extend(moves.values().filter_map(|place| draft.corner(*place)));
        }
        let points = draft.round_corners(joined, 6);
        draft.clean_all();
        let counts = vec![Count::new(count, "point joined", "points joined")];
        let select = Select::These(Selection { points: keyed(points), ..Selection::default() });
        Ok(Output { edit: draft.finish(), select, counts, ..Output::default() })
    }
}
