//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

pub mod adding;
mod carried;
mod clip;
mod edges;
mod grip;
pub mod measure;
mod motion;
pub mod pivot;
mod round;
mod selection;
mod settings;
mod snap;
mod sort;
mod sound;
mod tool;
mod transform;
mod welding;

pub use carried::Carried;
pub use clip::Clip;
pub use edges::{AddEdges, AngleRange, Open};
pub use grip::Grip;
pub use motion::Motion;
pub use round::Round;
pub use selection::{Growth, Kinds, Reach, Scope, Selecting, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, SettingValue, Settings, Setup, Start, Unit, WrongSetting};
pub use snap::{Snap, SnapSize, SnapValue, Steps, whole};
pub use sort::{Sort, reorder};
pub use tool::{Count, Input, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes, turn};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<Round>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
    Tool::of::<Sort>(),
];
