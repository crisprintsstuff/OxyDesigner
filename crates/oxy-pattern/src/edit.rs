//! Recorded editing: every change to a [`Pattern`] goes through a
//! [`Recorder`], which produces a [`Patch`] that can be reverted and
//! re-applied exactly. This is the basis of undo/redo (ADR-0005).

use std::collections::BTreeMap;

use crate::arena::{Arena, Key};
use crate::model::*;
use crate::pattern::Pattern;

/// Before/after values of every entity a change touched.
/// `None` means "did not exist".
#[derive(Clone, Debug)]
struct Changes<K: Ord, V> {
    map: BTreeMap<K, (Option<V>, Option<V>)>,
}

impl<K: Ord, V> Default for Changes<K, V> {
    fn default() -> Self {
        Self {
            map: BTreeMap::new(),
        }
    }
}

impl<K: Key, V: Clone + PartialEq> Changes<K, V> {
    fn touch(&mut self, arena: &Arena<K, V>, key: K) {
        self.map
            .entry(key)
            .or_insert_with(|| (arena.get(key).cloned(), None));
    }

    fn finish(&mut self, arena: &Arena<K, V>) {
        for (k, (_, after)) in &mut self.map {
            *after = arena.get(*k).cloned();
        }
        self.map.retain(|_, (before, after)| before != after);
    }

    fn apply(&self, arena: &mut Arena<K, V>, forward: bool) {
        for (k, (before, after)) in &self.map {
            match if forward { after } else { before } {
                Some(v) => arena.restore(*k, v.clone()),
                None => {
                    arena.remove(*k);
                }
            }
        }
    }

    /// Merge a later change into this one: keep our befores, take its afters.
    fn absorb(&mut self, later: Changes<K, V>) {
        for (k, (before, after)) in later.map {
            self.map
                .entry(k)
                .and_modify(|e| e.1 = after.clone())
                .or_insert((before, after));
        }
        self.map.retain(|_, (before, after)| before != after);
    }
}

/// A reversible set of changes to a [`Pattern`].
#[derive(Clone, Debug, Default)]
pub struct Patch {
    scene: Option<Box<(crate::Scene, crate::Scene)>>,
    pieces: Changes<PieceId, Piece>,
    vertices: Changes<VertexId, Vertex>,
    edges: Changes<EdgeId, Edge>,
    lines: Changes<LineId, InternalLine>,
    seams: Changes<SeamId, Seam>,
}

impl Patch {
    /// Whether the command changed authored fitting data.
    pub fn touches_scene(&self) -> bool {
        self.scene.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.scene.is_none()
            && self.pieces.map.is_empty()
            && self.vertices.map.is_empty()
            && self.edges.map.is_empty()
            && self.lines.map.is_empty()
            && self.seams.map.is_empty()
    }

    /// Re-apply the change (redo).
    pub fn apply(&self, p: &mut Pattern) {
        self.apply_dir(p, true);
    }

    /// Undo the change.
    pub fn revert(&self, p: &mut Pattern) {
        self.apply_dir(p, false);
    }

    fn apply_dir(&self, p: &mut Pattern, forward: bool) {
        if let Some(pair) = &self.scene {
            p.scene = if forward {
                pair.1.clone()
            } else {
                pair.0.clone()
            };
        }
        self.pieces.apply(&mut p.pieces, forward);
        self.vertices.apply(&mut p.vertices, forward);
        self.edges.apply(&mut p.edges, forward);
        self.lines.apply(&mut p.lines, forward);
        self.seams.apply(&mut p.seams, forward);
    }

    /// Combine with a patch recorded right after this one (e.g. successive
    /// drag steps) so that one undo reverts both.
    pub fn absorb(&mut self, later: Patch) {
        if let Some(next) = later.scene {
            if let Some(current) = &mut self.scene {
                current.1 = next.1;
            } else {
                self.scene = Some(next);
            }
        }
        self.pieces.absorb(later.pieces);
        self.vertices.absorb(later.vertices);
        self.edges.absorb(later.edges);
        self.lines.absorb(later.lines);
        self.seams.absorb(later.seams);
    }

    /// Pieces whose geometry or properties changed (including created and
    /// deleted ones). Used to decide what to re-mesh and redraw.
    pub fn affected_pieces(&self) -> std::collections::BTreeSet<PieceId> {
        fn owners<K: Ord, V>(c: &Changes<K, V>, piece: fn(&V) -> PieceId) -> Vec<PieceId> {
            c.map
                .values()
                .filter_map(|(b, a)| b.as_ref().or(a.as_ref()).map(piece))
                .collect()
        }
        let mut out: std::collections::BTreeSet<PieceId> =
            self.pieces.map.keys().copied().collect();
        out.extend(owners(&self.vertices, |v| v.piece));
        out.extend(owners(&self.edges, |e| e.piece));
        out.extend(owners(&self.lines, |l| l.piece));
        out
    }

    /// Whether any seam was created, changed or removed.
    pub fn touches_seams(&self) -> bool {
        !self.seams.map.is_empty()
    }
}

/// Mutable access to a [`Pattern`] that records a [`Patch`].
///
/// Obtain one with [`Recorder::new`], make changes with the methods here or
/// the higher-level operations in [`ops`](crate::ops), then call
/// [`Recorder::finish`].
#[derive(Debug)]
pub struct Recorder<'a> {
    pattern: &'a mut Pattern,
    patch: Patch,
}

macro_rules! entity_access {
    ($field:ident, $K:ty, $V:ty, $get:ident, $get_mut:ident, $insert:ident, $remove:ident) => {
        pub fn $get(&self, id: $K) -> Option<&$V> {
            self.pattern.$field.get(id)
        }

        pub fn $get_mut(&mut self, id: $K) -> Option<&mut $V> {
            self.patch.$field.touch(&self.pattern.$field, id);
            self.pattern.$field.get_mut(id)
        }

        pub fn $insert(&mut self, value: $V) -> $K {
            let id = self.pattern.$field.insert(value);
            self.patch.$field.map.entry(id).or_insert((None, None));
            id
        }

        pub fn $remove(&mut self, id: $K) -> Option<$V> {
            self.patch.$field.touch(&self.pattern.$field, id);
            self.pattern.$field.remove(id)
        }
    };
}

impl<'a> Recorder<'a> {
    pub fn new(pattern: &'a mut Pattern) -> Self {
        Self {
            pattern,
            patch: Patch::default(),
        }
    }

    /// Record the original scene once for exact rollback and undo.
    pub fn scene_mut(&mut self) -> &mut crate::Scene {
        self.patch
            .scene
            .get_or_insert_with(|| Box::new((self.pattern.scene.clone(), Default::default())));
        &mut self.pattern.scene
    }

    /// Read access to the pattern as currently edited.
    pub fn pattern(&self) -> &Pattern {
        self.pattern
    }

    entity_access!(
        pieces,
        PieceId,
        Piece,
        piece,
        piece_mut,
        insert_piece,
        remove_piece
    );
    entity_access!(
        vertices,
        VertexId,
        Vertex,
        vertex,
        vertex_mut,
        insert_vertex,
        remove_vertex
    );
    entity_access!(
        edges,
        EdgeId,
        Edge,
        edge,
        edge_mut,
        insert_edge,
        remove_edge
    );
    entity_access!(
        lines,
        LineId,
        InternalLine,
        line,
        line_mut,
        insert_line,
        remove_line
    );
    entity_access!(
        seams,
        SeamId,
        Seam,
        seam,
        seam_mut,
        insert_seam,
        remove_seam
    );

    /// Finish recording and return the patch. Entities that ended up
    /// unchanged are dropped from it.
    pub fn finish(mut self) -> Patch {
        self.finalize();
        self.patch
    }

    /// Discard all changes made so far, restoring the pattern.
    pub fn abort(mut self) {
        self.finalize();
        self.patch.revert(self.pattern);
    }

    fn finalize(&mut self) {
        let p = &*self.pattern;
        if let Some(pair) = &mut self.patch.scene {
            if pair.0 == p.scene {
                self.patch.scene = None;
            } else {
                pair.1 = p.scene.clone();
            }
        }
        self.patch.pieces.finish(&p.pieces);
        self.patch.vertices.finish(&p.vertices);
        self.patch.edges.finish(&p.edges);
        self.patch.lines.finish(&p.lines);
        self.patch.seams.finish(&p.seams);
    }
}
