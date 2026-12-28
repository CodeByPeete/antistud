//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod adding;
mod clipboard;
mod colour;
mod command;
mod completion;
mod contents;
mod display;
mod editor;
mod form;
mod gallery;
mod hand;
mod handles;
mod hiding;
mod hint;
mod history;
mod job;
mod letters;
mod movement;
mod naming;
mod numbers;
mod painter;
mod part;
mod picking;
mod pictures;
mod project;
mod search;
mod settings;
mod sketch;
mod stage;
mod stages;
mod status;
mod store;
mod text;
mod theme;
mod viewing;

pub use adding::{Adding, Addition, Pressed, Touch};
pub use colour::{TypedColour, colour_table, read_colour};
pub use command::{Command, Copying, Done, Group, Request, Screen, commands, counted};
pub use completion::{Completion, KINDS, Suggestion};
pub use contents::{Contents, kind_name};
pub use display::{Display, LineStyle};
pub use editor::{Editor, Problem};
pub use form::{Offer, Told};
pub use gallery::{Cell, Gallery};
pub use hand::{Button, Deed, EditDeed, Hand, Press, Sight, ViewDeed};
pub use handles::{Handle, HandleLook, Handles, Handling};
pub use hint::Hint;
pub use history::Step;
pub use job::{Job, JobResult, Work};
pub use naming::{Fit, fit};
pub use part::{Answer, Part, PartId, Trial};
pub use picking::{Combine, Zone};
pub use pictures::Measured;
pub use project::{
    Archive, Errand, Extracted, Filed, Home, Imported, Mirror, Needed, News, Safety, Saved, Saving, Shelves, Splice,
    Unsaved, Word, WrongName, check_name, extract, file_content, needed_files, new_part, read_stl, shortcut_target,
    spliced, splices, spread, users, uses,
};
pub use search::{Mark, Query, Span};
pub use settings::{Appearance, KeyInUse, OwnColours, PREFERENCES, Preference, Recent, SavedLayout, Section, Settings};
pub use sketch::{Form, Role, Sketch};
pub use stage::Stage;
pub use stages::{Shown, Stages};
pub use status::{Status, count};
pub use store::{
    Built, Entry, Memory, Pack, PackedFile, Packs, Shelf, Store, StoreError, all, build, entries, inflate, is_inside,
    zip,
};
pub use theme::{Theme, Tone, ToneOf};
pub use viewing::{
    Act, Aim, Eye, Keys, Mouse, NarrowPlace, Places, Shared, Show, Tab, TextSide, Unit, Viewing, Writing,
};
