//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod adding;
mod carrying;
mod clipboard;
mod command;
mod completion;
mod contents;
mod display;
mod editor;
mod form;
mod hand;
mod handles;
mod hiding;
mod hint;
mod history;
mod job;
mod layout;
mod letters;
mod movement;
mod numbers;
mod painter;
mod part;
mod picking;
mod pictures;
mod search;
mod settings;
mod sketch;
mod snap;
mod stage;
mod stages;
mod status;
mod steering;
mod store;
mod text;
mod theme;
mod viewing;
mod viewpoint;

pub use adding::{Adding, Addition, Pressed, Touch};
pub use clipboard::Clip;
pub use command::{Command, Done, Group, Request, commands, counted};
pub use completion::{Completion, KINDS, Suggestion};
pub use contents::{Contents, kind_name};
pub use display::{Display, FaceStyle, LineStyle};
pub use editor::{Editor, Problem};
pub use form::{Offer, Told};
pub use hand::{Button, Deed, EditDeed, Hand, Press, Sight, ViewDeed};
pub use handles::{Handle, HandleLook, Handles, Handling, Motion};
pub use hint::Hint;
pub use history::Step;
pub use job::{Job, JobResult, Work};
pub use layout::{Direction, Divider, Layout, Split, ViewCount};
pub use part::{Answer, Part, PartId, Trial};
pub use picking::{Combine, Zone};
pub use pictures::Measured;
pub use search::{Mark, Query, Span};
pub use settings::{SavedLayout, Settings};
pub use sketch::{Form, Role, Sketch};
pub use snap::{Snap, SnapSize, SnapValue, Steps};
pub use stage::Stage;
pub use stages::{Shown, Stages};
pub use status::{Status, count};
pub use steering::{Held, Steering, SteeringKind, USUAL_SCALE, between, border, zoomed};
pub use store::{Store, StoreError};
pub use theme::{Theme, Tone, ToneOf};
pub use viewing::{
    Act, Aim, Eye, Keys, Mouse, NarrowPlace, Places, Shared, Show, Tab, TextSide, Unit, Viewing, Writing,
};
pub use viewpoint::{Corner, Viewpoint};
