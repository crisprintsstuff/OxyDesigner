//! 2D sewing pattern model: pieces, outline edges, internal lines, notches
//! and seams. See `docs/PATTERN_SYSTEM.md`.
//!
//! - [`Pattern`] stores everything and answers queries (curves, lengths,
//!   polygons, hit testing).
//! - [`Recorder`] is the only way to change a pattern. It records a
//!   [`Patch`] that undoes and redoes the change exactly.
//! - [`ops`] holds the editing operations (create pieces, move points,
//!   split edges, sew, …) built on the recorder.
//! - [`linked`] repeats edits on a piece's linked mirror.
//! - [`Pattern::seam_match`] lines up the two sides of a seam by their notches.
//! - [`lint`] reports problems such as self-intersections and seam
//!   length mismatches.
//! - [`mesh`] triangulates pieces for simulation, mapping boundary vertices
//!   back to pattern edges.
//!
//! Units: metres. Geometry is piece-local; each piece has a canvas transform.

mod arena;
mod edit;
pub mod linked;
pub mod lint;
mod matching;
pub mod mesh;
mod model;
pub mod ops;
mod pattern;
pub mod snap;

pub use arena::{Arena, Key};
pub use edit::{Patch, Recorder};
mod scene;
pub use matching::{SeamMatch, SideNotch};
pub use model::*;
pub use ops::{Dart, EditError};
pub use pattern::{Hit, Pattern};
pub use scene::{Avatar, Pin, Scene, Simulation};
