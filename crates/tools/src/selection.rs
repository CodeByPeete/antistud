use std::collections::{BTreeMap, BTreeSet};

use ldraw::{LineId, Placed, Point};
use mesh::VertexKey;
use serde::{Deserialize, Serialize};

use crate::settings::choice;

/// What is selected in a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    /// The lines.
    pub lines: BTreeSet<LineId>,
    /// Single shapes that come with a reference which isn't selected as a whole: its line and
    /// [`Placed::inside`](ldraw::Placed::inside). They can be looked at and copied, but not changed.
    pub inside: BTreeSet<(LineId, u32)>,
    /// The points, wherever they are used.
    #[serde(with = "points")]
    pub points: BTreeMap<VertexKey, Point>,
}

/// Sends the points alone, as their keys follow from them.
mod points {
    use super::{BTreeMap, Deserialize, Point, Serialize, VertexKey, keyed};
    use serde::{Deserializer, Serializer};

    pub fn serialize<S: Serializer>(points: &BTreeMap<VertexKey, Point>, to: S) -> Result<S::Ok, S::Error> {
        points.values().collect::<Vec<_>>().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeMap<VertexKey, Point>, D::Error> {
        Ok(keyed(Vec::<Point>::deserialize(from)?))
    }
}

/// Points by their keys, as a [`Selection`] has them.
pub fn keyed(points: impl IntoIterator<Item = Point>) -> BTreeMap<VertexKey, Point> {
    points.into_iter().map(|point| (VertexKey::new(point), point)).collect()
}

impl Selection {
    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.inside.is_empty() && self.points.is_empty()
    }

    /// The one line that is selected, if nothing else is.
    pub fn single(&self) -> Option<LineId> {
        let is_single = self.lines.len() == 1 && self.inside.is_empty() && self.points.is_empty();
        self.lines.first().copied().filter(|_| is_single)
    }

    /// Whether a single point is all that is selected.
    pub fn is_one_point(&self) -> bool {
        self.points.len() == 1 && self.lines.is_empty() && self.inside.is_empty()
    }

    /// Whether a shape is selected, by itself or with the file it comes with.
    pub fn holds(&self, placed: &Placed) -> bool {
        self.lines.contains(&placed.line)
            || placed.inside.is_some_and(|inside| self.inside.contains(&(placed.line, inside)))
    }
}

/// Which kinds of things can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kinds {
    /// Points.
    pub points: bool,
    /// Edges and distances.
    pub lines: bool,
    /// Surfaces with three corners, and angles.
    pub triangles: bool,
    /// Surfaces with four corners.
    pub quads: bool,
    /// Conditional lines.
    pub conditionals: bool,
}

impl Kinds {
    /// Everything.
    pub const ALL: Self = Self { points: true, lines: true, triangles: true, quads: true, conditionals: true };
}

impl Default for Kinds {
    fn default() -> Self {
        Self::ALL
    }
}

/// How a selection grows to what is around it or like it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Growth {
    /// Only what has a colour that occurs in the selection.
    pub same_colour: bool,
    /// Only the kinds that occur in the selection.
    pub same_kind: bool,
    /// Only surfaces whose direction differs at most by this many degrees. Below zero, it makes no difference which
    /// side is the front.
    pub angle: Option<f64>,
    /// Points nearer than this count as one.
    pub distance: Option<f64>,
    /// Neighbours have to share a whole edge and not only a point.
    pub by_edges: bool,
    /// Only what is hidden, instead of only what is shown.
    pub hidden: bool,
    /// Nothing that belongs to a subpart.
    pub without_subparts: bool,
    /// A subpart is taken as a whole as soon as something of it is taken.
    pub whole_subparts: bool,
    /// Lines (type 2) are a border.
    pub stops_at_edges: bool,
}

choice! {
    /// What a tool looks at.
    pub enum Scope {
        /// All of the part, with the content of its files.
        Everything = "everything", "Whole part";
        /// The lines of the part itself.
        OwnLines = "own", "Without subfiles";
        /// What is selected.
        Selection = "selection", "Selection";
    }
}
