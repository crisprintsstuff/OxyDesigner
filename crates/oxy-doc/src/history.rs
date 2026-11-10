use oxy_pattern::{Patch, Pattern};

#[derive(Debug)]
struct Entry {
    label: String,
    patch: Patch,
    merge_key: Option<String>,
}

/// Linear undo/redo stack of recorded patches.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<Entry>,
    /// Number of entries currently applied; entries past it are redoable.
    cursor: usize,
    /// When `false`, the next command may merge into the top entry.
    sealed: bool,
    /// Maximum number of undo steps kept (0 = unlimited).
    pub limit: usize,
    /// Entries removed from the front because of `limit`.
    dropped: usize,
}

impl History {
    pub fn new() -> Self {
        Self {
            sealed: true,
            limit: 500,
            ..Default::default()
        }
    }

    /// Record an applied patch. Discards the redo branch. Returns `true`
    /// when the patch merged into the previous entry.
    pub(crate) fn push(&mut self, label: String, patch: Patch, merge_key: Option<String>) -> bool {
        self.entries.truncate(self.cursor);
        if let (false, Some(key), Some(top)) = (self.sealed, &merge_key, self.entries.last_mut())
            && top.merge_key.as_ref() == Some(key)
        {
            top.patch.absorb(patch);
            return true;
        }
        self.entries.push(Entry {
            label,
            patch,
            merge_key,
        });
        self.cursor = self.entries.len();
        self.sealed = false;
        if self.limit > 0 && self.entries.len() > self.limit {
            let excess = self.entries.len() - self.limit;
            self.entries.drain(..excess);
            self.cursor -= excess;
            self.dropped += excess;
        }
        false
    }

    /// Absolute position in the edit timeline (entries applied plus entries
    /// trimmed by the limit). Stable across trimming, so it can mark the
    /// saved state.
    pub fn position(&self) -> usize {
        self.dropped + self.cursor
    }

    /// Stop merging into the top entry (end of a drag or interaction).
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    pub(crate) fn undo(&mut self, pattern: &mut Pattern) -> Option<&Patch> {
        self.sealed = true;
        if self.cursor == 0 {
            return None;
        }
        self.cursor -= 1;
        let e = &self.entries[self.cursor];
        e.patch.revert(pattern);
        Some(&e.patch)
    }

    pub(crate) fn redo(&mut self, pattern: &mut Pattern) -> Option<&Patch> {
        self.sealed = true;
        let e = self.entries.get(self.cursor)?;
        e.patch.apply(pattern);
        self.cursor += 1;
        Some(&e.patch)
    }

    pub fn can_undo(&self) -> bool {
        self.cursor > 0
    }

    pub fn can_redo(&self) -> bool {
        self.cursor < self.entries.len()
    }

    /// Label of the entry `undo` would revert.
    pub fn undo_label(&self) -> Option<&str> {
        self.cursor
            .checked_sub(1)
            .map(|i| self.entries[i].label.as_str())
    }

    /// Label of the entry `redo` would re-apply.
    pub fn redo_label(&self) -> Option<&str> {
        self.entries.get(self.cursor).map(|e| e.label.as_str())
    }

    /// All entry labels, oldest first, and how many are applied.
    pub fn labels(&self) -> (Vec<&str>, usize) {
        (
            self.entries.iter().map(|e| e.label.as_str()).collect(),
            self.cursor,
        )
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.cursor = 0;
        self.dropped = 0;
        self.sealed = true;
    }
}
