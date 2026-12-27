//! Draws a [`Scene`] and finds what is under a point of the screen.
//!
//! It knows nothing of part files: whoever fills the Scene decides what is shown in which [`Layer`] and how the
//! [`Look`] draws it. [`Renderer`] needs WebGPU, WebGL2 or Vulkan; picking needs no graphics at all.

mod camera;
mod gpu;
mod pick;
mod renderer;
mod scene;

pub use camera::{Area, Camera, Frame};
pub use pick::{Covering, Hit, HitKind, Trees};
pub use renderer::{Lost, Picture, Renderer, Screen, SetupError};
pub use scene::{
    Face, FaceMode, Ink, Instance, Layer, Look, Mark, Model, Scene, Side, Stroke, StrokeRule, StrokeStyle, Tag, View,
};

/// A place of the screen that a [`Renderer`] can draw into.
pub use wgpu::SurfaceTarget;
