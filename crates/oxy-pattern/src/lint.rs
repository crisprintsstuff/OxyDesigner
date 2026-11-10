//! Continuous pattern checks (`docs/PATTERN_SYSTEM.md` §10).

use oxy_math::polygon;

use crate::Pattern;
use crate::model::*;

/// A problem found by [`lint`].
#[derive(Clone, Debug, PartialEq)]
pub enum Issue {
    /// Consecutive outline edges do not share a vertex.
    OutlineNotClosed(PieceId),
    SelfIntersecting(PieceId),
    ZeroLengthEdge(EdgeId),
    /// The two sides of a seam differ in length by more than the tolerance.
    SeamLengthMismatch {
        seam: SeamId,
        side_a: f64,
        side_b: f64,
    },
    /// An entity refers to something that does not exist.
    DanglingReference(String),
}

/// Seam sides may differ by this much (metres) before a warning.
pub const SEAM_LENGTH_TOLERANCE: f64 = 0.002;

/// Check the whole pattern and return every issue found.
pub fn lint(p: &Pattern) -> Vec<Issue> {
    let mut out = Vec::new();
    for (id, piece) in p.pieces() {
        let n = piece.outline.len();
        let ends: Vec<Option<(VertexId, VertexId)>> = piece
            .outline
            .iter()
            .map(|o| {
                p.edge(o.edge)
                    .map(|e| if o.reversed { (e.b, e.a) } else { (e.a, e.b) })
            })
            .collect();
        if ends.iter().any(Option::is_none) {
            out.push(Issue::DanglingReference(format!("{id} outline")));
            continue;
        }
        let ends: Vec<_> = ends.into_iter().flatten().collect();
        if n < 3 || (0..n).any(|i| ends[i].1 != ends[(i + 1) % n].0) {
            out.push(Issue::OutlineNotClosed(id));
            continue;
        }
        if polygon::polygon_self_intersects(&p.outline_polygon_local(id, 1e-4)) {
            out.push(Issue::SelfIntersecting(id));
        }
    }
    for (id, _) in p.edges() {
        match p.edge_length(id) {
            None => out.push(Issue::DanglingReference(format!("{id} vertices"))),
            Some(l) if l < 1e-6 => out.push(Issue::ZeroLengthEdge(id)),
            Some(_) => {}
        }
    }
    for (id, s) in p.seams() {
        if s.side_a
            .iter()
            .chain(&s.side_b)
            .any(|g| p.edge(g.edge).is_none())
        {
            out.push(Issue::DanglingReference(format!("{id} edge")));
            continue;
        }
        let (a, b) = (p.seam_side_length(&s.side_a), p.seam_side_length(&s.side_b));
        if (a - b).abs() > SEAM_LENGTH_TOLERANCE {
            out.push(Issue::SeamLengthMismatch {
                seam: id,
                side_a: a,
                side_b: b,
            });
        }
    }
    out
}
