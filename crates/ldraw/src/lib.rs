//! The LDraw file language: what the lines of a part mean, how they are changed, and what they refer to.

mod colour;
mod document;
mod meaning;
mod parse;
mod solid;
mod texture;

pub use colour::{Colour, Finish, Grain, Paint, Palette, Rgb};
pub use document::{Applied, Change, Difference, Document, Edit, Line, LineId, Outdated, Place};
pub use meaning::{Backdrop, Constant, Facing, Fault, Meaning, Point, Reference, Shape, ShapeKind};
pub use solid::{Extrusion, Form, Operation as SolidOperation, Setting as SolidSetting, Solid};
pub use texture::{Method, Projection, TextureLine};
