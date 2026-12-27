//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

mod crossing;
mod cut_crossing;
mod edges;
mod grip;
mod pattern;
mod round;
mod selection;
mod settings;
mod sound;
mod tool;
mod transform;
mod welding;

pub use crossing::{CrossingEdges, CrossingPoints, Meeting, Reference};
pub use cut_crossing::CutCrossing;
pub use edges::{AddEdges, AngleRange, Open};
pub use grip::Grip;
pub use pattern::Pattern;
pub use round::Round;
pub use selection::{Scope, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Lines, Settings, Setup, Start, Unit, WrongSetting};
pub use tool::{Count, Hidden, Input, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<CrossingEdges>(),
    Tool::of::<CrossingPoints>(),
    Tool::of::<Round>(),
    Tool::of::<CutCrossing>(),
    Tool::of::<Pattern>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
];
