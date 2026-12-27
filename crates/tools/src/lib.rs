//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

mod edges;
mod grip;
mod primitive;
mod rings;
mod round;
mod selection;
mod settings;
mod sound;
mod text;
mod tool;
mod transform;
mod welding;

pub use edges::{AddEdges, AngleRange, Open};
pub use grip::Grip;
pub use primitive::{Coverage, Detail, Look, MakePrimitive, Part, TorusSide, coverage};
pub use rings::{Allowed, Otherwise, RingsAndCones, Slope};
pub use round::Round;
pub use selection::{Scope, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Settings, Setup, Start, Unit, WrongSetting};
pub use text::{Background, Fonts, MakeText, Unreadable};
pub use tool::{Count, Input, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes};

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<Round>(),
    Tool::of::<MakePrimitive>(),
    Tool::of::<RingsAndCones>(),
    Tool::of::<MakeText>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
];
