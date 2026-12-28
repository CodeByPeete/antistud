//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

pub mod adding;
mod align;
mod colour;
mod edges;
mod extrude;
mod files;
mod flip;
mod grip;
pub mod measure;
pub mod pivot;
mod primitive;
mod rings;
mod round;
mod selection;
mod settings;
mod slant;
mod solids;
mod sound;
mod sweep;
mod text;
mod tool;
mod transform;
mod typing;
mod welding;

pub use align::{Align, Side, SnapToGrid, SpaceEvenly, Spacing};
pub use colour::{RandomColours, Recolour, RemoveColours};
pub use edges::{AddEdges, AngleRange, Open};
pub use extrude::{Extrude, Toward};
pub use flip::Flip;
pub use grip::{Grip, drawn, reshaped};
pub use primitive::{Coverage, Detail, Look, MakePrimitive, Part, TorusSide, coverage};
pub use rings::{Allowed, Otherwise, RingsAndCones, Slope};
pub use round::Round;
pub use selection::{Growth, Kinds, Reach, Scope, Selecting, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Meant, SettingValue, Settings, Setup, Start, Unit, WrongSetting};
pub use slant::Slant;
pub use solids::{Bodies, CombineSolids};
pub use sweep::Sweep;
pub use text::{Background, Fonts, MakeText, Unreadable};
pub use tool::{Count, Input, NewFile, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes, turn};
pub use typing::{Typed, direction, spherical, stepped, typed};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<Flip>(),
    Tool::of::<Recolour>(),
    Tool::of::<RandomColours>(),
    Tool::of::<RemoveColours>(),
    Tool::of::<Round>(),
    Tool::of::<CombineSolids>(),
    Tool::of::<Extrude>(),
    Tool::of::<Sweep>(),
    Tool::of::<MakePrimitive>(),
    Tool::of::<RingsAndCones>(),
    Tool::of::<MakeText>(),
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
