//! Pattern entity types. See `docs/PATTERN_SYSTEM.md` §2.
//!
//! Geometry is stored in **piece-local** coordinates (metres, `f64`); a
//! piece's [`Transform2`] places it on the 2D canvas.

use oxy_math::{Curve2, DVec2, Transform2};
use serde::{Deserialize, Serialize};

use crate::arena::define_id;

define_id!(
    /// A pattern piece.
    PieceId
);
define_id!(
    /// A point on a piece outline.
    VertexId
);
define_id!(
    /// A curve between two outline vertices.
    EdgeId
);
define_id!(
    /// A line drawn inside a piece (fold line, guide, style line).
    LineId
);
define_id!(
    /// A seam connecting edge ranges.
    SeamId
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VertexKind {
    /// Tangents on either side may differ (a sharp corner).
    #[default]
    Corner,
    /// Tangents should stay continuous when editing.
    Smooth,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vertex {
    pub piece: PieceId,
    /// Piece-local position, metres.
    pub pos: DVec2,
    pub kind: VertexKind,
}

/// Shape of an edge between its two end vertices. Control points are
/// piece-local.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum EdgeShape {
    #[default]
    Line,
    Quad {
        c: DVec2,
    },
    Cubic {
        c1: DVec2,
        c2: DVec2,
    },
}

/// A mark on an edge at normalised arc length `u ∈ [0, 1]` from vertex `a`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notch {
    pub u: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Edge {
    pub piece: PieceId,
    pub a: VertexId,
    pub b: VertexId,
    pub shape: EdgeShape,
    /// Seam allowance width in metres; `None` uses no allowance.
    pub seam_allowance: Option<f64>,
    pub notches: Vec<Notch>,
}

/// One edge of a piece outline, with the direction it is traversed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutlineEdge {
    pub edge: EdgeId,
    /// `true` when the outline walks the edge from `b` to `a`.
    pub reversed: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceFlags {
    pub hidden: bool,
    pub frozen: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Piece {
    pub name: String,
    /// Closed loop, counter-clockwise in piece-local space.
    pub outline: Vec<OutlineEdge>,
    pub transform: Transform2,
    /// Warp direction, radians, in piece-local space (0 = +Y).
    pub grain_angle: f64,
    /// Target simulation mesh edge length, metres.
    pub particle_distance: f64,
    /// Collision layer (0 = innermost).
    pub layer: u8,
    pub flags: PieceFlags,
}

/// Default particle distance: 20 mm.
pub const DEFAULT_PARTICLE_DISTANCE: f64 = 0.02;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    /// A fold (rest angle set by a later simulation phase).
    Fold,
    /// Drawing guide only; not simulated.
    #[default]
    Guide,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InternalLine {
    pub piece: PieceId,
    /// Piece-local curve.
    pub curve: Curve2,
    pub kind: LineKind,
}

/// A sub-range of an edge, as normalised arc length from vertex `a`.
/// `u0 > u1` walks the edge backwards.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeamSegment {
    pub edge: EdgeId,
    pub u0: f64,
    pub u1: f64,
}

impl SeamSegment {
    pub fn whole(edge: EdgeId) -> Self {
        Self {
            edge,
            u0: 0.0,
            u1: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Seam {
    /// One side: segments in sewing order (N of them).
    pub side_a: Vec<SeamSegment>,
    /// Other side: segments in sewing order (M of them).
    pub side_b: Vec<SeamSegment>,
    /// Sew `side_b` in the opposite direction.
    pub reversed: bool,
}
