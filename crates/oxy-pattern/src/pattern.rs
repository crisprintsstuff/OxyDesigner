//! The [`Pattern`] container and read-only queries.

use oxy_math::{Aabb2, Curve2, DVec2, polygon};
use serde::{Deserialize, Serialize};

use crate::arena::Arena;
use crate::model::*;

/// All pieces, outline geometry, internal lines and seams of a garment.
///
/// Read through the query methods. Mutate only through
/// [`Recorder`](crate::Recorder), which records every change so it can be
/// undone exactly.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pattern {
    #[serde(default, skip_serializing_if = "crate::Scene::is_default")]
    pub(crate) scene: crate::Scene,
    pub(crate) pieces: Arena<PieceId, Piece>,
    pub(crate) vertices: Arena<VertexId, Vertex>,
    pub(crate) edges: Arena<EdgeId, Edge>,
    pub(crate) lines: Arena<LineId, InternalLine>,
    pub(crate) seams: Arena<SeamId, Seam>,
}

/// What [`Pattern::hit_test`] found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Vertex(VertexId),
    /// Edge plus the normalised arc length of the nearest point.
    Edge(EdgeId, f64),
    Line(LineId),
    Piece(PieceId),
}

impl Pattern {
    /// Authored avatar, simulation parameters and pins.
    pub fn scene(&self) -> &crate::Scene {
        &self.scene
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn piece(&self, id: PieceId) -> Option<&Piece> {
        self.pieces.get(id)
    }
    pub fn vertex(&self, id: VertexId) -> Option<&Vertex> {
        self.vertices.get(id)
    }
    pub fn edge(&self, id: EdgeId) -> Option<&Edge> {
        self.edges.get(id)
    }
    pub fn line(&self, id: LineId) -> Option<&InternalLine> {
        self.lines.get(id)
    }
    pub fn seam(&self, id: SeamId) -> Option<&Seam> {
        self.seams.get(id)
    }

    pub fn pieces(&self) -> impl Iterator<Item = (PieceId, &Piece)> + '_ {
        self.pieces.iter()
    }
    pub fn vertices(&self) -> impl Iterator<Item = (VertexId, &Vertex)> + '_ {
        self.vertices.iter()
    }
    pub fn edges(&self) -> impl Iterator<Item = (EdgeId, &Edge)> + '_ {
        self.edges.iter()
    }
    pub fn lines(&self) -> impl Iterator<Item = (LineId, &InternalLine)> + '_ {
        self.lines.iter()
    }
    pub fn seams(&self) -> impl Iterator<Item = (SeamId, &Seam)> + '_ {
        self.seams.iter()
    }

    pub fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    /// The piece-local curve of an edge, from `a` to `b`.
    pub fn edge_curve(&self, id: EdgeId) -> Option<Curve2> {
        let e = self.edges.get(id)?;
        let a = self.vertices.get(e.a)?.pos;
        let b = self.vertices.get(e.b)?.pos;
        Some(match e.shape {
            EdgeShape::Line => Curve2::line(a, b),
            EdgeShape::Quad { c } => Curve2::quad(a, c, b),
            EdgeShape::Cubic { c1, c2 } => Curve2::cubic(a, c1, c2, b),
        })
    }

    /// Arc length of an edge in metres.
    pub fn edge_length(&self, id: EdgeId) -> Option<f64> {
        self.edge_curve(id).map(|c| c.length())
    }

    /// Piece-local point at normalised arc length `u` along an edge.
    pub fn point_on_edge(&self, id: EdgeId, u: f64) -> Option<DVec2> {
        self.edge_curve(id).map(|c| c.eval_normalized_length(u))
    }

    /// Outline curves in walking order (reversed edges already flipped),
    /// piece-local.
    pub fn outline_curves(&self, piece: PieceId) -> Vec<Curve2> {
        let Some(p) = self.pieces.get(piece) else {
            return Vec::new();
        };
        p.outline
            .iter()
            .filter_map(|oe| {
                let c = self.edge_curve(oe.edge)?;
                Some(if oe.reversed { c.reversed() } else { c })
            })
            .collect()
    }

    /// Outline flattened to a closed polygon (no repeated end point),
    /// piece-local, with maximum deviation `tolerance` metres.
    pub fn outline_polygon_local(&self, piece: PieceId, tolerance: f64) -> Vec<DVec2> {
        let mut pts = Vec::new();
        for c in self.outline_curves(piece) {
            let flat = c.flatten(tolerance);
            pts.extend_from_slice(&flat[..flat.len() - 1]);
        }
        pts
    }

    /// Outline polygon in canvas (world) coordinates.
    pub fn outline_polygon(&self, piece: PieceId, tolerance: f64) -> Vec<DVec2> {
        let Some(p) = self.pieces.get(piece) else {
            return Vec::new();
        };
        self.outline_polygon_local(piece, tolerance)
            .into_iter()
            .map(|q| p.transform.apply_point(q))
            .collect()
    }

    /// Area in m² (positive for a counter-clockwise outline).
    pub fn piece_area(&self, piece: PieceId) -> f64 {
        polygon::signed_area(&self.outline_polygon_local(piece, 1e-4))
    }

    /// Canvas-space bounds of a piece.
    pub fn piece_bounds(&self, piece: PieceId) -> Aabb2 {
        Aabb2::from_points(self.outline_polygon(piece, 1e-3))
    }

    /// Canvas-space bounds of all pieces.
    pub fn bounds(&self) -> Aabb2 {
        self.pieces
            .keys()
            .map(|p| self.piece_bounds(p))
            .fold(Aabb2::EMPTY, Aabb2::union)
    }

    /// Canvas position of a vertex.
    pub fn vertex_world(&self, id: VertexId) -> Option<DVec2> {
        let v = self.vertices.get(id)?;
        Some(self.pieces.get(v.piece)?.transform.apply_point(v.pos))
    }

    /// Find what is under a canvas point. Vertices win over edges, edges over
    /// internal lines, and those over piece interiors; among pieces the last (top-most) wins. `tolerance`
    /// is in metres (convert from screen pixels at the current zoom).
    pub fn hit_test(&self, world: DVec2, tolerance: f64) -> Option<Hit> {
        let mut best_vertex: Option<(f64, VertexId)> = None;
        for (id, _) in self.vertices.iter() {
            if let Some(p) = self.vertex_world(id) {
                let d = p.distance(world);
                if d <= tolerance && best_vertex.is_none_or(|(bd, _)| d < bd) {
                    best_vertex = Some((d, id));
                }
            }
        }
        if let Some((_, v)) = best_vertex {
            return Some(Hit::Vertex(v));
        }

        let mut best_edge: Option<(f64, EdgeId, f64)> = None;
        for (id, e) in self.edges.iter() {
            let (Some(piece), Some(curve)) = (self.pieces.get(e.piece), self.edge_curve(id)) else {
                continue;
            };
            let local = piece.transform.inverse().apply_point(world);
            let (t, d) = curve.nearest(local);
            if d <= tolerance && best_edge.is_none_or(|(bd, ..)| d < bd) {
                let len = curve.length();
                let u = if len > 0.0 {
                    curve.length_to(t) / len
                } else {
                    0.0
                };
                best_edge = Some((d, id, u));
            }
        }
        if let Some((_, e, u)) = best_edge {
            return Some(Hit::Edge(e, u));
        }

        let nearest_line = self
            .lines
            .iter()
            .filter_map(|(id, l)| {
                let t = self.pieces.get(l.piece)?.transform;
                Some((l.curve.nearest(t.inverse().apply_point(world)).1, id))
            })
            .filter(|(d, _)| *d <= tolerance)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id)) = nearest_line {
            return Some(Hit::Line(id));
        }

        self.pieces
            .keys()
            .filter(|&p| polygon::point_in_polygon(world, &self.outline_polygon(p, 1e-3)))
            .last()
            .map(Hit::Piece)
    }

    /// Edges of a piece, in outline order.
    pub fn piece_edges(&self, piece: PieceId) -> Vec<EdgeId> {
        self.pieces
            .get(piece)
            .map(|p| p.outline.iter().map(|o| o.edge).collect())
            .unwrap_or_default()
    }

    /// Vertices of a piece, in outline order (start vertex of each outline edge).
    pub fn piece_vertices(&self, piece: PieceId) -> Vec<VertexId> {
        let Some(p) = self.pieces.get(piece) else {
            return Vec::new();
        };
        p.outline
            .iter()
            .filter_map(|oe| {
                let e = self.edges.get(oe.edge)?;
                Some(if oe.reversed { e.b } else { e.a })
            })
            .collect()
    }

    /// Total arc length of one side of a seam, in metres.
    pub fn seam_side_length(&self, side: &[SeamSegment]) -> f64 {
        side.iter()
            .filter_map(|s| Some(self.edge_length(s.edge)? * (s.u1 - s.u0).abs()))
            .sum()
    }
}
