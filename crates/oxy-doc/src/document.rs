use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use oxy_pattern::{EditError, Patch, Pattern, PieceId, Recorder};

use crate::{Command, History, Selection};

/// What an edit, undo or redo changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangeSet {
    /// Pieces whose geometry or properties changed, including created and
    /// deleted ones. Meshes and render caches for these must be rebuilt.
    pub pieces: BTreeSet<PieceId>,
    pub seams_changed: bool,
    /// Avatar, solver controls or attachments changed.
    pub scene_changed: bool,
}

impl ChangeSet {
    fn from_patch(patch: &Patch) -> Self {
        Self {
            pieces: patch.affected_pieces(),
            seams_changed: patch.touches_seams(),
            scene_changed: patch.touches_scene(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty() && !self.seams_changed && !self.scene_changed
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
    /// File the document was last opened from or saved to.
    path: Option<PathBuf>,
    snapshot: Option<crate::snapshot::Snapshot>,
    /// History position when last saved; `None` if that state is unreachable.
    saved_at: Option<usize>,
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
            path: None,
            snapshot: None,
            saved_at: Some(0),
        }
    }

    /// Open a `.oxy` project.
    pub fn open(path: &Path) -> Result<Self, crate::project::ProjectError> {
        let mut doc = Self::recover(path)?;
        doc.saved_at = Some(0);
        doc.path = Some(path.to_owned());
        Ok(doc)
    }

    /// Open a recovery copy without adopting the autosave path.
    pub fn recover(path: &Path) -> Result<Self, crate::project::ProjectError> {
        let (pattern, snapshot) =
            crate::project::read_fitting(std::io::BufReader::new(std::fs::File::open(path)?))?;
        let mut doc = Self::new(pattern);
        doc.snapshot = snapshot;
        doc.mark_unsaved();
        Ok(doc)
    }

    /// Hand the loaded cache to the simulator once, outside undo history.
    pub fn take_snapshot(&mut self) -> Option<crate::snapshot::Snapshot> {
        self.snapshot.take()
    }

    /// Save to `path` and remember it as the document's file.
    pub fn save_as(&mut self, path: &Path) -> Result<(), crate::project::ProjectError> {
        self.save_copy(path)?;
        self.remember_save(path);
        Ok(())
    }

    /// Save the current fitting and remember the new path on success.
    pub fn save_fitting(
        &mut self,
        path: &Path,
        snapshot: Option<&crate::snapshot::Snapshot>,
    ) -> Result<(), crate::project::ProjectError> {
        crate::project::save_fitting(&self.pattern, snapshot, path)?;
        self.remember_save(path);
        Ok(())
    }

    fn remember_save(&mut self, path: &Path) {
        self.path = Some(path.to_owned());
        self.saved_at = Some(self.history.position());
    }

    /// Write a copy without changing the document's file or saved state
    /// (autosave / crash recovery).
    pub fn save_copy(&self, path: &Path) -> Result<(), crate::project::ProjectError> {
        crate::project::save_fitting(&self.pattern, self.snapshot.as_ref(), path)
    }

    /// Treat the current state as unsaved (e.g. after crash recovery).
    pub fn mark_unsaved(&mut self) {
        self.saved_at = None;
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether there are changes since the last save (or since creation).
    /// Undoing back to the saved state counts as clean.
    pub fn is_dirty(&self) -> bool {
        self.saved_at != Some(self.history.position())
    }

    /// Display name: file stem, or "Untitled".
    pub fn title(&self) -> String {
        self.path.as_deref().and_then(Path::file_stem).map_or_else(
            || "Untitled".to_owned(),
            |s| s.to_string_lossy().into_owned(),
        )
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
        let before = self.history.position();
        let merged = self.history.push(cmd.label(), patch, cmd.merge_key());
        // The saved state is gone if it was in the discarded redo branch, or
        // if this change merged into the entry that ends at the saved state.
        if self
            .saved_at
            .is_some_and(|s| s > before || (merged && s == before))
        {
            self.saved_at = None;
        }
        self.after_change(&changes);
        Ok(changes)
    }

    /// Forget all undo history (e.g. after building a new document).
    pub fn clear_history(&mut self) {
        self.history.clear();
        self.saved_at = Some(0);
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

    /// Apply a click from any view. An additive click toggles the hit item
    /// and leaves the selection unchanged on a miss. A plain miss clears it.
    pub fn select_click(&mut self, hit: Option<crate::SelItem>, additive: bool) {
        if additive {
            if let Some(item) = hit {
                self.selection.toggle(item);
                self.events.push(DocEvent::SelectionChanged);
            }
        } else {
            self.select(hit);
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
