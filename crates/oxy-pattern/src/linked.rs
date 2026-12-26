//! Linked mirrors (`docs/adr/0011-linked-mirrors.md`).
//!
//! A linked pair shares one piece-local shape: the mirror is only in the
//! canvas transform. Vertices, edges and lines therefore match by position in
//! the outline (or line order), and an edit is mirrored by running the same
//! [`ops`] operation on the twin with the same local values.
//!
//! The functions here take the names of the operations they wrap. Commands
//! call these; `ops` itself never follows links.

use std::collections::{BTreeMap, BTreeSet};

use oxy_math::{Curve2, DVec2, Transform2};

use crate::ops::{self, Dart, EditError};
use crate::{Pattern, Recorder, model::*};

/// Canvas and 3D gap between a piece and its new mirror, metres.
const GAP: f64 = 0.02;

/// What corresponds to what on the other side.
impl Pattern {
    pub fn twin_piece(&self, id: PieceId) -> Option<PieceId> {
        self.piece(id)?.linked
    }

    pub fn twin_edge(&self, id: EdgeId) -> Option<EdgeId> {
        let piece = self.edge(id)?.piece;
        let twin = self.piece(self.twin_piece(piece)?)?;
        let at = self.piece(piece)?.outline.iter().position(|o| o.edge == id);
        Some(twin.outline.get(at?)?.edge)
    }

    pub fn twin_vertex(&self, id: VertexId) -> Option<VertexId> {
        let piece = self.vertex(id)?.piece;
        let twin = self.twin_piece(piece)?;
        let at = self.piece_vertices(piece).iter().position(|&v| v == id)?;
        self.piece_vertices(twin).get(at).copied()
    }

    pub fn twin_line(&self, id: LineId) -> Option<LineId> {
        let piece = self.line(id)?.piece;
        let twin = self.twin_piece(piece)?;
        let at = self.piece_lines(piece).iter().position(|&l| l == id)?;
        self.piece_lines(twin).get(at).copied()
    }

    /// Internal lines of a piece, oldest first.
    pub fn piece_lines(&self, piece: PieceId) -> Vec<LineId> {
        self.lines()
            .filter(|(_, l)| l.piece == piece)
            .map(|(id, _)| id)
            .collect()
    }

    /// The seam on the other side, `None` if any part of it is on an unlinked
    /// piece.
    fn twin_of(&self, seam: &Seam) -> Option<Seam> {
        let side = |side: &[SeamSegment]| -> Option<Vec<SeamSegment>> {
            side.iter()
                .map(|g| {
                    let edge = self.twin_edge(g.edge)?;
                    Some(SeamSegment { edge, ..*g })
                })
                .collect()
        };
        Some(Seam {
            side_a: side(&seam.side_a)?,
            side_b: side(&seam.side_b)?,
            reversed: seam.reversed,
            ease: seam.ease,
        })
    }

    /// The matching seam on the other side. A seam that joins a piece to its
    /// own mirror, such as a centre seam, has none.
    pub fn twin_seam(&self, id: SeamId) -> Option<SeamId> {
        let twin = self.twin_of(self.seam(id)?)?;
        self.seams()
            .find(|&(other, s)| other != id && *s == twin)
            .map(|(other, _)| other)
    }
}

/// Items and their twins, each once, in the given order.
fn both<T: Copy + Ord>(items: &[T], twin: impl Fn(T) -> Option<T>) -> Vec<T> {
    let mut seen = BTreeSet::new();
    items
        .iter()
        .flat_map(|&i| [Some(i), twin(i)])
        .flatten()
        .filter(|&i| seen.insert(i))
        .collect()
}

/// Run `op` on an item and then on its twin, which is looked up first.
fn on_both<T: Copy, R>(
    rec: &mut Recorder<'_>,
    item: T,
    twin: impl Fn(&Pattern, T) -> Option<T>,
    mut op: impl FnMut(&mut Recorder<'_>, T) -> Result<R, EditError>,
) -> Result<R, EditError> {
    let other = twin(rec.pattern(), item);
    let result = op(rec, item)?;
    if let Some(other) = other {
        op(rec, other)?;
    }
    Ok(result)
}

/// Copy pieces as linked mirrors beside the originals. Seams among the
/// copied pieces, or between them and pieces that already have a mirror, are
/// copied as well. Returns the new pieces in the order given.
pub fn mirror_pieces(
    rec: &mut Recorder<'_>,
    pieces: &[PieceId],
) -> Result<Vec<PieceId>, EditError> {
    let pieces = both(pieces, |_| None);
    for &id in &pieces {
        let piece = rec
            .piece(id)
            .ok_or_else(|| EditError::NotFound(id.to_string()))?;
        if piece.linked.is_some() {
            return Err(EditError::InvalidParameter(format!(
                "{} already has a linked mirror",
                piece.name
            )));
        }
    }
    let transforms = beside(rec.pattern(), &pieces);
    let mut created = Vec::new();
    for (&id, transform) in pieces.iter().zip(transforms) {
        created.push(copy_piece(rec, id, transform));
    }

    let new_edges: BTreeSet<EdgeId> = pieces
        .iter()
        .flat_map(|&p| rec.pattern().piece_edges(p))
        .collect();
    let seams: Vec<Seam> = rec
        .pattern()
        .seams()
        .filter(|(_, s)| segments(s).any(|g| new_edges.contains(&g.edge)))
        .map(|(_, s)| s.clone())
        .collect();
    for seam in seams {
        add_twin(rec, &seam)?;
    }
    Ok(created)
}

/// Canvas transforms mirroring `pieces` as a group to the right of
/// themselves, clear of every other piece.
fn beside(pattern: &Pattern, pieces: &[PieceId]) -> Vec<Transform2> {
    use oxy_math::Aabb2;
    let group = pieces
        .iter()
        .map(|&p| pattern.piece_bounds(p))
        .fold(Aabb2::EMPTY, Aabb2::union);
    let mut left = group.max.x + GAP;
    let others: Vec<Aabb2> = pattern
        .pieces()
        .map(|(id, _)| pattern.piece_bounds(id))
        .collect();
    // Each step moves past one piece for good, so this ends.
    while let Some(hit) = others.iter().find(|b| {
        b.max.x + GAP > left + 1e-9
            && b.min.x < left + group.size().x + GAP
            && b.max.y > group.min.y
            && b.min.y < group.max.y
    }) {
        left = hit.max.x + GAP;
    }
    let shift = DVec2::new(left - group.min.x, 0.0);
    pieces
        .iter()
        .filter_map(|&id| {
            let mut t = pattern.piece(id)?.transform.mirrored_about(group.center());
            t.translation += shift;
            Some(t)
        })
        .collect()
}

fn copy_piece(rec: &mut Recorder<'_>, id: PieceId, transform: Transform2) -> PieceId {
    let pattern = rec.pattern();
    let source = pattern.piece(id).expect("checked by the caller").clone();
    let vertices = pattern.piece_vertices(id);
    let lines = pattern.piece_lines(id);
    let width = pattern.piece_bounds(id).size().x;

    let twin = rec.insert_piece(Piece {
        name: other_side_name(&source.name),
        outline: Vec::new(),
        transform,
        arrangement: other_side(source.arrangement, width),
        linked: Some(id),
        ..source.clone()
    });
    let vertices: BTreeMap<VertexId, VertexId> = vertices
        .into_iter()
        .map(|v| {
            let copy = rec.vertex(v).expect("outline vertex exists").clone();
            (
                v,
                rec.insert_vertex(Vertex {
                    piece: twin,
                    ..copy
                }),
            )
        })
        .collect();
    let outline = source
        .outline
        .iter()
        .map(|o| {
            let e = rec.edge(o.edge).expect("outline edge exists").clone();
            let edge = rec.insert_edge(Edge {
                piece: twin,
                a: vertices[&e.a],
                b: vertices[&e.b],
                ..e
            });
            OutlineEdge { edge, ..*o }
        })
        .collect();
    for l in lines {
        let line = rec.line(l).expect("listed above").clone();
        rec.insert_line(InternalLine {
            piece: twin,
            ..line
        });
    }
    rec.piece_mut(twin).expect("just inserted").outline = outline;
    rec.piece_mut(id).expect("checked").linked = Some(twin);
    twin
}

/// Swap left and right in a name, or mark it as mirrored.
fn other_side_name(name: &str) -> String {
    for (from, to) in [
        ("Left", "Right"),
        ("Right", "Left"),
        ("left", "right"),
        ("right", "left"),
    ] {
        let whole = |&(at, _): &(usize, &str)| {
            let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
            !letter(name[..at].chars().next_back())
                && !letter(name[at + from.len()..].chars().next())
        };
        if let Some((at, _)) = name.match_indices(from).find(whole) {
            return format!("{}{to}{}", &name[..at], &name[at + from.len()..]);
        }
    }
    format!("{name} (mirrored)")
}

/// Placement on the other side of the body. A piece placed on the centre
/// line would land on itself, so its mirror goes beside it as on the canvas.
fn other_side(a: Arrangement, width: f64) -> Arrangement {
    let mirrored = a.mirrored();
    let at = |a: Arrangement| oxy_math::DVec3::from_array(a.place(DVec2::ZERO));
    if at(a).distance(at(mirrored)) < 0.5 * width {
        Arrangement {
            offset: a.offset + width + GAP,
            ..a
        }
    } else {
        mirrored
    }
}

/// Make linked pieces independent. Both keep their shape.
pub fn unlink_pieces(rec: &mut Recorder<'_>, pieces: &[PieceId]) -> Result<(), EditError> {
    for id in both(pieces, |p| rec.pattern().twin_piece(p)) {
        rec.piece_mut(id)
            .ok_or_else(|| EditError::NotFound(id.to_string()))?
            .linked = None;
    }
    Ok(())
}

/// Move vertices by a canvas-space `delta`; their twins move the mirrored
/// way. If both twins are listed, the first one leads.
pub fn move_vertices(
    rec: &mut Recorder<'_>,
    vertices: &[VertexId],
    delta: DVec2,
) -> Result<(), EditError> {
    let mut seen = BTreeSet::new();
    let mut led: BTreeMap<PieceId, (BTreeSet<VertexId>, BTreeSet<VertexId>)> = BTreeMap::new();
    for &v in vertices {
        if !seen.insert(v) {
            continue;
        }
        let piece = rec
            .vertex(v)
            .ok_or_else(|| EditError::NotFound(v.to_string()))?
            .piece;
        let (own, twins) = led.entry(piece).or_default();
        own.insert(v);
        if let Some(twin) = rec.pattern().twin_vertex(v)
            && seen.insert(twin)
        {
            twins.insert(twin);
        }
    }
    for (piece, (own, twins)) in led {
        let local = ops::local_delta(rec, piece, delta)?;
        ops::move_vertices_local(rec, piece, &own, local);
        if let Some(twin) = rec.pattern().twin_piece(piece) {
            ops::move_vertices_local(rec, twin, &twins, local);
        }
    }
    Ok(())
}

pub fn set_edge_shape(
    rec: &mut Recorder<'_>,
    edge: EdgeId,
    shape: EdgeShape,
) -> Result<(), EditError> {
    on_both(rec, edge, Pattern::twin_edge, |rec, e| {
        ops::set_edge_shape(rec, e, shape)
    })
}

pub fn split_edge(rec: &mut Recorder<'_>, edge: EdgeId, u: f64) -> Result<VertexId, EditError> {
    on_both(rec, edge, Pattern::twin_edge, |rec, e| {
        ops::split_edge(rec, e, u)
    })
}

pub fn set_grain_angle(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    angle: f64,
) -> Result<(), EditError> {
    on_both(rec, piece, Pattern::twin_piece, |rec, p| {
        ops::set_grain_angle(rec, p, angle)
    })
}

pub fn set_particle_distance(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    metres: f64,
) -> Result<(), EditError> {
    on_both(rec, piece, Pattern::twin_piece, |rec, p| {
        ops::set_particle_distance(rec, p, metres)
    })
}

pub fn set_seam_allowance(
    rec: &mut Recorder<'_>,
    edges: &[EdgeId],
    width: Option<f64>,
) -> Result<(), EditError> {
    let edges = both(edges, |e| rec.pattern().twin_edge(e));
    ops::set_seam_allowance(rec, &edges, width)
}

/// Add notches and their mirror images. A position named twice, such as both
/// halves of a centre seam, gets one notch.
pub fn add_notches(rec: &mut Recorder<'_>, notches: &[(EdgeId, f64)]) -> Result<(), EditError> {
    let mut all: Vec<(EdgeId, f64)> = Vec::new();
    for &(edge, u) in notches {
        let len = rec.pattern().edge_length(edge).unwrap_or(0.0);
        for e in [Some(edge), rec.pattern().twin_edge(edge)]
            .into_iter()
            .flatten()
        {
            let same = |o: &(EdgeId, f64)| o.0 == e && (o.1 - u).abs() * len < ops::NOTCH_GAP;
            if !all.iter().any(same) {
                all.push((e, u));
            }
        }
    }
    all.into_iter()
        .try_for_each(|(e, u)| ops::add_notch(rec, e, u))
}

pub fn move_notch(
    rec: &mut Recorder<'_>,
    edge: EdgeId,
    index: usize,
    u: f64,
) -> Result<(), EditError> {
    on_both(rec, edge, Pattern::twin_edge, |rec, e| {
        ops::move_notch(rec, e, index, u)
    })
}

pub fn delete_notch(rec: &mut Recorder<'_>, edge: EdgeId, index: usize) -> Result<(), EditError> {
    on_both(rec, edge, Pattern::twin_edge, |rec, e| {
        ops::delete_notch(rec, e, index)
    })
}

pub fn add_internal_line(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    curve: Curve2,
    kind: LineKind,
) -> Result<LineId, EditError> {
    on_both(rec, piece, Pattern::twin_piece, |rec, p| {
        ops::add_internal_line(rec, p, curve, kind)
    })
}

pub fn delete_internal_lines(rec: &mut Recorder<'_>, lines: &[LineId]) -> Result<(), EditError> {
    both(lines, |l| rec.pattern().twin_line(l))
        .into_iter()
        .try_for_each(|l| ops::delete_internal_line(rec, l))
}

pub fn set_line_curve(
    rec: &mut Recorder<'_>,
    line: LineId,
    curve: Curve2,
) -> Result<(), EditError> {
    on_both(rec, line, Pattern::twin_line, |rec, l| {
        ops::set_line_curve(rec, l, curve)
    })
}

pub fn set_line_fold(
    rec: &mut Recorder<'_>,
    line: LineId,
    kind: LineKind,
    angle: f64,
) -> Result<(), EditError> {
    on_both(rec, line, Pattern::twin_line, |rec, l| {
        ops::set_line_fold(rec, l, kind, angle)
    })
}

pub fn create_dart(rec: &mut Recorder<'_>, dart: Dart) -> Result<SeamId, EditError> {
    on_both(rec, dart.edge, Pattern::twin_edge, |rec, edge| {
        ops::create_dart(rec, Dart { edge, ..dart })
    })
}

/// Sew two sides, and the matching edges on the other side of the garment if
/// all of them are linked and still free.
pub fn add_seam(
    rec: &mut Recorder<'_>,
    side_a: Vec<SeamSegment>,
    side_b: Vec<SeamSegment>,
    reversed: bool,
) -> Result<SeamId, EditError> {
    let id = ops::add_seam(rec, side_a, side_b, reversed)?;
    let seam = rec.seam(id).expect("just added").clone();
    add_twin(rec, &seam)?;
    Ok(id)
}

fn segments(s: &Seam) -> impl Iterator<Item = &SeamSegment> {
    s.side_a.iter().chain(&s.side_b)
}

/// Add the other side's copy of `seam`, unless one of its edges is unlinked
/// or already sewn there. That covers seams joining a piece to its mirror.
fn add_twin(rec: &mut Recorder<'_>, seam: &Seam) -> Result<(), EditError> {
    let Some(twin) = rec.pattern().twin_of(seam) else {
        return Ok(());
    };
    let range = |g: &SeamSegment| (g.u0.min(g.u1), g.u0.max(g.u1));
    let taken = rec.pattern().seams().any(|(_, s)| {
        segments(s).any(|g| {
            segments(&twin).any(|h| {
                let ((a0, a1), (b0, b1)) = (range(g), range(h));
                g.edge == h.edge && a1.min(b1) - a0.max(b0) > 1e-6
            })
        })
    });
    if !taken {
        let id = ops::add_seam(rec, twin.side_a, twin.side_b, twin.reversed)?;
        ops::set_seam_ease(rec, id, twin.ease)?;
    }
    Ok(())
}

pub fn set_seam_range(
    rec: &mut Recorder<'_>,
    id: SeamId,
    side_b: bool,
    index: usize,
    range: SeamSegment,
) -> Result<(), EditError> {
    let twin = rec
        .pattern()
        .twin_seam(id)
        .zip(rec.pattern().twin_edge(range.edge));
    ops::set_seam_range(rec, id, side_b, index, range)?;
    if let Some((id, edge)) = twin {
        ops::set_seam_range(rec, id, side_b, index, SeamSegment { edge, ..range })?;
    }
    Ok(())
}

pub fn delete_seam(rec: &mut Recorder<'_>, seam: SeamId) -> Result<(), EditError> {
    on_both(rec, seam, Pattern::twin_seam, ops::delete_seam)
}

pub fn reverse_seam(rec: &mut Recorder<'_>, seam: SeamId) -> Result<(), EditError> {
    on_both(rec, seam, Pattern::twin_seam, ops::reverse_seam)
}

pub fn set_seam_ease(rec: &mut Recorder<'_>, seam: SeamId, ease: f64) -> Result<(), EditError> {
    on_both(rec, seam, Pattern::twin_seam, |rec, s| {
        ops::set_seam_ease(rec, s, ease)
    })
}

#[cfg(test)]
mod tests {
    use super::other_side_name;

    #[test]
    fn names_swap_sides_only_on_whole_words() {
        for (name, other) in [
            ("Left sleeve", "Right sleeve"),
            ("Cuff (right)", "Cuff (left)"),
            ("Front", "Front (mirrored)"),
            ("Bright panel", "Bright panel (mirrored)"),
            ("Bright right panel", "Bright left panel"),
        ] {
            assert_eq!(other_side_name(name), other);
        }
    }
}
