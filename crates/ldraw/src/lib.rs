//! The LDraw file language: what the lines of a part mean, how they are changed, and what they refer to.

mod colour;
mod document;
mod flatten;
mod library;
mod meaning;
mod outline;
mod parse;
mod solid;
mod texture;

pub use colour::{Colour, Finish, Grain, Paint, Palette, Rgb};
pub use document::{Applied, Change, Difference, Document, Edit, Line, LineId, Outdated, Place};
pub use flatten::{DEEPEST, Flattened, Placed, flatten, flatten_lines};
pub use library::{
    Category, Definition, FileKey, Found, Kind, Layer, Library, Pattern, categories, reference_name, title,
};
pub use meaning::{Backdrop, Constant, Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind};
pub use outline::{Audience, Drawn, Item, Outline};
pub use solid::{Extrusion, Form, Operation as SolidOperation, Setting as SolidSetting, Solid};
pub use texture::{Method, Projection, TextureLine};
