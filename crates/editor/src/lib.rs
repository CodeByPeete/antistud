//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod command;
mod editor;
mod history;
mod job;
mod painter;
mod part;
mod settings;
mod stage;
mod store;
mod viewing;

pub use command::{Command, Done, Group, Request, commands};
pub use editor::{Editor, Problem};
pub use history::Step;
pub use job::{Job, JobResult};
pub use painter::{Painter, Painting, Subject};
pub use part::{Answer, Part, PartId, Trial};
pub use settings::Settings;
pub use stage::{Aim, Display, FaceStyle, Stage, Target, Theme};
pub use store::{Store, StoreError};
pub use viewing::{Places, Viewing};
