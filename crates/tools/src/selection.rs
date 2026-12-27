use std::collections::{BTreeMap, BTreeSet};

use ldraw::{LineId, Point};
use mesh::VertexKey;

use crate::settings::choice;

/// What is selected in a part: lines, and points of whatever draws them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    /// The lines.
    pub lines: BTreeSet<LineId>,
    /// The points.
    pub points: BTreeMap<VertexKey, Point>,
}

impl Selection {
    /// Whether nothing is selected.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.points.is_empty()
    }
}

choice! {
    /// What a tool looks at.
    pub enum Scope {
        /// All of the part, with the content of its files.
        Everything = "everything", "Whole part";
        /// The lines of the part itself.
        OwnLines = "own", "Without subfiles";
        /// The selected lines.
        Selection = "selection", "Selection";
    }
}
