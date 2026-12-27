//! Geometry of points, lines, triangles and quads in space.
//!
//! [`Vector`], [`Matrix`] and [`Placement`] work with any [`Scalar`]: exact decimals for what people read and
//! write, 64-bit floats for calculating and 32-bit floats for drawing.

mod box_tree;
pub mod crossing;
mod division;
mod key;
mod matrix;
mod nearest;
pub mod overlap;
mod vector;

pub use box_tree::{Bounds, BoxTree};
pub use division::{Divided, Division, Join};
pub use key::VertexKey;
pub use matrix::{Matrix, Placement};
pub use nearest::{nearest_on_segment, nearest_on_triangle};
pub use vector::{Scalar, Vector};
