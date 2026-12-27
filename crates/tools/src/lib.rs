//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

mod align;
mod colour;
mod diagonal;
mod divide;
mod draft;
mod edges;
mod extrude;
mod files;
mod flip;
mod grip;
pub mod measure;
pub mod pivot;
mod rectangles;
mod round;
mod selection;
mod settings;
mod slant;
mod sound;
mod tool;
mod transform;
mod triangles;
mod typing;
mod welding;

pub use align::{Align, Side, SnapToGrid, SpaceEvenly, Spacing};
pub use colour::{RandomColours, Recolour, RemoveColours};
pub use diagonal::TurnDiagonal;
pub use divide::SplitLines;
pub use draft::Extent;
pub use edges::{AddEdges, AngleRange, Open};
pub use extrude::{Extrude, Toward};
pub use flip::Flip;
pub use grip::{Grip, drawn, reshaped};
pub use rectangles::JoinRectangles;
pub use round::Round;
pub use selection::{Growth, Kinds, Reach, Scope, Selecting, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Meant, SettingValue, Settings, Setup, Start, Unit, WrongSetting};
pub use slant::Slant;
pub use tool::{Count, Input, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes, turn};
pub use triangles::SplitTriangles;
pub use typing::{Typed, direction, spherical, stepped, typed};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<SplitLines>(),
    Tool::of::<JoinRectangles>(),
    Tool::of::<SplitTriangles>(),
    Tool::of::<TurnDiagonal>(),
    Tool::of::<Flip>(),
    Tool::of::<Recolour>(),
    Tool::of::<RandomColours>(),
    Tool::of::<RemoveColours>(),
    Tool::of::<Round>(),
    Tool::of::<Extrude>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
    Tool::of::<Align>(),
    Tool::of::<SpaceEvenly>(),
    Tool::of::<SnapToGrid>(),
    Tool::of::<Slant>(),
];
