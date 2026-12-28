//! Everything that changes a part by itself.
//!
//! A [`Tool`] takes a part, what is selected and its settings, and answers with an [`Edit`](ldraw::Edit). It knows no
//! window, no clock and no chance, so the same input always gives the same result. [`TOOLS`] lists all of them.

mod edges;
mod grip;
mod selection;
mod settings;
mod sort;
mod tool;
mod welding;

pub use edges::{AddEdges, AngleRange, Open};
pub use grip::Grip;
pub use selection::{Scope, Selection, keyed};
pub use settings::{Choice, Field, Kind, SettingValue, Settings, Setup, Unit, WrongSetting};
pub use sort::{Sort, reorder};
pub use tool::{Count, Input, Operation, Output, Refusal, Select, Tool};

/// All tools.
pub const TOOLS: &[Tool] = &[Tool::of::<AddEdges>(), Tool::of::<Sort>()];
