//! Editing operations on a [`Recorder`]. Each one keeps the pattern
//! consistent (outlines closed, seams and notches remapped) so that callers
//! only deal with intent.

use std::collections::{BTreeMap, BTreeSet};

use oxy_math::{Curve2, DVec2, Transform2, polygon};

use crate::Recorder;
use crate::model::*;

/// Errors from editing operations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum EditError {
    #[error("a piece needs at least 3 outline points, got {0}")]
    TooFewPoints(usize),
    #[error("the outline intersects itself")]
    SelfIntersecting,
    #[error("the outline has no area")]
    ZeroArea,
    #[error("{0} not found")]
    NotFound(String),
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
}

fn missing(what: impl std::fmt::Display) -> EditError {
    EditError::NotFound(what.to_string())
}

/// Ratio for approximating a quarter ellipse with one cubic.
const KAPPA: f64 = 0.552_284_749_830_793_6;

fn new_piece(name: &str, transform: Transform2) -> Piece {
    Piece {
        name: name.to_owned(),
        outline: Vec::new(),
        transform,
        grain_angle: 0.0,
        particle_distance: DEFAULT_PARTICLE_DISTANCE,
        layer: 0,
        flags: PieceFlags::default(),
        arrangement: Arrangement::default(),
        fabric: String::new(),
        linked: None,
    }
}

/// Create a piece from a closed polygon in piece-local coordinates (metres).
/// Clockwise input is reversed so outlines are always counter-clockwise.
pub fn create_polygon_piece(
    rec: &mut Recorder<'_>,
    name: &str,
    points: &[DVec2],
    transform: Transform2,
) -> Result<PieceId, EditError> {
    let shapes = vec![EdgeShape::Line; points.len()];
    create_piece(rec, name, points, &shapes, transform)
}

/// Create a piece from corner points and the shape of the edge leaving each
/// point (`shapes[i]` runs from `points[i]` to `points[i + 1]`, wrapping).
pub fn create_piece(
    rec: &mut Recorder<'_>,
    name: &str,
    points: &[DVec2],
    shapes: &[EdgeShape],
    transform: Transform2,
) -> Result<PieceId, EditError> {
    let n = points.len();
    if n < 3 {
        return Err(EditError::TooFewPoints(n));
    }
    if shapes.len() != n {
        return Err(EditError::InvalidParameter(format!(
            "{} edge shapes for {n} points",
            shapes.len()
        )));
    }
    // Validate on the flattened outline so curved edges count.
    let mut curves: Vec<Curve2> = (0..n)
        .map(|i| curve_for(points[i], shapes[i], points[(i + 1) % n]))
        .collect();
    let mut flat: Vec<DVec2> = curves
        .iter()
        .flat_map(|c| {
            let f = c.flatten(1e-4);
            f[..f.len() - 1].to_vec()
        })
        .collect();
    if polygon::polygon_self_intersects(&flat) {
        return Err(EditError::SelfIntersecting);
    }
    let area = polygon::signed_area(&flat);
    if area.abs() < 1e-12 {
        return Err(EditError::ZeroArea);
    }
    if area < 0.0 {
        curves = curves.iter().rev().map(Curve2::reversed).collect();
        flat.reverse();
    }

    let piece = rec.insert_piece(new_piece(name, transform));
    let verts: Vec<VertexId> = curves
        .iter()
        .map(|c| {
            rec.insert_vertex(Vertex {
                piece,
                pos: c.start(),
                kind: VertexKind::Corner,
            })
        })
        .collect();
    let mut outline = Vec::with_capacity(n);
    for (i, c) in curves.iter().enumerate() {
        let edge = rec.insert_edge(Edge {
            piece,
            a: verts[i],
            b: verts[(i + 1) % n],
            shape: shape_of(c),
            seam_allowance: None,
            notches: Vec::new(),
        });
        outline.push(OutlineEdge {
            edge,
            reversed: false,
        });
    }
    rec.piece_mut(piece).expect("just inserted").outline = outline;
    Ok(piece)
}

/// Axis-aligned rectangle with its lower-left corner at the piece origin.
pub fn create_rectangle(
    rec: &mut Recorder<'_>,
    name: &str,
    size: DVec2,
    transform: Transform2,
) -> Result<PieceId, EditError> {
    let (w, h) = (size.x, size.y);
    create_polygon_piece(
        rec,
        name,
        &[
            DVec2::ZERO,
            DVec2::new(w, 0.0),
            DVec2::new(w, h),
            DVec2::new(0.0, h),
        ],
        transform,
    )
}

/// Ellipse centred on the piece origin, built from four cubic edges.
pub fn create_ellipse(
    rec: &mut Recorder<'_>,
    name: &str,
    radii: DVec2,
    transform: Transform2,
) -> Result<PieceId, EditError> {
    let (rx, ry) = (radii.x, radii.y);
    let pts = [
        DVec2::new(rx, 0.0),
        DVec2::new(0.0, ry),
        DVec2::new(-rx, 0.0),
        DVec2::new(0.0, -ry),
    ];
    let shapes: Vec<EdgeShape> = (0..4)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % 4]);
            // Tangent at a quarter-ellipse end is along the other axis.
            let ta = DVec2::new(-a.y / ry * rx, a.x / rx * ry);
            let tb = DVec2::new(-b.y / ry * rx, b.x / rx * ry);
            EdgeShape::Cubic {
                c1: a + ta * KAPPA,
                c2: b - tb * KAPPA,
            }
        })
        .collect();
    let piece = create_piece(rec, name, &pts, &shapes, transform)?;
    for v in rec.pattern().piece_vertices(piece) {
        if let Some(vx) = rec.vertex_mut(v) {
            vx.kind = VertexKind::Smooth;
        }
    }
    Ok(piece)
}

/// Delete a piece with its vertices, edges and internal lines. Seams that
/// reference its edges are deleted too. A linked mirror stays, unlinked.
pub fn delete_piece(rec: &mut Recorder<'_>, piece: PieceId) -> Result<(), EditError> {
    let twin = rec.piece(piece).ok_or_else(|| missing(piece))?.linked;
    if let Some(twin) = twin.and_then(|t| rec.piece_mut(t)) {
        twin.linked = None;
    }
    let edges: BTreeSet<EdgeId> = rec.pattern().piece_edges(piece).into_iter().collect();
    let seams: Vec<SeamId> = rec
        .pattern()
        .seams()
        .filter(|(_, s)| {
            s.side_a
                .iter()
                .chain(&s.side_b)
                .any(|seg| edges.contains(&seg.edge))
        })
        .map(|(id, _)| id)
        .collect();
    for s in seams {
        rec.remove_seam(s);
    }
    let lines: Vec<LineId> = rec
        .pattern()
        .lines()
        .filter(|(_, l)| l.piece == piece)
        .map(|(id, _)| id)
        .collect();
    for l in lines {
        rec.remove_line(l);
    }
    for v in rec.pattern().piece_vertices(piece) {
        rec.remove_vertex(v);
    }
    for e in edges {
        rec.remove_edge(e);
    }
    rec.scene_mut().pins.retain(|p| p.piece != piece);
    rec.remove_piece(piece);
    Ok(())
}

pub fn rename_piece(rec: &mut Recorder<'_>, piece: PieceId, name: &str) -> Result<(), EditError> {
    rec.piece_mut(piece).ok_or_else(|| missing(piece))?.name = name.to_owned();
    Ok(())
}

pub fn set_piece_transform(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    transform: Transform2,
) -> Result<(), EditError> {
    rec.piece_mut(piece)
        .ok_or_else(|| missing(piece))?
        .transform = transform;
    Ok(())
}

/// Move pieces on the canvas by `delta` metres.
pub fn translate_pieces(
    rec: &mut Recorder<'_>,
    pieces: &[PieceId],
    delta: DVec2,
) -> Result<(), EditError> {
    for &p in pieces {
        rec.piece_mut(p)
            .ok_or_else(|| missing(p))?
            .transform
            .translation += delta;
    }
    Ok(())
}

// Carry boundary pins by edge identity and normalised arc length. Interior
// pins stay in the panel's rest frame. Allow for curved boundary chords.
fn boundary_pins(pattern: &crate::Pattern, edges: &[EdgeId]) -> Vec<(usize, EdgeId, f64)> {
    pattern
        .scene()
        .pins
        .iter()
        .enumerate()
        .filter_map(|(i, pin)| {
            edges
                .iter()
                .filter_map(|&edge| {
                    if pattern.edge(edge)?.piece != pin.piece {
                        return None;
                    }
                    let curve = pattern.edge_curve(edge)?;
                    let (t, d) = curve.nearest(pin.local);
                    let len = curve.length();
                    if d > 0.00051 || len <= 1e-9 {
                        return None;
                    }
                    Some((edge, curve.length_to(t) / len, d))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(e, u, _)| (i, e, u))
        })
        .collect()
}

fn follow_edges(rec: &mut Recorder<'_>, pins: Vec<(usize, EdgeId, f64)>) {
    for (i, edge, u) in pins {
        if let Some(q) = rec.pattern().point_on_edge(edge, u) {
            rec.scene_mut().pins[i].local = q;
        }
    }
}

/// Move outline vertices by a canvas-space `delta`. Curve control points
/// next to a moved vertex move with it, so curves keep their shape locally.
pub fn move_vertices(
    rec: &mut Recorder<'_>,
    vertices: &[VertexId],
    delta: DVec2,
) -> Result<(), EditError> {
    let mut moved: BTreeMap<PieceId, BTreeSet<VertexId>> = BTreeMap::new();
    for &v in vertices {
        let piece = rec.vertex(v).ok_or_else(|| missing(v))?.piece;
        moved.entry(piece).or_default().insert(v);
    }
    for (piece, vertices) in moved {
        let d = local_delta(rec, piece, delta)?;
        move_vertices_local(rec, piece, &vertices, d);
    }
    Ok(())
}

/// A canvas-space offset in a piece's own frame.
pub(crate) fn local_delta(
    rec: &Recorder<'_>,
    piece: PieceId,
    delta: DVec2,
) -> Result<DVec2, EditError> {
    let t = rec.piece(piece).ok_or_else(|| missing(piece))?.transform;
    Ok(t.inverse().apply_vector(delta))
}

/// Move vertices of one piece by a piece-local offset.
pub(crate) fn move_vertices_local(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    moved: &BTreeSet<VertexId>,
    d: DVec2,
) {
    let edges: Vec<(EdgeId, bool, bool)> = rec
        .pattern()
        .piece_edges(piece)
        .into_iter()
        .filter_map(|id| {
            let e = rec.edge(id)?;
            let (ma, mb) = (moved.contains(&e.a), moved.contains(&e.b));
            (ma || mb).then_some((id, ma, mb))
        })
        .collect();
    let ids: Vec<EdgeId> = edges.iter().map(|e| e.0).collect();
    let pins = boundary_pins(rec.pattern(), &ids);
    for &v in moved {
        if let Some(vx) = rec.vertex_mut(v) {
            vx.pos += d;
        }
    }
    for (e, ma, mb) in edges {
        match &mut rec.edge_mut(e).expect("outline edge exists").shape {
            EdgeShape::Line => {}
            EdgeShape::Quad { c } => *c += d * (f64::from(u8::from(ma) + u8::from(mb)) * 0.5),
            EdgeShape::Cubic { c1, c2 } => {
                if ma {
                    *c1 += d;
                }
                if mb {
                    *c2 += d;
                }
            }
        }
    }
    follow_edges(rec, pins);
}

/// Replace an edge's shape (e.g. turn a line into a curve or move handles).
pub fn set_edge_shape(
    rec: &mut Recorder<'_>,
    edge: EdgeId,
    shape: EdgeShape,
) -> Result<(), EditError> {
    let pins = boundary_pins(rec.pattern(), &[edge]);
    rec.edge_mut(edge).ok_or_else(|| missing(edge))?.shape = shape;
    follow_edges(rec, pins);
    Ok(())
}

/// Insert a vertex on an edge at normalised arc length `u` (0 < u < 1).
/// The curve keeps its exact shape; seams and notches on the edge are
/// remapped onto the two halves. Returns the new vertex.
pub fn split_edge(rec: &mut Recorder<'_>, edge: EdgeId, u: f64) -> Result<VertexId, EditError> {
    const EPS: f64 = 1e-6;
    if !(EPS..=1.0 - EPS).contains(&u) {
        return Err(EditError::InvalidParameter(format!(
            "split position {u} must be inside (0, 1)"
        )));
    }
    let curve = rec
        .pattern()
        .edge_curve(edge)
        .ok_or_else(|| missing(edge))?;
    let old = rec.edge(edge).expect("curve exists").clone();
    let t = curve.t_at_length(u * curve.length());
    let (left, right) = curve.split(t);

    let v = rec.insert_vertex(Vertex {
        piece: old.piece,
        pos: left.end(),
        kind: if old.shape == EdgeShape::Line {
            VertexKind::Corner
        } else {
            VertexKind::Smooth
        },
    });
    let (left_notches, right_notches): (Vec<Notch>, Vec<Notch>) =
        old.notches.iter().partition(|n| n.u <= u);
    let new_edge = rec.insert_edge(Edge {
        piece: old.piece,
        a: v,
        b: old.b,
        shape: shape_of(&right),
        seam_allowance: old.seam_allowance,
        notches: right_notches
            .iter()
            .map(|n| Notch {
                u: (n.u - u) / (1.0 - u),
            })
            .collect(),
    });
    {
        let e = rec.edge_mut(edge).expect("exists");
        e.b = v;
        e.shape = shape_of(&left);
        e.notches = left_notches.iter().map(|n| Notch { u: n.u / u }).collect();
    }

    // Outline: the new edge follows the old one in walking direction.
    let piece = rec.piece_mut(old.piece).ok_or_else(|| missing(old.piece))?;
    if let Some(i) = piece.outline.iter().position(|o| o.edge == edge) {
        let reversed = piece.outline[i].reversed;
        let at = if reversed { i } else { i + 1 };
        piece.outline.insert(
            at,
            OutlineEdge {
                edge: new_edge,
                reversed,
            },
        );
    }

    // Seams: split any segment on this edge at u.
    let seams: Vec<SeamId> = rec
        .pattern()
        .seams()
        .filter(|(_, s)| s.side_a.iter().chain(&s.side_b).any(|g| g.edge == edge))
        .map(|(id, _)| id)
        .collect();
    for s in seams {
        let seam = rec.seam_mut(s).expect("exists");
        for side in [&mut seam.side_a, &mut seam.side_b] {
            *side = side
                .iter()
                .flat_map(|g| remap_segment(*g, edge, new_edge, u))
                .collect();
        }
    }
    Ok(v)
}

/// Split a seam segment on `edge` at `u` into its parts on `edge` (now
/// `[0, u]`) and `new_edge` (now `[u, 1]`), preserving direction.
fn remap_segment(g: SeamSegment, edge: EdgeId, new_edge: EdgeId, u: f64) -> Vec<SeamSegment> {
    if g.edge != edge {
        return vec![g];
    }
    let (lo, hi) = (g.u0.min(g.u1), g.u0.max(g.u1));
    let mut parts = Vec::new();
    if lo < u {
        parts.push(SeamSegment {
            edge,
            u0: lo / u,
            u1: hi.min(u) / u,
        });
    }
    if hi > u {
        parts.push(SeamSegment {
            edge: new_edge,
            u0: (lo.max(u) - u) / (1.0 - u),
            u1: (hi - u) / (1.0 - u),
        });
    }
    if g.u0 > g.u1 {
        parts.reverse();
        for p in &mut parts {
            std::mem::swap(&mut p.u0, &mut p.u1);
        }
    }
    parts.retain(|p| (p.u1 - p.u0).abs() > 1e-12);
    parts
}

pub fn set_grain_angle(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    angle: f64,
) -> Result<(), EditError> {
    rec.piece_mut(piece)
        .ok_or_else(|| missing(piece))?
        .grain_angle = angle;
    Ok(())
}

pub fn set_arrangement(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    arrangement: Arrangement,
) -> Result<(), EditError> {
    if rec
        .piece(piece)
        .is_some_and(|p| p.arrangement != arrangement)
    {
        rec.scene_mut().pins.retain(|p| p.piece != piece);
    }
    let a = arrangement;
    let finite = [
        a.angle, a.height, a.radius, a.offset, a.axis.x, a.axis.y, a.tilt,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !finite || a.radius < 0.0 || !a.orientation.is_normalized() {
        return Err(EditError::InvalidParameter(format!(
            "arrangement {a:?} needs finite values, a radius ≥ 0 and a unit orientation"
        )));
    }
    rec.piece_mut(piece)
        .ok_or_else(|| missing(piece))?
        .arrangement = arrangement;
    Ok(())
}

pub fn set_fabric(rec: &mut Recorder<'_>, piece: PieceId, fabric: &str) -> Result<(), EditError> {
    rec.piece_mut(piece).ok_or_else(|| missing(piece))?.fabric = fabric.to_owned();
    Ok(())
}

pub fn set_layer(rec: &mut Recorder<'_>, piece: PieceId, layer: u8) -> Result<(), EditError> {
    rec.piece_mut(piece).ok_or_else(|| missing(piece))?.layer = layer;
    Ok(())
}

pub fn set_piece_flags(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    flags: PieceFlags,
) -> Result<(), EditError> {
    rec.piece_mut(piece).ok_or_else(|| missing(piece))?.flags = flags;
    Ok(())
}

pub fn set_particle_distance(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    metres: f64,
) -> Result<(), EditError> {
    if !(metres > 0.0 && metres.is_finite()) {
        return Err(EditError::InvalidParameter(format!(
            "particle distance {metres} must be positive"
        )));
    }
    rec.piece_mut(piece)
        .ok_or_else(|| missing(piece))?
        .particle_distance = metres;
    Ok(())
}

pub fn set_seam_allowance(
    rec: &mut Recorder<'_>,
    edges: &[EdgeId],
    width: Option<f64>,
) -> Result<(), EditError> {
    if width.is_some_and(|w| !(w >= 0.0 && w.is_finite())) {
        return Err(EditError::InvalidParameter(
            "seam allowance must be ≥ 0".into(),
        ));
    }
    for &e in edges {
        rec.edge_mut(e).ok_or_else(|| missing(e))?.seam_allowance = width;
    }
    Ok(())
}

/// Notches are at least this far apart (metres). Closer to a corner than
/// this they move onto it.
pub const NOTCH_GAP: f64 = 0.001;

/// `u` moved onto an end of the edge if it is closer than [`NOTCH_GAP`],
/// with the edge's length.
fn notch_place(rec: &Recorder<'_>, edge: EdgeId, u: f64) -> Result<(f64, f64), EditError> {
    if !(0.0..=1.0).contains(&u) {
        return Err(EditError::InvalidParameter(format!(
            "notch position {u} outside [0, 1]"
        )));
    }
    let len = rec
        .pattern()
        .edge_length(edge)
        .ok_or_else(|| missing(edge))?;
    let u = if u * len < NOTCH_GAP {
        0.0
    } else if (1.0 - u) * len < NOTCH_GAP {
        1.0
    } else {
        u
    };
    Ok((u, len))
}

pub fn add_notch(rec: &mut Recorder<'_>, edge: EdgeId, u: f64) -> Result<(), EditError> {
    let (u, len) = notch_place(rec, edge, u)?;
    let e = rec.edge_mut(edge).ok_or_else(|| missing(edge))?;
    if e.notches.iter().any(|n| (n.u - u).abs() * len < NOTCH_GAP) {
        return Err(EditError::InvalidParameter(
            "there is already a notch there".into(),
        ));
    }
    e.notches.push(Notch { u });
    e.notches.sort_by(|a, b| a.u.total_cmp(&b.u));
    Ok(())
}

fn no_notch(edge: EdgeId, index: usize) -> EditError {
    EditError::NotFound(format!("notch {index} on {edge}"))
}

/// Slide a notch along its edge. It stops short of its neighbours, so the
/// order of the notches never changes.
pub fn move_notch(
    rec: &mut Recorder<'_>,
    edge: EdgeId,
    index: usize,
    u: f64,
) -> Result<(), EditError> {
    let (mut u, len) = notch_place(rec, edge, u)?;
    let e = rec.edge_mut(edge).ok_or_else(|| missing(edge))?;
    let gap = NOTCH_GAP / len.max(1e-9);
    if index >= e.notches.len() {
        return Err(no_notch(edge, index));
    }
    if let Some(next) = e.notches.get(index + 1) {
        u = u.min(next.u - gap);
    }
    if index > 0 {
        u = u.max(e.notches[index - 1].u + gap);
    }
    // No room: stay between the neighbours.
    if !(0.0..=1.0).contains(&u) || e.notches.get(index + 1).is_some_and(|n| u >= n.u) {
        return Ok(());
    }
    e.notches[index].u = u;
    Ok(())
}

pub fn delete_notch(rec: &mut Recorder<'_>, edge: EdgeId, index: usize) -> Result<(), EditError> {
    let e = rec.edge_mut(edge).ok_or_else(|| missing(edge))?;
    if index >= e.notches.len() {
        return Err(no_notch(edge, index));
    }
    e.notches.remove(index);
    Ok(())
}

pub fn add_internal_line(
    rec: &mut Recorder<'_>,
    piece: PieceId,
    curve: Curve2,
    kind: LineKind,
) -> Result<LineId, EditError> {
    if rec.piece(piece).is_none() {
        return Err(missing(piece));
    }
    validate_line(&curve)?;
    Ok(rec.insert_line(InternalLine {
        piece,
        curve,
        kind,
        fold_angle: 0.0,
    }))
}

fn validate_line(curve: &Curve2) -> Result<(), EditError> {
    if !curve.control_points().iter().all(|p| p.is_finite()) || curve.length() < 1e-3 {
        return Err(EditError::InvalidParameter(
            "an internal line must be at least 1 mm long".into(),
        ));
    }
    Ok(())
}

/// Reshape an internal line (piece-local).
pub fn set_line_curve(
    rec: &mut Recorder<'_>,
    line: LineId,
    curve: Curve2,
) -> Result<(), EditError> {
    validate_line(&curve)?;
    rec.line_mut(line).ok_or_else(|| missing(line))?.curve = curve;
    Ok(())
}

/// Turn a line into a crease of `angle` radians, or a drawing guide.
pub fn set_line_fold(
    rec: &mut Recorder<'_>,
    line: LineId,
    kind: LineKind,
    angle: f64,
) -> Result<(), EditError> {
    let limit = MAX_FOLD_ANGLE + 1e-9;
    if !(-limit..=limit).contains(&angle) {
        return Err(EditError::InvalidParameter(
            "fold angles must be within ±170°".into(),
        ));
    }
    let l = rec.line_mut(line).ok_or_else(|| missing(line))?;
    l.kind = kind;
    l.fold_angle = angle;
    Ok(())
}

/// A wedge to cut from an outline edge and sew shut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dart {
    pub edge: EdgeId,
    /// Middle of the opening, normalised arc length from vertex `a`.
    pub u: f64,
    /// Opening along the edge, metres.
    pub width: f64,
    /// Tip inside the piece, piece-local.
    pub apex: DVec2,
}

impl Dart {
    /// The two ends of the opening as normalised arc length, if it fits on
    /// the edge with at least 1 mm to spare at both corners.
    pub fn opening(&self, pattern: &crate::Pattern) -> Result<(f64, f64), EditError> {
        let len = pattern
            .edge_length(self.edge)
            .ok_or_else(|| missing(self.edge))?;
        let bad = |m: &str| Err(EditError::InvalidParameter(m.into()));
        if !(self.width >= 1e-3 && self.width.is_finite() && self.apex.is_finite()) {
            return bad("a dart must be at least 1 mm wide");
        }
        let half = 0.5 * self.width / len;
        let (u0, u1) = (self.u - half, self.u + half);
        let margin = 1e-3 / len;
        if !(u0 >= margin && u1 <= 1.0 - margin) {
            return bad("the dart opening does not fit on that edge");
        }
        Ok((u0, u1))
    }
}

/// Cut a dart: the opening on the edge is replaced by two legs meeting at
/// the tip, and the legs are sewn together. Seams on the edge keep their
/// remaining parts, so a side seam stays sewn on both sides of the dart; a
/// seam left without any part is removed. Returns the seam closing the dart.
pub fn create_dart(rec: &mut Recorder<'_>, dart: Dart) -> Result<SeamId, EditError> {
    let (u0, u1) = dart.opening(rec.pattern())?;
    let edge = rec.edge(dart.edge).ok_or_else(|| missing(dart.edge))?;
    let (piece, allowance) = (edge.piece, edge.seam_allowance);
    if !polygon::point_in_polygon(dart.apex, &rec.pattern().outline_polygon_local(piece, 1e-4)) {
        return Err(EditError::InvalidParameter(
            "the dart tip must be inside the piece".into(),
        ));
    }

    // `edge` keeps [0, u0]; `mid` is the opening; a third edge keeps [u1, 1].
    let start = split_edge(rec, dart.edge, u0)?;
    let mid = rec
        .pattern()
        .piece_edges(piece)
        .into_iter()
        .find(|&e| rec.edge(e).is_some_and(|e| e.a == start))
        .expect("the split created an edge starting at the new vertex");
    let end = split_edge(rec, mid, (u1 - u0) / (1.0 - u0))?;
    for v in [start, end] {
        rec.vertex_mut(v).expect("just created").kind = VertexKind::Corner;
    }
    let apex = rec.insert_vertex(Vertex {
        piece,
        pos: dart.apex,
        kind: VertexKind::Corner,
    });
    let mut leg = |a, b| {
        rec.insert_edge(Edge {
            piece,
            a,
            b,
            shape: EdgeShape::Line,
            seam_allowance: allowance,
            notches: Vec::new(),
        })
    };
    let (first, second) = (leg(start, apex), leg(apex, end));

    let outline = &mut rec.piece_mut(piece).expect("edge owner exists").outline;
    let at = outline
        .iter()
        .position(|o| o.edge == mid)
        .expect("the opening is on the outline");
    let reversed = outline[at].reversed;
    let mut legs = [first, second].map(|edge| OutlineEdge { edge, reversed });
    if reversed {
        legs.reverse();
    }
    outline.splice(at..=at, legs);

    // The opening is cut away: take it out of any seam that used it.
    let touched: Vec<SeamId> = rec
        .pattern()
        .seams()
        .filter(|(_, s)| s.side_a.iter().chain(&s.side_b).any(|g| g.edge == mid))
        .map(|(id, _)| id)
        .collect();
    for id in touched {
        let seam = rec.seam_mut(id).expect("exists");
        seam.side_a.retain(|g| g.edge != mid);
        seam.side_b.retain(|g| g.edge != mid);
        if seam.side_a.is_empty() || seam.side_b.is_empty() {
            rec.remove_seam(id);
        }
    }
    rec.remove_edge(mid);

    if polygon::polygon_self_intersects(&rec.pattern().outline_polygon_local(piece, 1e-4)) {
        return Err(EditError::SelfIntersecting);
    }
    // Both legs run from the opening to the tip.
    add_seam(
        rec,
        vec![SeamSegment::whole(first)],
        vec![SeamSegment {
            edge: second,
            u0: 1.0,
            u1: 0.0,
        }],
        false,
    )
}

pub fn delete_internal_line(rec: &mut Recorder<'_>, line: LineId) -> Result<(), EditError> {
    rec.remove_line(line)
        .map(|_| ())
        .ok_or_else(|| missing(line))
}

/// Sew two sides together. Each side is one or more edge ranges.
pub fn add_seam(
    rec: &mut Recorder<'_>,
    side_a: Vec<SeamSegment>,
    side_b: Vec<SeamSegment>,
    reversed: bool,
) -> Result<SeamId, EditError> {
    if side_a.is_empty() || side_b.is_empty() {
        return Err(EditError::InvalidParameter(
            "both seam sides need at least one segment".into(),
        ));
    }
    for g in side_a.iter().chain(&side_b) {
        validate_range(rec, *g)?;
    }
    Ok(rec.insert_seam(Seam {
        side_a,
        side_b,
        reversed,
        ease: 0.0,
    }))
}

/// Set how much longer the second side is meant to be, in metres.
pub fn set_seam_ease(rec: &mut Recorder<'_>, seam: SeamId, ease: f64) -> Result<(), EditError> {
    if !ease.is_finite() {
        return Err(EditError::InvalidParameter("ease must be a length".into()));
    }
    rec.seam_mut(seam).ok_or_else(|| missing(seam))?.ease = ease;
    Ok(())
}

fn validate_range(rec: &Recorder<'_>, g: SeamSegment) -> Result<(), EditError> {
    if rec.edge(g.edge).is_none() {
        return Err(missing(g.edge));
    }
    let ok = |x: f64| (0.0..=1.0).contains(&x);
    if !(ok(g.u0) && ok(g.u1)) || g.u0 == g.u1 {
        return Err(EditError::InvalidParameter(format!(
            "seam range {}..{} on {}",
            g.u0, g.u1, g.edge
        )));
    }
    Ok(())
}

/// Replace one interval in stored side order. Both ends are fractions of
/// edge arc length from vertex A, independent of the seam's reversal.
pub fn set_seam_range(
    rec: &mut Recorder<'_>,
    id: SeamId,
    side_b: bool,
    index: usize,
    range: SeamSegment,
) -> Result<(), EditError> {
    validate_range(rec, range)?;
    let seam = rec.seam_mut(id).ok_or_else(|| missing(id))?;
    let side = if side_b {
        &mut seam.side_b
    } else {
        &mut seam.side_a
    };
    let segment = side
        .get_mut(index)
        .filter(|s| s.edge == range.edge)
        .ok_or_else(|| EditError::InvalidParameter("seam segment changed".into()))?;
    *segment = range;
    Ok(())
}

pub fn delete_seam(rec: &mut Recorder<'_>, seam: SeamId) -> Result<(), EditError> {
    rec.remove_seam(seam)
        .map(|_| ())
        .ok_or_else(|| missing(seam))
}

pub fn reverse_seam(rec: &mut Recorder<'_>, seam: SeamId) -> Result<(), EditError> {
    let s = rec.seam_mut(seam).ok_or_else(|| missing(seam))?;
    s.reversed = !s.reversed;
    Ok(())
}

/// Quadratic edge shape from `a` to `b` whose curve passes through
/// `through` at its middle (`t = 0.5`). Used by the bend tool.
pub fn quad_through(a: DVec2, b: DVec2, through: DVec2) -> EdgeShape {
    // B(0.5) = (a + 2c + b) / 4  =>  c = 2·through − (a + b) / 2
    EdgeShape::Quad {
        c: through * 2.0 - (a + b) * 0.5,
    }
}

fn curve_for(a: DVec2, shape: EdgeShape, b: DVec2) -> Curve2 {
    match shape {
        EdgeShape::Line => Curve2::line(a, b),
        EdgeShape::Quad { c } => Curve2::quad(a, c, b),
        EdgeShape::Cubic { c1, c2 } => Curve2::cubic(a, c1, c2, b),
    }
}

fn shape_of(c: &Curve2) -> EdgeShape {
    match *c {
        Curve2::Line { .. } => EdgeShape::Line,
        Curve2::Quad { c, .. } => EdgeShape::Quad { c },
        Curve2::Cubic { c1, c2, .. } => EdgeShape::Cubic { c1, c2 },
    }
}
