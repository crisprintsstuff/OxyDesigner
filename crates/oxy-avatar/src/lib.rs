//! Avatars: landmarks, measurements and placement anchors.
//!
//! [`import`] turns a mesh (and its joints, if the file has a skeleton) into
//! an upright body in metres that faces +Z. [`Landmarks`] are its joint
//! positions. [`Body`] measures the mesh around them and gives the
//! [`Anchor`]s that pieces are placed on (`docs/SIMULATION.md` §7).
//!
//! Skinning, poses and clips are planned in P6.1 of
//! `docs/IMPLEMENTATION_PLAN.md`.

mod body;
pub mod import;
mod joints;
mod landmarks;
mod section;

pub use body::{Anchor, Body, BodyPart, Measurements};
pub use joints::Joint;
pub use landmarks::Landmarks;
