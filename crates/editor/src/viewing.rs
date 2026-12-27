use serde::{Deserialize, Serialize};
use viewport::Camera;

use crate::{Aim, Display};

/// How the user looks at parts: what is shown, from where, and how the page is arranged. It says nothing about the
/// parts themselves.
#[derive(Clone, Debug, PartialEq)]
pub struct Viewing {
    /// From where the part is seen, for each view.
    pub cameras: Vec<Camera>,
    /// What is shown of a part.
    pub display: Display,
    /// What the pointer selects.
    pub aim: Aim,
    /// How far a drag jumps, in units of a part.
    pub snap: f64,
    /// Which places of the page are open.
    pub places: Places,
}

/// Which places of the page are open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Places {
    /// The left side, with what can be taken from.
    pub left: bool,
    /// The right side, with what can be changed.
    pub right: bool,
    /// The text.
    pub text: bool,
    /// Whether the right side shows the tools and not the selection.
    pub tools: bool,
}

impl Default for Viewing {
    fn default() -> Self {
        Self {
            cameras: vec![Camera::turned(30.0, 25.0)],
            display: Display::default(),
            aim: Aim::Faces,
            snap: 1.0,
            places: Places::default(),
        }
    }
}

impl Default for Places {
    fn default() -> Self {
        Self { left: true, right: true, text: true, tools: false }
    }
}
