use serde::{Deserialize, Serialize};

/// Red, green and blue from 0 to 1.
pub type Tone = [f32; 3];

/// The colours that belong to the screen and not to the part.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// Lines and points that must be seen on the background.
    pub ink: Tone,
    /// What is held or about to happen.
    pub held: Tone,
    /// Lines on held surfaces.
    pub on_held: Tone,
    /// Front sides, where sides are told apart.
    pub front: Tone,
    /// Back sides.
    pub back: Tone,
    /// Surfaces whose front isn't known.
    pub unknown: Tone,
    /// Points.
    pub point: Tone,
    /// Borders of surfaces.
    pub border: Tone,
    /// Conditional lines that were seen from some direction.
    pub was_seen: Tone,
    /// Conditional lines that were never seen so far.
    pub never_seen: Tone,
    /// The control points of a held conditional line, and the lines to them.
    pub control: Tone,
    /// The three axes.
    pub axes: [Tone; 3],
}

impl Theme {
    /// For a bright background.
    pub const LIGHT: Self = Self {
        ink: [0.106, 0.11, 0.118],
        held: [0.98, 0.784, 0.04],
        on_held: [0.106, 0.11, 0.118],
        front: [0.2, 0.62, 0.36],
        back: [0.8, 0.22, 0.18],
        unknown: [0.25, 0.42, 0.8],
        point: [0.106, 0.11, 0.118],
        border: [0.106, 0.11, 0.118],
        was_seen: [0.553, 0.22, 1.0],
        never_seen: [1.0, 0.44, 0.1],
        control: [0.85, 0.42, 0.04],
        axes: [[0.769, 0.157, 0.11], [0.0, 0.522, 0.169], [0.118, 0.353, 0.659]],
    };

    /// For a dark background.
    pub const DARK: Self =
        Self { ink: [0.93, 0.93, 0.94], point: [0.93, 0.93, 0.94], border: [0.93, 0.93, 0.94], ..Self::LIGHT };
}

impl Default for Theme {
    fn default() -> Self {
        Self::LIGHT
    }
}
