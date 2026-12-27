use std::collections::{BTreeMap, BTreeSet};

use ldraw::{LineId, Point};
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
