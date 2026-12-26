//! Joint positions, from a skeleton or measured on the mesh.

use oxy_math::Vec3;
use oxy_mesh::TriMesh;
use serde::{Deserialize, Serialize};

use crate::section::{Section, Welded};

/// Joint centres in world metres. Pairs are `[left, right]`; the avatar faces
/// +Z, so its left is +X.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Landmarks {
    /// Centre of the neck where it meets the shoulders.
    pub neck: Vec3,
    pub shoulder: [Vec3; 2],
    pub elbow: [Vec3; 2],
    pub wrist: [Vec3; 2],
    pub hip: [Vec3; 2],
    pub knee: [Vec3; 2],
    pub ankle: [Vec3; 2],
}

// Segment lengths and joint heights as fractions of body height, from Drillis
// and Contini, "Body Segment Parameters" (1966), as tabulated in Winter,
// "Biomechanics and Motor Control of Human Movement".
const UPPER_ARM: f32 = 0.186;
const FOREARM: f32 = 0.146;
const HAND: f32 = 0.108;
const SHOULDER_HEIGHT: f32 = 0.818;
const HALF_SHOULDERS: f32 = 0.129;
const KNEE_HEIGHT: f32 = 0.285;
const ANKLE_HEIGHT: f32 = 0.039;
const HIP_HEIGHT: f32 = 0.530;
// Not in the table: the hip joints lie well inside the outline of the hips.
const HALF_HIPS: f32 = 0.06;
const NECK_HEIGHT: f32 = 0.85;

/// Side of the body as a sign: left is +X.
fn sign(side: usize) -> f32 {
    if side == 0 { 1.0 } else { -1.0 }
}

/// Joint starting each limb segment, by normalised name, best match first.
/// Covers OxyCharacter's rig and common humanoid names.
const JOINTS: [&[&str]; 6] = [
    &["upperarm01", "upperarm", "arm"],
    &["lowerarm01", "lowerarm", "forearm"],
    &["wrist", "hand"],
    &["upperleg01", "upperleg", "thigh", "upleg"],
    &["lowerleg01", "lowerleg", "calf", "shin", "leg"],
    &["foot", "ankle"],
];

/// Split a joint name into its side and a plain lower-case base:
/// `upperarm01.L`, `mixamorig:LeftArm` and `hand_r` give (left, `upperarm01`),
/// (left, `arm`) and (right, `hand`).
fn side_and_base(name: &str) -> Option<(usize, String)> {
    let name = name.rsplit(':').next().unwrap_or(name);
    let lower = name.to_ascii_lowercase();
    let plain = |s: &str| -> String { s.chars().filter(char::is_ascii_alphanumeric).collect() };
    for (side, word, letter) in [(0, "left", 'l'), (1, "right", 'r')] {
        if let Some(rest) = lower.strip_prefix(word).or(lower.strip_suffix(word)) {
            return Some((side, plain(rest)));
        }
        for sep in ['.', '_', '-', ' '] {
            if let Some(rest) = lower
                .strip_suffix(letter)
                .and_then(|r| r.strip_suffix(sep))
                .or_else(|| lower.strip_prefix(letter).and_then(|r| r.strip_prefix(sep)))
            {
                return Some((side, plain(rest)));
            }
        }
    }
    None
}

/// Whether a joint starts the upper arm on `side` (0 left, 1 right).
pub(crate) fn is_shoulder(name: &str, side: usize) -> bool {
    side_and_base(name).is_some_and(|(s, base)| s == side && JOINTS[0].contains(&base.as_str()))
}

impl Landmarks {
    /// Landmarks of [`oxy_mesh::primitives::placeholder_figure`].
    pub fn placeholder() -> Self {
        let pair = |x: f32, y: f32| [1.0, -1.0].map(|s| Vec3::new(s * x, y, 0.0));
        let arm = |d: f32| {
            let (sin, cos) = 40f32.to_radians().sin_cos();
            pair(0.225 + d * sin, 1.41 - d * cos)
        };
        Self {
            neck: Vec3::new(0.0, 1.47, 0.0),
            shoulder: arm(0.0),
            elbow: arm(0.3),
            wrist: arm(0.6),
            hip: pair(0.09, 0.80),
            knee: pair(0.09, 0.42),
            ankle: pair(0.09, 0.05),
        }
    }

    /// Limb joints of a named skeleton, or `None` if any is missing. The neck
    /// is measured on the mesh: rigs place its joint inside the spine.
    pub(crate) fn from_joints(joints: &[(String, Vec3)], mesh: &Welded) -> Option<Self> {
        let named: Vec<(usize, String, Vec3)> = joints
            .iter()
            .filter_map(|(n, p)| side_and_base(n).map(|(s, b)| (s, b, *p)))
            .collect();
        let mut found = [[Vec3::ZERO; 2]; 6];
        for (k, names) in JOINTS.iter().enumerate() {
            for (side, joint) in found[k].iter_mut().enumerate() {
                *joint = names.iter().find_map(|n| {
                    named
                        .iter()
                        .find(|(s, base, _)| *s == side && base == n)
                        .map(|(_, _, p)| *p)
                })?;
            }
        }
        let [shoulder, elbow, wrist, hip, knee, ankle] = found;
        let mut out = Self {
            neck: Vec3::ZERO,
            shoulder,
            elbow,
            wrist,
            hip,
            knee,
            ankle,
        };
        out.neck = neck(mesh, out.shoulder);
        out.is_plausible().then_some(out)
    }

    /// Measure the joints of an upright mesh that faces +Z, for files without
    /// a usable skeleton. The arms must be held away from the body; otherwise
    /// they are assumed to hang straight down. Returns `None` when the mesh is
    /// not shaped like a standing body.
    pub fn measure(mesh: &TriMesh) -> Option<Self> {
        Self::measure_welded(&Welded::new(mesh))
    }

    pub(crate) fn measure_welded(mesh: &Welded) -> Option<Self> {
        let (floor, top) = height_range(mesh)?;
        let h = top - floor;
        let mut out = Self {
            neck: Vec3::ZERO,
            shoulder: [Vec3::ZERO; 2],
            elbow: [Vec3::ZERO; 2],
            wrist: [Vec3::ZERO; 2],
            hip: [Vec3::ZERO; 2],
            knee: [Vec3::ZERO; 2],
            ankle: [Vec3::ZERO; 2],
        };
        let (crotch, axis) = crotch(mesh, floor, h)?;
        for side in 0..2 {
            let s = sign(side);
            let leg = |y: f32| {
                leg_section(mesh, floor + y, axis, s).map(|c| Vec3::new(c.x, floor + y, c.z))
            };
            out.knee[side] = leg(KNEE_HEIGHT * h)?;
            out.ankle[side] = leg(ANKLE_HEIGHT * h * 1.3)?;
            let thigh = leg(crotch - floor - 0.02 * h)?;
            out.hip[side] = Vec3::new(thigh.x, (crotch + 0.045 * h).max(thigh.y), thigh.z);

            let path = trace_arm(mesh, s, axis, h);
            let length: f32 = path.windows(2).map(|w| w[0].distance(w[1])).sum();
            if length > 0.3 * h {
                let whole = UPPER_ARM + FOREARM + HAND;
                out.shoulder[side] = path[0];
                out.elbow[side] = along(&path, length * UPPER_ARM / whole);
                out.wrist[side] = along(&path, length * (UPPER_ARM + FOREARM) / whole);
            } else {
                let x = axis.x + s * HALF_SHOULDERS * h;
                let at = |y: f32| Vec3::new(x, floor + y * h, axis.z);
                out.shoulder[side] = at(SHOULDER_HEIGHT);
                out.elbow[side] = at(SHOULDER_HEIGHT - UPPER_ARM);
                out.wrist[side] = at(SHOULDER_HEIGHT - UPPER_ARM - FOREARM);
            }
        }
        out.neck = neck(mesh, out.shoulder);
        out.is_plausible().then_some(out)
    }

    /// Joints of an average standing person as tall as the mesh, with the arms
    /// hanging down: a starting point for placing them by hand on a mesh that
    /// [`Self::measure`] does not recognise. `None` for an empty or flat mesh.
    pub fn by_proportions(mesh: &TriMesh) -> Option<Self> {
        let b = mesh.bounds();
        let h = b.size().y;
        if !(h.is_finite() && h > 1e-3) {
            return None;
        }
        let c = b.center();
        let at = |x: f32, y: f32| Vec3::new(c.x + x * h, b.min.y + y * h, c.z);
        let pair = |x: f32, y: f32| [at(x, y), at(-x, y)];
        let out = Self {
            neck: at(0.0, NECK_HEIGHT),
            shoulder: pair(HALF_SHOULDERS, SHOULDER_HEIGHT),
            elbow: pair(HALF_SHOULDERS, SHOULDER_HEIGHT - UPPER_ARM),
            wrist: pair(HALF_SHOULDERS, SHOULDER_HEIGHT - UPPER_ARM - FOREARM),
            hip: pair(HALF_HIPS, HIP_HEIGHT),
            knee: pair(HALF_HIPS, KNEE_HEIGHT),
            ankle: pair(HALF_HIPS, ANKLE_HEIGHT),
        };
        out.is_plausible().then_some(out)
    }
}

/// Lowest and highest point, or `None` for an empty or flat mesh.
pub(crate) fn height_range(mesh: &Welded) -> Option<(f32, f32)> {
    let (lo, hi) = mesh
        .positions
        .iter()
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    (hi - lo > 1e-3).then_some((lo, hi))
}

/// Height where the legs join, and the point on the body's axis there.
fn crotch(mesh: &Welded, floor: f32, h: f32) -> Option<(f32, Vec3)> {
    (0..60).map(|i| 0.30 + 0.005 * i as f32).find_map(|f| {
        let y = floor + f * h;
        let s = mesh.sections(Vec3::Y * y, Vec3::Y);
        let widest = s.first()?;
        // Two legs have similar outlines side by side; the pelvis is one.
        let twin = s.get(1).is_some_and(|t| {
            t.length > 0.6 * widest.length && (t.centre.z - widest.centre.z).abs() < 0.08 * h
        });
        (!twin).then_some((y, widest.centre))
    })
}

/// Centre of the leg on one side of the axis at height `y`.
fn leg_section(mesh: &Welded, y: f32, axis: Vec3, s: f32) -> Option<Vec3> {
    mesh.sections(Vec3::Y * y, Vec3::Y)
        .into_iter()
        .find(|c| (c.centre.x - axis.x) * s > 0.0)
        .map(|c| c.centre)
}

/// Follow the arm from the fingertips towards the body with vertical sections
/// and return its centre line, shoulder first.
fn trace_arm(mesh: &Welded, s: f32, axis: Vec3, h: f32) -> Vec<Vec3> {
    let Some(tip) = mesh
        .positions
        .iter()
        .copied()
        .max_by(|a, b| (a.x * s).total_cmp(&(b.x * s)))
    else {
        return Vec::new();
    };
    let step = 0.01 * h;
    let mut path = vec![tip];
    let mut widths: Vec<f32> = Vec::new();
    let mut x = tip.x * s - step;
    while x > axis.x * s + 0.03 * h {
        let last = path[path.len() - 1];
        let near = |c: &Section| {
            c.points
                .iter()
                .map(|p| p.distance_squared(last))
                .fold(f32::INFINITY, f32::min)
        };
        let Some(c) = mesh
            .sections(Vec3::X * (x * s), Vec3::X)
            .into_iter()
            .filter(|c| near(c) < (0.05 * h).powi(2))
            .max_by(|a, b| a.length.total_cmp(&b.length))
        else {
            break;
        };
        let (lo, hi) = c.range(|p| p.y);
        let mut sorted = widths.clone();
        sorted.sort_by(f32::total_cmp);
        let typical = sorted.get(sorted.len() / 2).copied().unwrap_or(hi - lo);
        // The section opens up where the arm meets the chest.
        if hi - lo > 0.16 * h || (path.len() > 12 && hi - lo > 2.2 * typical) {
            break;
        }
        widths.push(hi - lo);
        path.push(c.centre);
        x -= step;
    }
    path.reverse();
    path
}

/// Point at distance `d` along a polyline.
fn along(path: &[Vec3], mut d: f32) -> Vec3 {
    for w in path.windows(2) {
        let len = w[0].distance(w[1]);
        if d <= len {
            return w[0].lerp(w[1], d / len.max(1e-9));
        }
        d -= len;
    }
    path.last().copied().unwrap_or_default()
}

/// Neck base: going down from the thinnest section above the shoulders, where
/// the outline starts to widen into them.
fn neck(mesh: &Welded, shoulder: [Vec3; 2]) -> Vec3 {
    let middle = (shoulder[0] + shoulder[1]) / 2.0;
    let half = (shoulder[0].x - shoulder[1].x).abs() / 2.0;
    let top = mesh.positions.iter().fold(middle.y, |m, p| m.max(p.y));
    let (from, step) = (middle.y - 0.1 * half, 0.04 * half);
    let count = ((top - from) * 0.75 / step.max(1e-4)).clamp(1.0, 200.0) as usize;
    let widths: Vec<(f32, Vec3)> = (0..count)
        .filter_map(|i| {
            let y = from + step * i as f32;
            let s = mesh
                .sections(Vec3::Y * y, Vec3::Y)
                .into_iter()
                .find(|s| (s.centre.x - middle.x).abs() < half * 0.5)?;
            let (lo, hi) = s.range(|p| p.x);
            Some((hi - lo, Vec3::new(s.centre.x, y, s.centre.z)))
        })
        .collect();
    let Some(thin) = (0..widths.len()).min_by(|&a, &b| widths[a].0.total_cmp(&widths[b].0)) else {
        return middle;
    };
    let base = widths[..thin]
        .iter()
        .rposition(|w| w.0 > 1.4 * widths[thin].0)
        .unwrap_or(0);
    widths[base].1
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_mesh::primitives;

    #[test]
    fn joint_names_split_into_side_and_base() {
        let f = |n| side_and_base(n).map(|(s, b)| (s, b.as_str().to_owned()));
        for (name, side, base) in [
            ("upperarm01.L", 0, "upperarm01"),
            ("rig:LeftForeArm", 0, "forearm"),
            ("RightUpLeg", 1, "upleg"),
            ("hand_r", 1, "hand"),
            ("L_Foot", 0, "foot"),
            ("Upper Arm Right", 1, "upperarm"),
        ] {
            assert_eq!(f(name), Some((side, base.to_owned())), "{name}");
        }
        for name in ["spine01", "head", "root", "tail"] {
            assert_eq!(f(name), None, "{name}");
        }
    }

    #[test]
    fn placeholder_landmarks_match_its_mesh() {
        let known = Landmarks::placeholder();
        assert!(known.is_plausible());
        let found = Landmarks::measure(&primitives::placeholder_figure()).unwrap();
        for (a, b, limit) in [
            (known.shoulder[0], found.shoulder[0], 0.06),
            (known.wrist[1], found.wrist[1], 0.16),
            (known.knee[0], found.knee[0], 0.08),
            (known.hip[1], found.hip[1], 0.08),
        ] {
            assert!(a.distance(b) < limit, "{a} {b}");
        }
    }

    #[test]
    fn shapes_that_are_not_bodies_have_no_landmarks() {
        assert_eq!(
            Landmarks::measure(&primitives::uv_sphere(1.0, 32, 16)),
            None
        );
        assert_eq!(Landmarks::measure(&TriMesh::default()), None);
    }

    #[test]
    fn proportions_give_a_starting_point_for_any_upright_mesh() {
        let post = primitives::cuboid(Vec3::new(0.1, 0.9, 0.1));
        assert_eq!(Landmarks::measure(&post), None);
        let l = Landmarks::by_proportions(&post).unwrap();
        assert!(l.is_plausible());
        assert!((l.shoulder[0].y - (0.818 * 1.8 - 0.9)).abs() < 1e-4);
        assert!(crate::Body::new(&post, Some(l)).is_some());
        assert_eq!(Landmarks::by_proportions(&TriMesh::default()), None);
    }

    #[test]
    fn a_partial_skeleton_is_ignored() {
        let mesh = Welded::new(&primitives::placeholder_figure());
        let joints = [("upperarm01.L".to_owned(), Vec3::X)];
        assert_eq!(Landmarks::from_joints(&joints, &mesh), None);
    }
}
