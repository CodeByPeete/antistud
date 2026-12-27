//! The files of a part: where they are, how they are made, saved, brought back and given away.

mod export;
mod files;
mod gather;
mod header;
mod home;
mod mirror;
mod rescue;
mod saving;
mod shelves;
mod shortcut;
mod splice;
mod stl;
mod subfile;

pub use export::{Needed, needed_files, users};
pub(crate) use files::is_draft;
pub use gather::{Archive, Copied};
use header::renamed;
pub use header::{Author, LICENCES, new_part};
pub use home::{Home, WrongName, check_name};
pub use mirror::{Errand, Mirror, Word};
pub use rescue::{Rescued, Safety, Unsaved, sessions};
pub use saving::{Saved, Saving, file_content};
pub use shelves::{News, Shelves};
pub use shortcut::shortcut_target;
pub use splice::{Splice, difference, spliced, splices};
pub use stl::{Imported, read_stl};
pub use subfile::{Extracted, extract, spread};
