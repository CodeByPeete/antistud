//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

mod divide;
mod draft;
mod edges;
mod grip;
mod rectangles;
mod round;
mod selection;
mod settings;
mod sound;
mod tool;
mod transform;
mod triangles;
mod turn;
mod welding;

pub use divide::SplitLines;
pub use draft::Extent;
pub use edges::{AddEdges, AngleRange, Open};
pub use grip::Grip;
pub use rectangles::JoinRectangles;
pub use round::Round;
pub use selection::{Scope, Selection, keyed};
pub use settings::{Axes, Choice, Field, Kind, Settings, Setup, Start, Unit, WrongSetting};
pub use tool::{Count, Input, Operation, Output, Refusal, Section, Select, Tool};
pub use transform::{Axis, AxisPair, Move, Rotate, Scale, SetCoordinates, SwapAxes};
pub use triangles::SplitTriangles;
pub use turn::TurnDiagonal;

/// All tools, section by section.
pub const TOOLS: &[Tool] = &[
    Tool::of::<AddEdges>(),
    Tool::of::<SplitLines>(),
    Tool::of::<JoinRectangles>(),
    Tool::of::<SplitTriangles>(),
    Tool::of::<TurnDiagonal>(),
    Tool::of::<Round>(),
    Tool::of::<Move>(),
    Tool::of::<Rotate>(),
    Tool::of::<Scale>(),
    Tool::of::<SetCoordinates>(),
    Tool::of::<SwapAxes>(),
];
