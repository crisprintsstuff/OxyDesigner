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
    /// The two sides of a seam do not differ in length by its ease.
    SeamLengthMismatch {
        seam: SeamId,
        side_a: f64,
        side_b: f64,
    },
    /// The sides have different numbers of notches, so none are matched.
    NotchMismatch {
        seam: SeamId,
        side_a: usize,
        side_b: usize,
    },
    /// A crease leaves its piece or runs along its edge, so it cannot fold.
    FoldOutsidePiece(LineId),
    /// An entity refers to something that does not exist.
    DanglingReference(String),
}

/// Seam sides may miss their ease by this much (metres) before a warning.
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
    for (id, l) in p.lines() {
        if l.kind == LineKind::Fold
            && l.fold_angle != 0.0
            && crate::mesh::fold_points(p, id, &p.outline_polygon_local(l.piece, 1e-4)).is_none()
        {
            out.push(Issue::FoldOutsidePiece(id));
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
        if (b - a - s.ease).abs() > SEAM_LENGTH_TOLERANCE {
            out.push(Issue::SeamLengthMismatch {
                seam: id,
                side_a: a,
                side_b: b,
            });
        }
        let [a, b] = p.seam_match(s).notches;
        if a != b {
            out.push(Issue::NotchMismatch {
                seam: id,
                side_a: a,
                side_b: b,
            });
        }
    }
    out
}

/// Strict structural check for data from outside (opened files): every
/// reference resolves, outlines are closed, numbers are finite and in range.
///
/// Unlike [`lint`], which reports design problems a user can fix (seam
/// mismatch, self-intersection), a failure here means the data is corrupt
/// and must not be loaded. Returns the first problem found.
pub fn validate_structure(p: &Pattern) -> Result<(), String> {
    p.scene().validate(p)?;
    let finite = |v: oxy_math::DVec2| v.is_finite();
    for (id, piece) in p.pieces() {
        let t = piece.transform;
        if !(t.rotation.is_finite() && finite(t.translation) && piece.grain_angle.is_finite()) {
            return Err(format!("{id}: non-finite transform or grain"));
        }
        if !piece.arrangement.orientation.is_normalized() {
            return Err(format!("{id}: invalid arrangement orientation"));
        }
        if !(piece.particle_distance > 0.0 && piece.particle_distance.is_finite()) {
            return Err(format!("{id}: particle distance must be positive"));
        }
        let n = piece.outline.len();
        if n < 3 {
            return Err(format!("{id}: outline has {n} edges"));
        }
        let mut ends = Vec::with_capacity(n);
        for o in &piece.outline {
            let e = p
                .edge(o.edge)
                .ok_or_else(|| format!("{id}: missing {}", o.edge))?;
            if e.piece != id {
                return Err(format!("{id}: {} belongs to {}", o.edge, e.piece));
            }
            ends.push(if o.reversed { (e.b, e.a) } else { (e.a, e.b) });
        }
        if (0..n).any(|i| ends[i].1 != ends[(i + 1) % n].0) {
            return Err(format!("{id}: outline is not closed"));
        }
    }
    for (id, piece) in p.pieces() {
        let Some(other) = piece.linked else { continue };
        let shape = |q: &Piece| q.outline.iter().map(|o| o.reversed).collect::<Vec<_>>();
        let matches = other != id
            && p.piece(other)
                .is_some_and(|q| q.linked == Some(id) && shape(q) == shape(piece))
            && p.piece_lines(id).len() == p.piece_lines(other).len();
        if !matches {
            return Err(format!("{id}: does not match its linked mirror {other}"));
        }
    }
    for (id, v) in p.vertices() {
        if p.piece(v.piece).is_none() || !finite(v.pos) {
            return Err(format!("{id}: missing piece or non-finite position"));
        }
    }
    for (id, e) in p.edges() {
        if p.piece(e.piece).is_none() {
            return Err(format!("{id}: missing piece"));
        }
        for v in [e.a, e.b] {
            match p.vertex(v) {
                Some(vx) if vx.piece == e.piece => {}
                _ => return Err(format!("{id}: bad vertex {v}")),
            }
        }
        let controls_ok = match e.shape {
            EdgeShape::Line => true,
            EdgeShape::Quad { c } => finite(c),
            EdgeShape::Cubic { c1, c2 } => finite(c1) && finite(c2),
        };
        if !controls_ok
            || e.notches.iter().any(|n| !(0.0..=1.0).contains(&n.u))
            || e.seam_allowance
                .is_some_and(|w| !(w >= 0.0 && w.is_finite()))
        {
            return Err(format!("{id}: invalid shape, notch or seam allowance"));
        }
    }
    for (id, l) in p.lines() {
        let ok = p.piece(l.piece).is_some()
            && l.curve.control_points().into_iter().all(finite)
            && l.fold_angle.abs() <= MAX_FOLD_ANGLE + 1e-9;
        if !ok {
            return Err(format!("{id}: missing piece, bad curve or fold angle"));
        }
    }
    for (id, s) in p.seams() {
        if s.side_a.is_empty() || s.side_b.is_empty() {
            return Err(format!("{id}: empty side"));
        }
        if !s.ease.is_finite() {
            return Err(format!("{id}: invalid ease"));
        }
        for g in s.side_a.iter().chain(&s.side_b) {
            let in_range = |x: f64| (0.0..=1.0).contains(&x);
            if p.edge(g.edge).is_none() || !in_range(g.u0) || !in_range(g.u1) {
                return Err(format!("{id}: bad segment on {}", g.edge));
            }
        }
    }
    Ok(())
}
