//! The LDraw file language: what the lines of a part mean, how they are changed, and what they refer to.

mod check;
mod colour;
mod document;
mod facts;
mod flatten;
mod header;
mod inline;
mod issue;
mod library;
mod meaning;
mod outline;
mod parse;
mod repair;
mod solid;
mod table;
mod texture;
mod words;

pub use check::{Author, Checks, Limits, Subject};
pub use colour::{Colour, Finish, Grain, Paint, Palette, Rgb};
pub use document::{Applied, Change, Difference, Document, Edit, Line, LineId, Outdated, Place};
pub use flatten::{DEEPEST, Flattened, Placed, flatten, flatten_lines};
pub use header::{Header, HeaderField, LICENCES, categories};
pub use inline::{Inlining, inline, restore};
pub use issue::{Detail, Issue, IssueKind, Repair, Severity};
pub use library::{
    Category, Definition, FileKey, Found, Kind, Layer, Library, Pattern, primitive_categories, reference_name, title,
};
pub use meaning::{Backdrop, Constant, Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind};
pub use outline::{Audience, Drawn, Item, Outline};
pub use repair::fix;
pub use solid::{Extrusion, Form, Operation as SolidOperation, Setting as SolidSetting, Solid};
pub use texture::{Method, Projection, TextureLine};
pub use words::calculated;
