//! Geometry of points, lines, triangles and quads in space.
//!
//! [`Vector`], [`Matrix`] and [`Placement`] work with any [`Scalar`]: exact decimals for what people read and
//! write, 64-bit floats for calculating and 32-bit floats for drawing.

mod key;
mod matrix;
mod near;
mod nearest;
mod vector;

pub use key::VertexKey;
pub use matrix::{Matrix, Placement};
pub use near::Near;
pub use nearest::{nearest_on_segment, nearest_on_triangle, ray_on_triangle};
pub use vector::{Scalar, Vector};
