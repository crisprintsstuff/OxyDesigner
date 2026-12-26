//! The document model: the pattern being edited plus its undo/redo history,
//! selection and change notifications (ADR-0005).
//!
//! Every edit is a [`Command`] run through [`Document::execute`]. The
//! command makes its changes through an [`oxy_pattern::Recorder`], and the
//! resulting [`oxy_pattern::Patch`] goes on the [`History`], so undo and redo
//! are exact by construction. Consecutive commands with the same
//! [`Command::merge_key`] (for example, the steps of one drag) merge into a
//! single undo entry until [`Document::end_interaction`] is called.

mod command;
mod document;
pub mod drape;
pub mod fitting;
mod fold;
mod history;
pub mod project;
pub mod sample;
mod selection;
pub mod snapshot;

pub use command::{Command, PatternCommand};
pub use document::{ChangeSet, DocError, DocEvent, Document};
pub use history::History;
pub use selection::{SelItem, Selection};
