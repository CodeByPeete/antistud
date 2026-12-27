use serde::{Deserialize, Serialize};

/// How things are moved by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Handling {
    /// Whether the axes of the part count, and not those of the pivot.
    #[serde(skip)]
    pub is_global: bool,
    /// Whether neighbours still move after something was pasted.
    pub keeps_neighbours: bool,
}
