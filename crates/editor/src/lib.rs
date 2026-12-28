//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod colour;
mod command;
mod completion;
mod editor;
mod gallery;
mod history;
mod job;
mod painter;
mod part;
mod project;
mod search;
mod settings;
mod stage;
mod store;
mod text;
mod viewing;

pub use colour::{TypedColour, colour_table, read_colour};
pub use command::{Command, Copying, Done, Group, Request, Screen, commands, counted};
pub use completion::{Completion, KINDS, Suggestion};
pub use editor::{Editor, Problem};
pub use gallery::{Cell, Gallery};
pub use history::Step;
pub use job::{Job, JobResult};
pub use painter::{Painter, Painting, Subject};
pub use part::{Answer, Part, PartId, Trial};
pub use project::{
    Archive, Errand, Extracted, Filed, Home, Imported, Mirror, Needed, News, Safety, Saved, Saving, Shelves, Splice,
    Unsaved, Word, WrongName, check_name, extract, file_content, needed_files, new_part, read_stl, shortcut_target,
    spliced, splices, spread, users, uses,
};
pub use search::{Mark, Query, Span};
pub use settings::{Appearance, KeyInUse, OwnColours, PREFERENCES, Preference, Recent, Section, Settings};
pub use stage::{Aim, Display, FaceStyle, Stage, Target, Theme};
pub use store::{
    Built, Entry, Memory, Pack, PackedFile, Packs, Shelf, Store, StoreError, all, build, entries, inflate, is_inside,
    zip,
};
pub use viewing::{Keys, Places, Show, Tab, Viewing, Writing};
