//! Mesh data structures and generation.
//!
//! Today this crate provides [`TriMesh`], the plain indexed triangle mesh that
//! importers produce and the renderer consumes, plus a few [`primitives`].
//! Pattern triangulation (P1.6) and state remapping (P2.9) land here later.

pub mod primitives;
mod trimesh;

pub use trimesh::{MeshError, TriMesh};
