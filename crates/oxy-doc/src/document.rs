use std::collections::BTreeSet;

use oxy_pattern::{EditError, Patch, Pattern, PieceId, Recorder};

use crate::{Command, History, Selection};

/// What an edit, undo or redo changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet {
    /// Pieces whose geometry or properties changed, including created and
    /// deleted ones. Meshes and render caches for these must be rebuilt.
    pub pieces: BTreeSet<PieceId>,
    pub seams_changed: bool,
}

impl ChangeSet {
    fn from_patch(patch: &Patch) -> Self {
        Self {
            pieces: patch.affected_pieces(),
            seams_changed: patch.touches_seams(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty() && !self.seams_changed
    }
}

/// Notifications for views and derived caches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocEvent {
    PatternChanged(ChangeSet),
    SelectionChanged,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum DocError {
    #[error(transparent)]
    Edit(#[from] EditError),
}

/// The open document.
#[derive(Debug)]
pub struct Document {
    pattern: Pattern,
    history: History,
    pub selection: Selection,
    /// Increments on every change; caches compare against it.
    revision: u64,
    events: Vec<DocEvent>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Pattern::new())
    }
}

impl Document {
    pub fn new(pattern: Pattern) -> Self {
        Self {
            pattern,
            history: History::new(),
            selection: Selection::default(),
            revision: 0,
            events: Vec::new(),
        }
    }

    pub fn pattern(&self) -> &Pattern {
        &self.pattern
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Run a command. Failed commands change nothing; commands that change
    /// nothing are not recorded.
    pub fn execute(&mut self, cmd: &dyn Command) -> Result<ChangeSet, DocError> {
        let mut rec = Recorder::new(&mut self.pattern);
        if let Err(e) = cmd.apply(&mut rec) {
            rec.abort();
            return Err(e.into());
        }
        let patch = rec.finish();
        if patch.is_empty() {
            return Ok(ChangeSet::default());
        }
        let changes = ChangeSet::from_patch(&patch);
        self.history.push(cmd.label(), patch, cmd.merge_key());
        self.after_change(&changes);
        Ok(changes)
    }

    /// Forget all undo history (e.g. after building a new document).
    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    /// End a continuous interaction (e.g. mouse release after a drag), so
    /// the next command starts a new undo entry.
    pub fn end_interaction(&mut self) {
        self.history.seal();
    }

    pub fn undo(&mut self) -> Option<ChangeSet> {
        let changes = ChangeSet::from_patch(self.history.undo(&mut self.pattern)?);
        self.after_change(&changes);
        Some(changes)
    }

    pub fn redo(&mut self) -> Option<ChangeSet> {
        let changes = ChangeSet::from_patch(self.history.redo(&mut self.pattern)?);
        self.after_change(&changes);
        Some(changes)
    }

    /// Replace the selection and notify views.
    pub fn select(&mut self, items: impl IntoIterator<Item = crate::SelItem>) {
        let before = self.selection.clone();
        self.selection.set(items);
        if self.selection != before {
            self.events.push(DocEvent::SelectionChanged);
        }
    }

    /// Take the events emitted since the last call.
    pub fn drain_events(&mut self) -> Vec<DocEvent> {
        std::mem::take(&mut self.events)
    }

    fn after_change(&mut self, changes: &ChangeSet) {
        self.revision += 1;
        self.events.push(DocEvent::PatternChanged(changes.clone()));
        if self.selection.prune(&self.pattern) {
            self.events.push(DocEvent::SelectionChanged);
        }
    }
}
