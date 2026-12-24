//! Math and geometry primitives for OxyDesigner.
//!
//! - 3D math re-exports [`glam`] (`f32`, SIMD-friendly) for meshes, rendering
//!   and simulation.
//! - 2D pattern geometry uses `f64` ([`DVec2`]) because patterns are edited
//!   many times and span metres at sub-millimetre precision.
//!
//! Units: all lengths are in **metres** unless a name says otherwise.

pub mod aabb;
pub mod curve;
pub mod polygon;
pub mod ray;
pub mod transform;

pub use aabb::{Aabb2, Aabb3};
pub use curve::{Curve2, DEFAULT_ACCURACY};
pub use glam::{self, DMat2, DMat3, DVec2, DVec3, Mat2, Mat3, Mat4, Quat, Vec2, Vec3, Vec3A, Vec4};
pub use polygon::{
    Orientation, offset_polyline, orient2d, point_in_polygon, polygon_self_intersects, signed_area,
};
pub use ray::{Plane, Ray3};
pub use transform::Transform2;
