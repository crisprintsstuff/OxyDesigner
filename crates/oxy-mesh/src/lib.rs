//! Mesh data structures and generation.
//!
//! - [`TriMesh`]: the plain indexed triangle mesh that importers produce and
//!   the renderer consumes, plus a few [`primitives`].
//! - [`region`]: quality constrained-Delaunay triangulation of 2D regions,
//!   used to mesh pattern pieces (P1.6).
//!
//! - [`remap`]: transfer cloth fields between rest triangulations.

pub mod primitives;
pub mod region;
pub mod remap;
mod trimesh;

pub use trimesh::{MeshError, TriMesh};
