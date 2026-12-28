//! The LDraw file language: what the lines of a part mean, how they are changed, and what they refer to.

mod colour;
mod document;
mod flatten;
mod library;
mod meaning;
mod outline;
mod parse;
pub mod primitive;
mod solid;
mod texture;

pub use colour::{Colour, Finish, Grain, Paint, Palette, Rgb};
pub use document::{Applied, Change, Difference, Document, Edit, Line, LineId, Outdated, Place};
pub use flatten::{DEEPEST, Flattened, Placed, flatten, flatten_lines};
pub use library::{Definition, FileKey, Found, Layer, Library};
pub use meaning::{Backdrop, Constant, Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind};
pub use outline::{Audience, Drawn, Item, Outline};
pub use solid::{
    Compiled, Detail, Form, Operation as SolidOperation, Origin, Setting as SolidSetting, Solid, compile, swept,
};
pub use texture::{
    DataLimit, FoundPicture, Method, Picture, Pictures, Projection, TextureLine, read_data, textured, write_data,
};
