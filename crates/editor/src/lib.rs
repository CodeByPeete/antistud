//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod adding;
mod clipboard;
mod command;
mod display;
mod editor;
mod form;
mod hand;
mod handles;
mod history;
mod job;
mod layout;
mod movement;
mod numbers;
mod painter;
mod part;
mod pictures;
mod settings;
mod sketch;
mod snap;
mod stage;
mod stages;
mod status;
mod steering;
mod store;
mod theme;
mod viewing;
mod viewpoint;

pub use adding::{Adding, Addition};
pub use clipboard::Clip;
pub use command::{Command, Done, Group, Request, commands};
pub use display::{Display, FaceStyle, LineStyle};
pub use editor::{Editor, Problem};
pub use form::{Offer, Told};
pub use hand::{Button, Deed, EditDeed, Hand, Press, Sight, ViewDeed};
pub use handles::{Handle, HandleLook, Handles, Handling, Motion};
pub use history::Step;
pub use job::{Job, JobResult, Work};
pub use layout::{Direction, Divider, Layout, Split, ViewCount};
pub use painter::{Painter, Painting, Subject};
pub use part::{Answer, Part, PartId, Trial};
pub use pictures::Measured;
pub use settings::{SavedLayout, Settings};
pub use sketch::{Form, Role, Sketch};
pub use snap::{Snap, SnapSize, SnapValue, Steps};
pub use stage::{Stage, Target};
pub use stages::{Shown, Stages};
pub use status::{Status, count, kind_name, overview, selected};
pub use steering::{Held, Steering, SteeringKind, USUAL_SCALE, between, border, zoomed};
pub use store::{Store, StoreError};
pub use theme::{Theme, Tone};
pub use viewing::{Act, Aim, Eye, Mouse, NarrowPlace, Places, Shared, TextSide, Unit, Viewing};
pub use viewpoint::{Corner, Viewpoint};
