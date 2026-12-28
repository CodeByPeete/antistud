//! Geometry of points, lines, triangles and quads in space.
//!
//! [`Vector`], [`Matrix`] and [`Placement`] work with any [`Scalar`]: exact decimals for what people read and
//! write, 64-bit floats for calculating and 32-bit floats for drawing.

mod bounds;
mod bulges;
mod folds;
mod key;
mod matrix;
mod nearest;
mod vector;

pub use bounds::Bounds;
pub use bulges::{Facet, bulges};
pub use folds::{Fold, Folds};
pub use key::VertexKey;
pub use matrix::{Matrix, Placement};
pub use nearest::{nearest_on_segment, nearest_on_triangle};
pub use vector::{Scalar, Vector};
