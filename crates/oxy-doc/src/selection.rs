use std::collections::BTreeSet;

use oxy_pattern::{EdgeId, LineId, Pattern, PieceId, SeamId, VertexId};

/// Something that can be selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelItem {
    Piece(PieceId),
    Vertex(VertexId),
    Edge(EdgeId),
    Line(LineId),
    Seam(SeamId),
}

/// The current selection. Not part of undo history.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    items: BTreeSet<SelItem>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn contains(&self, item: SelItem) -> bool {
        self.items.contains(&item)
    }

    pub fn iter(&self) -> impl Iterator<Item = SelItem> + '_ {
        self.items.iter().copied()
    }

    pub fn set(&mut self, items: impl IntoIterator<Item = SelItem>) {
        self.items = items.into_iter().collect();
    }

    pub fn add(&mut self, item: SelItem) {
        self.items.insert(item);
    }

    /// Add if absent, remove if present (Shift/Ctrl-click).
    pub fn toggle(&mut self, item: SelItem) {
        if !self.items.remove(&item) {
            self.items.insert(item);
        }
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn pieces(&self) -> Vec<PieceId> {
        self.iter()
            .filter_map(|i| {
                if let SelItem::Piece(p) = i {
                    Some(p)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn vertices(&self) -> Vec<VertexId> {
        self.iter()
            .filter_map(|i| {
                if let SelItem::Vertex(v) = i {
                    Some(v)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn lines(&self) -> Vec<LineId> {
        self.iter()
            .filter_map(|i| {
                if let SelItem::Line(l) = i {
                    Some(l)
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn edges(&self) -> Vec<EdgeId> {
        self.iter()
            .filter_map(|i| {
                if let SelItem::Edge(e) = i {
                    Some(e)
                } else {
                    None
                }
            })
            .collect()
    }

    /// Drop items that no longer exist (after undo, redo or delete).
    /// Returns `true` if anything was removed.
    pub fn prune(&mut self, p: &Pattern) -> bool {
        let before = self.items.len();
        self.items.retain(|i| match *i {
            SelItem::Piece(x) => p.piece(x).is_some(),
            SelItem::Vertex(x) => p.vertex(x).is_some(),
            SelItem::Edge(x) => p.edge(x).is_some(),
            SelItem::Line(x) => p.line(x).is_some(),
            SelItem::Seam(x) => p.seam(x).is_some(),
        });
        self.items.len() != before
    }
}
