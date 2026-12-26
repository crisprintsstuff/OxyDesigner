//! Measurements and placement anchors of a body.

use oxy_math::Vec3;
use oxy_mesh::TriMesh;

use crate::landmarks::{Landmarks, height_range};
use crate::section::{Section, Welded, tape};

/// Parts of the body that pieces are placed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodyPart {
    /// From the neck down: tops, coats and dresses.
    Torso,
    /// From the waist down: skirts and waistbands.
    Waist,
    LeftArm,
    RightArm,
    LeftForearm,
    RightForearm,
    LeftLeg,
    RightLeg,
    LeftShin,
    RightShin,
}

impl BodyPart {
    pub const ALL: [Self; 10] = [
        Self::Torso,
        Self::Waist,
        Self::LeftArm,
        Self::RightArm,
        Self::LeftForearm,
        Self::RightForearm,
        Self::LeftLeg,
        Self::RightLeg,
        Self::LeftShin,
        Self::RightShin,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Torso => "Torso",
            Self::Waist => "Waist",
            Self::LeftArm => "Left arm",
            Self::RightArm => "Right arm",
            Self::LeftForearm => "Left forearm",
            Self::RightForearm => "Right forearm",
            Self::LeftLeg => "Left leg",
            Self::RightLeg => "Right leg",
            Self::LeftShin => "Left shin",
            Self::RightShin => "Right shin",
        }
    }

    /// +1 for a part on the body's left (+X), −1 on its right, 0 for the trunk.
    pub fn side(self) -> f32 {
        match self {
            Self::Torso | Self::Waist => 0.0,
            Self::LeftArm | Self::LeftForearm | Self::LeftLeg | Self::LeftShin => 1.0,
            _ => -1.0,
        }
    }
}

/// Where a piece hangs from: an axis down the middle of a body part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// Upper end of the axis, world metres.
    pub top: Vec3,
    /// Unit direction down the part (towards the hand or foot).
    pub down: Vec3,
    /// Length of the axis, metres.
    pub length: f32,
    /// Largest distance from the axis to the skin along the covered length.
    pub radius: f32,
}

/// Tailoring measurements in metres. Girths follow a tape pulled tight.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measurements {
    pub height: f32,
    pub chest: f32,
    pub waist: f32,
    pub hips: f32,
    /// Shoulder to wrist along the arm.
    pub arm: f32,
}

/// A measured body.
#[derive(Clone, Debug)]
pub struct Body {
    mesh: Welded,
    landmarks: Landmarks,
    /// Height of the narrowest part of the trunk.
    waist: f32,
    /// Ground-plane centre of the trunk.
    axis: Vec3,
    measurements: Measurements,
}

impl Body {
    /// Measure a mesh around known landmarks, or find them on the mesh.
    /// `None` when it is not shaped like a standing body.
    pub fn new(mesh: &TriMesh, landmarks: Option<Landmarks>) -> Option<Self> {
        let mesh = Welded::new(mesh);
        let landmarks = match landmarks {
            Some(l) => l.is_plausible().then_some(l)?,
            None => Landmarks::measure_welded(&mesh)?,
        };
        let (floor, top) = height_range(&mesh)?;
        let l = &landmarks;
        let shoulder = (l.shoulder[0] + l.shoulder[1]) / 2.0;
        let hip = (l.hip[0] + l.hip[1]) / 2.0;
        let mut body = Self {
            axis: Vec3::new(shoulder.x, 0.0, hip.z),
            waist: hip.y,
            landmarks,
            measurements: Measurements::default(),
            mesh,
        };
        let trunk = shoulder.y - hip.y;
        let heights =
            |from: f32, to: f32| (0..=24).map(move |i| from + (to - from) * i as f32 / 24.0);
        let (chest_top, chest_low) = (shoulder.y - 0.05 * trunk, hip.y + 0.55 * trunk);
        let girth = |b: &Self, y: f32| (y, tape(b.trunk(y).into_iter()));
        let measured = |b: &Self, from, to| -> Vec<(f32, f32)> {
            heights(from, to)
                .map(|y| girth(b, y))
                .filter(|g| g.1 > 0.0)
                .collect()
        };
        let widest = |v: &[(f32, f32)]| v.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1));
        let waist = measured(&body, hip.y + 0.15 * trunk, chest_low + 0.1 * trunk)
            .into_iter()
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((y, _)) = waist {
            body.waist = y;
        }
        // Up to the armpits, where the arms join the outline.
        let below_arms: Vec<_> = heights(chest_low, chest_top)
            .take_while(|y| !body.arms_joined(*y))
            .map(|y| girth(&body, y))
            .filter(|g| g.1 > 0.0)
            .collect();
        let chest = widest(&below_arms);
        let hips = widest(&measured(&body, hip.y - 0.08 * trunk, body.waist));
        // Centre the axis front to back in the chest.
        if let Some((y, _)) = chest {
            let (lo, hi) = body
                .trunk(y)
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p.z), hi.max(p.z))
                });
            body.axis.z = (lo + hi) / 2.0;
        }
        let l = &body.landmarks;
        body.measurements = Measurements {
            height: top - floor,
            chest: chest.map_or(0.0, |c| c.1),
            waist: waist.map_or(0.0, |c| c.1),
            hips: hips.map_or(0.0, |c| c.1),
            arm: l.shoulder[0].distance(l.elbow[0]) + l.elbow[0].distance(l.wrist[0]),
        };
        Some(body)
    }

    pub fn landmarks(&self) -> &Landmarks {
        &self.landmarks
    }

    pub fn measurements(&self) -> Measurements {
        self.measurements
    }

    fn half_shoulders(&self) -> f32 {
        let l = &self.landmarks;
        (l.shoulder[0].x - l.shoulder[1].x).abs() / 2.0
    }

    /// Whether the trunk's outline runs out into an arm at height `y`.
    fn arms_joined(&self, y: f32) -> bool {
        let half = self.half_shoulders();
        self.mesh
            .sections(Vec3::Y * y, Vec3::Y)
            .iter()
            .filter(|s| (s.centre.x - self.axis.x).abs() < half)
            .any(|s| s.range(|p| (p.x - self.axis.x).abs()).1 > 1.15 * half)
    }

    /// Outline of the trunk (or both legs) at height `y`, without the arms.
    fn trunk(&self, y: f32) -> Vec<Vec3> {
        let half = self.half_shoulders();
        let off = |x: f32| (x - self.axis.x).abs();
        self.mesh
            .sections(Vec3::Y * y, Vec3::Y)
            .into_iter()
            .filter(|s| off(s.centre.x) < half)
            .flat_map(|s| s.points)
            // Arms held out join the trunk near the armpits.
            .filter(|p| off(p.x) <= 1.15 * half)
            .collect()
    }

    /// The anchor for a piece that covers `length` metres down from the top of
    /// `part`. Long pieces follow the whole limb, short ones its first half.
    pub fn anchor(&self, part: BodyPart, length: f32) -> Anchor {
        let axis = self.axis(part, length);
        let radius = match part {
            BodyPart::Torso | BodyPart::Waist => self.trunk_radius(&axis, length),
            _ => self.limb_radius(&axis, length),
        };
        Anchor { radius, ..axis }
    }

    /// An [`anchor`](Self::anchor) without measuring its radius, which is 0.
    pub fn axis(&self, part: BodyPart, length: f32) -> Anchor {
        let l = &self.landmarks;
        let side = usize::from(part.side() < 0.0);
        let limb = |a: [Vec3; 2], b: [Vec3; 2], c: [Vec3; 2]| {
            let (a, b, c) = (a[side], b[side], c[side]);
            let end = if length <= 1.15 * a.distance(b) { b } else { c };
            let span = a.distance(end);
            Anchor {
                top: a,
                down: (end - a) / span.max(1e-6),
                length: span,
                radius: 0.0,
            }
        };
        match part {
            BodyPart::Torso => self.along_trunk(l.neck.y),
            BodyPart::Waist => self.along_trunk(self.waist),
            BodyPart::LeftArm | BodyPart::RightArm => limb(l.shoulder, l.elbow, l.wrist),
            BodyPart::LeftForearm | BodyPart::RightForearm => limb(l.elbow, l.wrist, l.wrist),
            BodyPart::LeftLeg | BodyPart::RightLeg => limb(l.hip, l.knee, l.ankle),
            BodyPart::LeftShin | BodyPart::RightShin => limb(l.knee, l.ankle, l.ankle),
        }
    }

    fn along_trunk(&self, top: f32) -> Anchor {
        let knee = (self.landmarks.knee[0].y + self.landmarks.knee[1].y) / 2.0;
        Anchor {
            top: Vec3::new(self.axis.x, top, self.axis.z),
            down: Vec3::NEG_Y,
            length: top - knee,
            radius: 0.0,
        }
    }

    fn trunk_radius(&self, axis: &Anchor, length: f32) -> f32 {
        let covered = length.min(axis.length);
        (0..=16)
            .flat_map(|i| self.trunk(axis.top.y - covered * i as f32 / 16.0))
            .map(|p| Vec3::new(p.x - self.axis.x, 0.0, p.z - self.axis.z).length())
            .fold(0.0, f32::max)
    }

    fn limb_radius(&self, axis: &Anchor, length: f32) -> f32 {
        let reach = |s: &Section| {
            s.points
                .iter()
                .map(|p| (*p - axis.top).reject_from_normalized(axis.down).length())
                .fold(0.0, f32::max)
        };
        let mut radii: Vec<f32> = (2..=16)
            .filter_map(|i| {
                let at = axis.top + axis.down * (length.min(axis.length) * i as f32 / 16.0);
                self.mesh
                    .sections(at, axis.down)
                    .iter()
                    .min_by(|a, b| {
                        a.centre
                            .distance_squared(at)
                            .total_cmp(&b.centre.distance_squared(at))
                    })
                    .map(reach)
            })
            .collect();
        radii.sort_by(f32::total_cmp);
        // Near the joint the section runs into the trunk: skip those outliers.
        let typical = radii.get(radii.len() / 2).copied().unwrap_or(0.05);
        radii
            .iter()
            .copied()
            .filter(|r| *r <= 1.6 * typical)
            .fold(0.01, f32::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_mesh::primitives;

    fn placeholder() -> Body {
        Body::new(
            &primitives::placeholder_figure(),
            Some(Landmarks::placeholder()),
        )
        .unwrap()
    }

    #[test]
    fn any_joints_that_pass_the_check_give_finite_anchors() {
        let mesh = primitives::placeholder_figure();
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        };
        let mut tried = 0;
        for _ in 0..200 {
            let mut l = Landmarks::placeholder();
            for j in crate::Joint::ALL {
                let by = Vec3::new(noise(), noise(), noise()) * 0.8;
                l = l.moved(j, l.get(j) + by, false);
            }
            if !l.is_plausible() {
                continue;
            }
            tried += 1;
            let body = Body::new(&mesh, Some(l)).unwrap();
            for part in BodyPart::ALL {
                let a = body.anchor(part, 0.4);
                assert!(a.top.is_finite() && a.radius.is_finite() && a.length.is_finite());
                assert!((a.down.length() - 1.0).abs() < 1e-3, "{part:?} {a:?} {l:?}");
            }
        }
        assert!(tried > 20, "{tried}");
    }

    #[test]
    fn placeholder_measures_like_its_boxes() {
        let m = placeholder().measurements();
        assert!((m.height - 1.69).abs() < 0.01, "{m:?}");
        // The chest is a 0.34 x 0.20 m box, the hips 0.32 x 0.20 m.
        assert!((m.chest - 1.08).abs() < 0.01, "{m:?}");
        assert!((m.hips - 1.04).abs() < 0.05, "{m:?}");
        assert!((m.arm - 0.6).abs() < 1e-4, "{m:?}");
    }

    #[test]
    fn anchors_run_down_the_middle_of_each_part() {
        let b = placeholder();
        let arm = b.anchor(BodyPart::LeftArm, 0.2);
        let (sin, cos) = 40f32.to_radians().sin_cos();
        assert!(arm.down.distance(Vec3::new(sin, -cos, 0.0)) < 1e-4);
        // Half the diagonal of the 0.08 m square arm.
        assert!((arm.radius - 0.0566).abs() < 0.002, "{arm:?}");
        let right = b.anchor(BodyPart::RightArm, 0.2);
        assert!((right.top.x + arm.top.x).abs() < 1e-6);
        assert!((right.radius - arm.radius).abs() < 1e-3);

        let torso = b.anchor(BodyPart::Torso, 0.6);
        assert_eq!(torso.down, Vec3::NEG_Y);
        assert!((torso.radius - 0.197).abs() < 0.01, "{torso:?}");
        assert!(b.anchor(BodyPart::LeftLeg, 0.3).down.y < -0.99);
    }

    #[test]
    fn long_pieces_follow_the_whole_limb() {
        let mut l = Landmarks::placeholder();
        l.wrist[0].z += 0.2;
        let b = Body::new(&primitives::placeholder_figure(), Some(l)).unwrap();
        assert!(b.anchor(BodyPart::LeftArm, 0.2).down.z.abs() < 1e-4);
        assert!(b.anchor(BodyPart::LeftArm, 0.55).down.z > 0.2);
    }
}
