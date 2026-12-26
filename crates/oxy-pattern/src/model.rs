//! Pattern entity types. See `docs/PATTERN_SYSTEM.md` §2.
//!
//! Geometry is stored in **piece-local** coordinates (metres, `f64`); a
//! piece's [`Transform2`] places it on the 2D canvas.

use oxy_math::glam::{DQuat, DVec3};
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
    /// Where the piece starts in 3D before simulation.
    #[serde(default)]
    pub arrangement: Arrangement,
    /// Fabric preset id (see `oxy_material::presets`). Empty uses the default fabric.
    #[serde(default)]
    pub fabric: String,
    /// The piece that mirrors this one; each names the other. Both hold the
    /// same piece-local shape, and edits made through [`crate::linked`] change
    /// both. Format 1.7; written only when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked: Option<PieceId>,
}

/// Initial 3D placement of a piece around the avatar (`docs/SIMULATION.md` §7).
///
/// The avatar stands on y = 0 facing +Z. A piece is centred on an axis
/// through (`axis.x`, `height`, `axis.y`): either wrapped around a cylinder
/// of `radius` (arc length preserved) or laid flat on the plane tangent to
/// it. The axis is vertical, or leans sideways by `tilt` (for limbs held
/// away from the body). The piece's outside faces away from the axis, as seen on
/// the 2D canvas (canvas rotation and mirroring carry over, translation does not).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrangement {
    /// Direction from the axis, radians around +Y: 0 = front (+Z), π/2 = +X side, π = back.
    pub angle: f64,
    /// Height of the piece centre above the floor, metres.
    pub height: f64,
    /// Distance from the axis, metres.
    pub radius: f64,
    /// Sideways shift of the piece centre along the surface, metres.
    pub offset: f64,
    /// Ground-plane position (x, z) of the vertical axis, metres.
    pub axis: DVec2,
    /// Wrap around the cylinder (`true`) or lie flat (`false`).
    pub wrap: bool,
    /// Lean of the axis, radians about +Z (front to back): positive tips the
    /// axis's lower end towards +X, as the avatar's left arm in an A-pose.
    /// Format 1.2; written only when non-zero.
    #[serde(skip_serializing_if = "is_zero")]
    pub tilt: f64,
    /// World orientation applied after wrapping and tilt, about the axis centre.
    /// Format 1.3. Older projects use the identity quaternion.
    #[serde(skip_serializing_if = "identity")]
    pub orientation: DQuat,
}

fn identity(q: &DQuat) -> bool {
    *q == DQuat::IDENTITY
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Default for Arrangement {
    fn default() -> Self {
        Self {
            angle: 0.0,
            height: 1.1,
            radius: 0.25,
            offset: 0.0,
            axis: DVec2::ZERO,
            wrap: true,
            tilt: 0.0,
            orientation: DQuat::IDENTITY,
        }
    }
}

impl Arrangement {
    fn origin(self) -> DVec3 {
        DVec3::new(self.axis.x, self.height, self.axis.y)
    }

    /// Rotate about a shared world pivot, then translate (both in metres).
    /// A rigid transform preserves the underlying flat or wrapped shape.
    pub fn transformed(self, pivot: DVec3, rotation: DQuat, translation: DVec3) -> Self {
        let origin = pivot + rotation * (self.origin() - pivot) + translation;
        Self {
            axis: DVec2::new(origin.x, origin.z),
            height: origin.y,
            orientation: (rotation * self.orientation).normalize(),
            ..self
        }
    }

    /// The placement mirrored across the body's centre plane (x = 0), for a
    /// piece that is also mirrored on the canvas.
    #[must_use]
    pub fn mirrored(self) -> Self {
        let q = self.orientation;
        Self {
            angle: -self.angle,
            offset: -self.offset,
            axis: DVec2::new(-self.axis.x, self.axis.y),
            tilt: -self.tilt,
            orientation: DQuat::from_xyzw(q.x, -q.y, -q.z, q.w),
            ..self
        }
    }

    /// Map a centred piece point (x right, y up, metres) to 3D `[x, y, z]`.
    pub fn place(&self, q: DVec2) -> [f64; 3] {
        let along = q.x + self.offset;
        let (x, z) = if self.wrap && self.radius > 1e-6 {
            let phi = self.angle + along / self.radius;
            (self.radius * phi.sin(), self.radius * phi.cos())
        } else {
            let (s, c) = self.angle.sin_cos();
            (self.radius * s + along * c, self.radius * c - along * s)
        };
        // Relative to the axis centre, then leaned about +Z.
        let (dx, dy) = self.lean(x, q.y);
        (self.origin() + self.orientation * DVec3::new(dx, dy, z)).to_array()
    }

    /// Rotate `(x, y)` by `tilt` about +Z. The axis's downward direction
    /// (0, −1) becomes (sin tilt, −cos tilt).
    fn lean(&self, x: f64, y: f64) -> (f64, f64) {
        let (s, c) = self.tilt.sin_cos();
        (x * c - y * s, x * s + y * c)
    }

    /// Outward direction at the piece centre, `[x, y, z]`.
    pub fn normal(&self) -> [f64; 3] {
        let phi = if self.wrap && self.radius > 1e-6 {
            self.angle + self.offset / self.radius
        } else {
            self.angle
        };
        let (nx, ny) = self.lean(phi.sin(), 0.0);
        (self.orientation * DVec3::new(nx, ny, phi.cos())).to_array()
    }
}

/// Default particle distance: 20 mm.
pub const DEFAULT_PARTICLE_DISTANCE: f64 = 0.02;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineKind {
    /// A crease: the cloth bends to [`InternalLine::fold_angle`] along it.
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
    /// Crease angle in radians, within ±[`MAX_FOLD_ANGLE`]: 0 lies flat,
    /// positive folds towards the outside of the garment. Ignored for guides.
    /// Format 1.6; written only when non-zero.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fold_angle: f64,
}

/// Largest crease angle (170°). A full 180° fold has no preferred side, so
/// the solver could flip it.
pub const MAX_FOLD_ANGLE: f64 = 170.0 * std::f64::consts::PI / 180.0;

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
    /// Metres by which `side_b` is meant to be longer than `side_a`
    /// (negative: shorter). It does not change how the seam is sewn, only
    /// which difference in length is a mistake.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ease: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9)
    }

    #[test]
    fn rigid_placement_preserves_tilt_and_surface() {
        let pivot = DVec3::new(0.4, 0.9, -0.3);
        let delta = DVec3::new(-0.1, 0.2, 0.3);
        let rotation = DQuat::from_axis_angle(DVec3::ONE.normalize(), 0.7);
        for wrap in [true, false] {
            let a = Arrangement {
                wrap,
                tilt: 0.3,
                offset: 0.1,
                orientation: DQuat::from_rotation_x(0.4),
                ..Arrangement::default()
            };
            let b = a.transformed(pivot, rotation, delta);
            for point in [DVec2::ZERO, DVec2::new(0.1, -0.05)] {
                let expected = pivot + rotation * (DVec3::from(a.place(point)) - pivot) + delta;
                assert!(close(b.place(point), expected.to_array()));
            }
            assert!(close(
                b.normal(),
                (rotation * DVec3::from(a.normal())).to_array()
            ));
        }
    }

    #[test]
    fn mirrored_placement_reflects_every_point_across_the_body() {
        for wrap in [true, false] {
            let a = Arrangement {
                angle: 0.8,
                height: 1.2,
                radius: 0.1,
                offset: 0.07,
                axis: DVec2::new(0.3, -0.05),
                wrap,
                tilt: 0.6,
                orientation: DQuat::from_axis_angle(DVec3::new(0.6, 0.8, 0.0), 0.7),
            };
            for q in [DVec2::ZERO, DVec2::new(0.04, 0.1), DVec2::new(-0.2, -0.03)] {
                let [x, y, z] = a.place(q);
                let twin = a.mirrored().place(DVec2::new(-q.x, q.y));
                assert!(close(twin, [-x, y, z]), "{twin:?}");
            }
            assert!(close(
                a.mirrored().normal(),
                [-a.normal()[0], a.normal()[1], a.normal()[2]]
            ));
        }
    }

    #[test]
    fn wrap_preserves_arc_length_and_faces_outwards() {
        let a = Arrangement {
            radius: 0.2,
            ..Arrangement::default()
        };
        // Centre of the piece sits in front of the axis at the given height.
        assert!(close(a.place(DVec2::ZERO), [0.0, a.height, 0.2]));
        // Moving 0.1 m along the piece walks 0.1 m of arc towards +X.
        let p = a.place(DVec2::new(0.1, 0.05));
        let phi: f64 = 0.1 / 0.2;
        assert!(close(
            p,
            [0.2 * phi.sin(), a.height + 0.05, 0.2 * phi.cos()]
        ));
        assert!(close(a.normal(), [0.0, 0.0, 1.0]));
    }

    #[test]
    fn tilt_leans_the_axis_like_an_a_pose_arm() {
        let arm = Arrangement {
            tilt: 40f64.to_radians(),
            radius: 0.07,
            height: 1.2,
            axis: DVec2::new(0.4, 0.0),
            angle: std::f64::consts::FRAC_PI_2,
            ..Arrangement::default()
        };
        // Down the piece = down the arm: towards +X and down.
        let top = arm.place(DVec2::new(0.0, 0.1));
        let bottom = arm.place(DVec2::new(0.0, -0.1));
        let d = [bottom[0] - top[0], bottom[1] - top[1]];
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        assert!((d[0] / len - 40f64.to_radians().sin()).abs() < 1e-9);
        assert!((d[1] / len + 40f64.to_radians().cos()).abs() < 1e-9);
        // Every point stays at the radius from the leaned axis.
        let p = arm.place(DVec2::new(0.05, 0.03));
        let rel = [p[0] - 0.4, p[1] - 1.2, p[2]];
        let (s, c) = 40f64.to_radians().sin_cos();
        // Component along the axis's upward unit direction (−sin, cos, 0).
        let along = rel[0] * -s + rel[1] * c;
        let r2 = rel.iter().map(|v| v * v).sum::<f64>() - along * along;
        assert!((r2.sqrt() - 0.07).abs() < 1e-9, "{}", r2.sqrt());
        // Zero tilt is exactly the vertical placement.
        let upright = Arrangement { tilt: 0.0, ..arm };
        let phi = upright.angle + 0.05 / 0.07;
        assert!(close(
            upright.place(DVec2::new(0.05, 0.2)),
            [0.4 + 0.07 * phi.sin(), 1.4, 0.07 * phi.cos()]
        ));
    }

    #[test]
    fn back_placement_mirrors_x_and_flat_is_a_plane() {
        let back = Arrangement {
            angle: std::f64::consts::PI,
            wrap: false,
            radius: 0.3,
            axis: DVec2::new(0.5, 0.0),
            ..Arrangement::default()
        };
        let p = back.place(DVec2::new(0.1, 0.0));
        // Seen from behind, the piece's +x runs towards world −x.
        assert!(close(p, [0.5 - 0.1, back.height, -0.3]));
        assert!(back.normal()[2] < -0.999);
    }
}
