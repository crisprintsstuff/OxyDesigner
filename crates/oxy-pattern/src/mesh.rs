//! Meshing pattern pieces for simulation (`docs/PATTERN_SYSTEM.md` §6).
//!
//! Each piece's outline is sampled at its particle distance, with
//! mandatory samples at corners, notches and seam-range ends, then
//! triangulated by [`oxy_mesh::region`]. Every boundary vertex is mapped
//! back to `(edge, u)` so seams can pair vertices across pieces, and
//! fold lines become mesh edges; drawing guides are left out.

use oxy_math::{Curve2, DVec2, Transform2, Vec2, polygon};
use oxy_mesh::region::{self, OnSegment, RegionInput, RegionOptions};

use crate::{EdgeId, LineId, LineKind, Pattern, PieceId};

/// A mesh vertex on the piece outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundaryVertex {
    pub vertex: u32,
    pub edge: EdgeId,
    /// Normalised arc length along the edge from its vertex `a`.
    pub u: f64,
}

/// A triangulated piece in its flat rest shape.
#[derive(Clone, Debug)]
pub struct PieceMesh {
    pub piece: PieceId,
    /// Piece-local rest positions (metres).
    pub positions: Vec<DVec2>,
    /// Counter-clockwise triangles.
    pub triangles: Vec<[u32; 3]>,
    /// Outline vertices in walking (counter-clockwise) order.
    pub boundary: Vec<BoundaryVertex>,
    /// Mesh vertices along each meshed internal line, start to end.
    pub lines: Vec<(LineId, Vec<u32>)>,
    /// Folds left out because they leave the piece or run along its edge.
    pub skipped_lines: Vec<LineId>,
    /// `false` if refinement stopped at its vertex budget.
    pub refinement_complete: bool,
}

impl PieceMesh {
    /// Texture coordinates: the rest position in metres (real-world scale).
    pub fn uvs(&self) -> Vec<Vec2> {
        self.positions.iter().map(|p| p.as_vec2()).collect()
    }

    /// Positions placed on the canvas with the piece transform.
    pub fn world_positions(&self, t: &Transform2) -> Vec<DVec2> {
        self.positions.iter().map(|p| t.apply_point(*p)).collect()
    }

    pub fn min_angle_deg(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| region::triangle_min_angle(t.map(|i| self.positions[i as usize])))
            .fold(180.0, f64::min)
    }

    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.positions[i as usize]);
                0.5 * (b - a).perp_dot(c - a)
            })
            .sum()
    }
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MeshPieceError {
    #[error("{0} not found")]
    NotFound(PieceId),
    #[error(transparent)]
    Mesh(#[from] region::MeshError),
}

/// Maximum distance between a curved edge and its boundary samples (metres).
const CURVE_TOLERANCE: f64 = 0.0005;

/// Folds this close to the outline, in particle distances, end on it.
const ANCHOR: f64 = 0.25;

/// Where a fold's end meets the outline of `piece`, if it does. Snaps to a
/// corner, notch or seam end closer than the mesh can tell apart.
fn anchor(pattern: &Pattern, piece: PieceId, q: DVec2) -> Option<(EdgeId, f64)> {
    let d = pattern.piece(piece)?.particle_distance;
    let (dist, edge, u, len) = pattern
        .piece_edges(piece)
        .into_iter()
        .filter_map(|e| {
            let c = pattern.edge_curve(e)?;
            let (t, dist) = c.nearest(q);
            let len = c.length();
            (len > 0.0).then(|| (dist, e, c.length_to(t) / len, len))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))?;
    if dist > ANCHOR * d {
        return None;
    }
    let near = |v: &f64| (v - u).abs() * len < 0.15 * d;
    let snapped = authored_params(pattern, edge)
        .into_iter()
        .chain([0.0, 1.0])
        .filter(near)
        .min_by(|a, b| (a - u).abs().total_cmp(&(b - u).abs()));
    Some((edge, snapped.unwrap_or(u.clamp(0.0, 1.0))))
}

/// Mesh samples along a fold, ends moved onto the nearest `outer` sample
/// where they meet the outline. `None` if it leaves the piece or runs along
/// its edge. `outer` is the piece-local outline polygon.
pub(crate) fn fold_points(pattern: &Pattern, id: LineId, outer: &[DVec2]) -> Option<Vec<DVec2>> {
    let line = pattern.line(id)?;
    let d = pattern.piece(line.piece)?.particle_distance;
    let len = line.curve.length();
    if len <= 0.0 || outer.len() < 3 {
        return None;
    }
    let n = ((len / d).ceil() as usize)
        .max(line.curve.flatten(CURVE_TOLERANCE).len() - 1)
        .max(1);
    let mut pts: Vec<DVec2> = (0..=n)
        .map(|k| {
            line.curve
                .eval(line.curve.t_at_length(len * k as f64 / n as f64))
        })
        .collect();
    let anchored = [pts[0], pts[n]].map(|q| {
        let (e, u) = anchor(pattern, line.piece, q)?;
        pattern.point_on_edge(e, u)
    });
    for (k, at) in [(0, anchored[0]), (n, anchored[1])] {
        if let Some(q) = at {
            pts[k] = q;
        }
    }
    let clear = |q: &DVec2| {
        polygon::point_in_polygon(*q, outer)
            && outer
                .iter()
                .zip(outer.iter().cycle().skip(1))
                .all(|(a, b)| oxy_math::curve::point_segment_distance(*q, *a, *b) > ANCHOR * d)
    };
    let first = usize::from(anchored[0].is_some());
    let last = if anchored[1].is_some() { n } else { n + 1 };
    // Too short to have a sample between its two ends: test the middle.
    let middle = (first >= last).then(|| (pts[0] + pts[n]) * 0.5);
    (pts[first.min(last)..last].iter().all(clear) && middle.iter().all(clear)).then_some(pts)
}

/// Positions (normalised arc length) that must be mesh vertices on an edge:
/// notches, the ends of seam ranges and of folds, strictly inside `(0, 1)`.
pub fn mandatory_params(pattern: &Pattern, edge: EdgeId) -> Vec<f64> {
    let mut out = authored_params(pattern, edge);
    let piece = pattern.edge(edge).map(|e| e.piece);
    for (_, l) in pattern
        .lines()
        .filter(|(_, l)| Some(l.piece) == piece && l.kind == LineKind::Fold)
    {
        for q in [l.curve.start(), l.curve.end()] {
            out.extend(
                anchor(pattern, l.piece, q)
                    .filter(|a| a.0 == edge)
                    .map(|a| a.1),
            );
        }
    }
    tidy(out)
}

fn tidy(mut out: Vec<f64>) -> Vec<f64> {
    out.retain(|u| *u > 1e-9 && *u < 1.0 - 1e-9);
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

fn authored_params(pattern: &Pattern, edge: EdgeId) -> Vec<f64> {
    let mut out: Vec<f64> = pattern
        .edge(edge)
        .map(|e| e.notches.iter().map(|n| n.u).collect())
        .unwrap_or_default();
    for (_, s) in pattern.seams() {
        for g in s.side_a.iter().chain(&s.side_b).filter(|g| g.edge == edge) {
            out.extend([g.u0, g.u1]);
        }
    }
    tidy(out)
}

/// Interior sample parameters for an edge: just enough to follow a curve
/// within [`CURVE_TOLERANCE`], plus the mandatory ones. Straight edges get
/// only their mandatory points.
///
/// Boundary spacing at the particle distance comes from refinement, which
/// splits these segments as needed. Pre-splitting straight edges into
/// `d`-long input segments hurts quality: spade leaves a skinny triangle
/// alone when its shortest edge joins two input segments that share an
/// input vertex (its rule for sharp input angles), and it applies that rule
/// even where the "corner" is a straight 180° sample point.
fn edge_params(curve: &Curve2, d: f64, mandatory: &[f64]) -> Vec<f64> {
    let len = curve.length();
    if len <= 0.0 {
        return Vec::new();
    }
    let n = curve
        .flatten(CURVE_TOLERANCE)
        .len()
        .saturating_sub(1)
        .max(1);
    let min_gap = 0.3 * d / len;
    let mut us: Vec<f64> = (1..n)
        .map(|k| k as f64 / n as f64)
        .filter(|u| mandatory.iter().all(|m| (u - m).abs() >= min_gap))
        .collect();
    us.extend_from_slice(mandatory);
    us.sort_by(f64::total_cmp);
    us
}

/// Mesh one piece at its particle distance.
pub fn mesh_piece(pattern: &Pattern, piece: PieceId) -> Result<PieceMesh, MeshPieceError> {
    let p = pattern
        .piece(piece)
        .ok_or(MeshPieceError::NotFound(piece))?;
    let d = p.particle_distance;

    // Boundary samples in walking order, each with its (edge, u, forward).
    let mut samples: Vec<(DVec2, EdgeId, f64, bool)> = Vec::new();
    for oe in &p.outline {
        let Some(curve) = pattern.edge_curve(oe.edge) else {
            continue;
        };
        let len = curve.length();
        let at = |u: f64| curve.eval(curve.t_at_length(u * len));
        let interior = edge_params(&curve, d, &mandatory_params(pattern, oe.edge));
        let forward = !oe.reversed;
        let ordered: Vec<f64> = if forward {
            std::iter::once(0.0).chain(interior).collect()
        } else {
            std::iter::once(1.0)
                .chain(interior.into_iter().rev())
                .collect()
        };
        samples.extend(ordered.into_iter().map(|u| (at(u), oe.edge, u, forward)));
    }
    let outer: Vec<DVec2> = samples.iter().map(|s| s.0).collect();

    // Folds become mesh edges. Ends on the outline reuse its sample exactly.
    let mut lines = Vec::new();
    let mut polylines = Vec::new();
    let mut skipped_lines = Vec::new();
    for (id, _) in pattern
        .lines()
        .filter(|(_, l)| l.piece == piece && l.kind == LineKind::Fold)
    {
        let Some(mut pts) = fold_points(pattern, id, &outer) else {
            skipped_lines.push(id);
            continue;
        };
        let n = pts.len() - 1;
        for k in [0, n] {
            if let Some(q) = outer.iter().find(|q| q.distance(pts[k]) < 1e-6) {
                pts[k] = *q;
            }
        }
        lines.push(id);
        polylines.push(pts);
    }

    let input = RegionInput {
        outer,
        holes: Vec::new(),
        polylines,
    };
    let m = region::triangulate(&input, &RegionOptions::new(d))?;

    // Map boundary vertices back to (edge, u).
    let n = samples.len();
    let boundary = m
        .outer
        .iter()
        .map(|&OnSegment { vertex, segment, t }| {
            let (_, edge, u0, forward) = samples[segment];
            let (_, next_edge, next_u, _) = samples[(segment + 1) % n];
            let u1 = if next_edge == edge {
                next_u
            } else if forward {
                1.0
            } else {
                0.0
            };
            BoundaryVertex {
                vertex,
                edge,
                u: u0 + (u1 - u0) * t,
            }
        })
        .collect();
    let lines = lines
        .into_iter()
        .zip(
            m.polylines
                .iter()
                .map(|pl| pl.iter().map(|o| o.vertex).collect()),
        )
        .collect();

    Ok(PieceMesh {
        piece,
        positions: m.positions,
        triangles: m.triangles,
        boundary,
        lines,
        skipped_lines,
        refinement_complete: m.refinement_complete,
    })
}
