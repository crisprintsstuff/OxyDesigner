//! wgpu renderer for OxyDesigner.
//!
//! The renderer draws into offscreen [`ViewTarget`]s. The application shows
//! the resolved texture inside its UI (see ADR-0002), so this crate has no
//! dependency on windowing or UI libraries.
//!
//! - [`Viewport3d`]: lit meshes and a ground grid, viewed with an [`OrbitCamera`].
//! - [`Canvas2d`]: the 2D pattern canvas — procedural grid plus filled and
//!   outlined shapes, viewed with a [`Camera2d`].

mod camera;
mod canvas2d;
mod target;
mod viewport3d;

pub use camera::{Camera2d, OrbitCamera};
pub use canvas2d::{Canvas2d, Shape2d};
pub use target::{COLOR_FORMAT, DEPTH_FORMAT, SAMPLE_COUNT, ViewTarget};
pub use viewport3d::{MeshHandle, Viewport3d};

pub use wgpu;

/// Linear RGBA colour.
pub type Rgba = [f32; 4];
