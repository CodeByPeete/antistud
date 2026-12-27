//! The part editor without a screen: open parts, their history, what is selected, and everything a user can do.
//!
//! [`Editor`] holds the state and changes it; [`Painter`] turns it into pictures; [`Job`] is work that can be done
//! elsewhere. Files are reached only through a [`Store`], and what the editor can't do itself it asks for with a
//! [`Request`].

mod colour;
mod command;
mod editor;
mod gallery;
mod history;
mod job;
mod painter;
mod part;
mod project;
mod settings;
mod stage;
mod store;
mod viewing;

pub use colour::{TypedColour, colour_table, read_colour};
pub use command::{Command, Copying, Done, Group, Request, Screen, commands};
pub use editor::{Editor, Problem};
pub use gallery::{Cell, Gallery};
pub use history::Step;
pub use job::{Job, JobResult};
pub use painter::{Painter, Painting, Subject};
pub use part::{Answer, Part, PartId, Trial};
pub use project::{
    Archive, Author, Copied, Errand, Extracted, Home, Imported, LICENCES, Mirror, Needed, News, Rescued, Safety, Saved,
    Saving, Shelves, Splice, Unsaved, Word, WrongName, check_name, extract, file_content, needed_files, new_part,
    read_stl, sessions, shortcut_target, spliced, splices, spread, users,
};
pub use settings::{Appearance, KeyInUse, OwnColours, PREFERENCES, Preference, Recent, Section, Settings};
pub use stage::{Aim, Display, FaceStyle, Stage, Target, Theme};
pub use store::{
    Built, Entry, Memory, Pack, PackedFile, Packs, Shelf, Store, StoreError, all, build, entries, inflate, is_inside,
    zip,
};
pub use viewing::{Places, Viewing};
