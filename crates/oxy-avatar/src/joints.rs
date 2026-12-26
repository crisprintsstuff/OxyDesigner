//! Naming, moving and checking single joints.

use oxy_math::Vec3;

use crate::Landmarks;

/// One joint of [`Landmarks`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Joint {
    Neck,
    LeftShoulder,
    RightShoulder,
    LeftElbow,
    RightElbow,
    LeftWrist,
    RightWrist,
    LeftHip,
    RightHip,
    LeftKnee,
    RightKnee,
    LeftAnkle,
    RightAnkle,
}

impl Joint {
    pub const ALL: [Self; 13] = [
        Self::Neck,
        Self::LeftShoulder,
        Self::RightShoulder,
        Self::LeftElbow,
        Self::RightElbow,
        Self::LeftWrist,
        Self::RightWrist,
        Self::LeftHip,
        Self::RightHip,
        Self::LeftKnee,
        Self::RightKnee,
        Self::LeftAnkle,
        Self::RightAnkle,
    ];

    /// Joints to connect when drawing the body.
    pub const BONES: [(Self, Self); 13] = [
        (Self::Neck, Self::LeftShoulder),
        (Self::Neck, Self::RightShoulder),
        (Self::LeftShoulder, Self::LeftElbow),
        (Self::RightShoulder, Self::RightElbow),
        (Self::LeftElbow, Self::LeftWrist),
        (Self::RightElbow, Self::RightWrist),
        (Self::Neck, Self::LeftHip),
        (Self::Neck, Self::RightHip),
        (Self::LeftHip, Self::RightHip),
        (Self::LeftHip, Self::LeftKnee),
        (Self::RightHip, Self::RightKnee),
        (Self::LeftKnee, Self::LeftAnkle),
        (Self::RightKnee, Self::RightAnkle),
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Neck => "Neck",
            Self::LeftShoulder => "Left shoulder",
            Self::RightShoulder => "Right shoulder",
            Self::LeftElbow => "Left elbow",
            Self::RightElbow => "Right elbow",
            Self::LeftWrist => "Left wrist",
            Self::RightWrist => "Right wrist",
            Self::LeftHip => "Left hip",
            Self::RightHip => "Right hip",
            Self::LeftKnee => "Left knee",
            Self::RightKnee => "Right knee",
            Self::LeftAnkle => "Left ankle",
            Self::RightAnkle => "Right ankle",
        }
    }

    /// The same joint on the other side; `None` for the neck.
    pub fn twin(self) -> Option<Self> {
        Some(match self {
            Self::Neck => return None,
            Self::LeftShoulder => Self::RightShoulder,
            Self::RightShoulder => Self::LeftShoulder,
            Self::LeftElbow => Self::RightElbow,
            Self::RightElbow => Self::LeftElbow,
            Self::LeftWrist => Self::RightWrist,
            Self::RightWrist => Self::LeftWrist,
            Self::LeftHip => Self::RightHip,
            Self::RightHip => Self::LeftHip,
            Self::LeftKnee => Self::RightKnee,
            Self::RightKnee => Self::LeftKnee,
            Self::LeftAnkle => Self::RightAnkle,
            Self::RightAnkle => Self::LeftAnkle,
        })
    }
}

impl Landmarks {
    pub fn get(&self, joint: Joint) -> Vec3 {
        let mut copy = *self;
        *copy.slot(joint)
    }

    fn slot(&mut self, joint: Joint) -> &mut Vec3 {
        match joint {
            Joint::Neck => &mut self.neck,
            Joint::LeftShoulder => &mut self.shoulder[0],
            Joint::RightShoulder => &mut self.shoulder[1],
            Joint::LeftElbow => &mut self.elbow[0],
            Joint::RightElbow => &mut self.elbow[1],
            Joint::LeftWrist => &mut self.wrist[0],
            Joint::RightWrist => &mut self.wrist[1],
            Joint::LeftHip => &mut self.hip[0],
            Joint::RightHip => &mut self.hip[1],
            Joint::LeftKnee => &mut self.knee[0],
            Joint::RightKnee => &mut self.knee[1],
            Joint::LeftAnkle => &mut self.ankle[0],
            Joint::RightAnkle => &mut self.ankle[1],
        }
    }

    /// Move one joint to a point in world metres. With `both`, its twin makes
    /// the mirrored movement from wherever it is, so an uneven pose stays
    /// uneven. The result may be implausible; see [`Self::check`].
    pub fn moved(&self, joint: Joint, to: Vec3, both: bool) -> Self {
        let mut out = *self;
        let by = to - self.get(joint);
        *out.slot(joint) = to;
        if let Some(twin) = joint.twin().filter(|_| both) {
            *out.slot(twin) += Vec3::new(-by.x, by.y, by.z);
        }
        out
    }

    /// The proportions of a standing body, whatever its style: shoulders over
    /// hips over knees over ankles, left on +X. `Err` says what is wrong.
    pub fn check(&self) -> Result<(), &'static str> {
        if !Joint::ALL.iter().all(|j| self.get(*j).is_finite()) {
            return Err("a joint has no valid position");
        }
        for i in 0..2 {
            if self.neck.y <= self.hip[i].y {
                return Err("the neck must stay above the hips");
            }
            if self.shoulder[i].y <= self.hip[i].y {
                return Err("the shoulders must stay above the hips");
            }
            if self.hip[i].y <= self.knee[i].y {
                return Err("the hips must stay above the knees");
            }
            if self.knee[i].y <= self.ankle[i].y {
                return Err("the knees must stay above the ankles");
            }
            if self.shoulder[i].distance(self.elbow[i]) <= 1e-3
                || self.elbow[i].distance(self.wrist[i]) <= 1e-3
            {
                return Err("the arm joints must stay apart");
            }
        }
        if self.shoulder[0].x <= self.shoulder[1].x || self.hip[0].x <= self.hip[1].x {
            return Err("the left and right joints must not cross");
        }
        Ok(())
    }

    pub fn is_plausible(&self) -> bool {
        self.check().is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joints_name_distinct_points_and_pair_up() {
        let l = Landmarks::placeholder();
        for (i, a) in Joint::ALL.into_iter().enumerate() {
            for b in &Joint::ALL[i + 1..] {
                assert_ne!(l.get(a), l.get(*b), "{a:?} {b:?}");
                assert_ne!(a.label(), b.label());
            }
            if let Some(t) = a.twin() {
                assert_eq!(t.twin(), Some(a));
                assert_eq!(l.get(t).x, -l.get(a).x);
            }
        }
    }

    #[test]
    fn moving_both_sides_mirrors_the_movement_not_the_position() {
        let mut l = Landmarks::placeholder();
        l.elbow[1] += Vec3::new(0.0, 0.1, 0.0);
        let by = Vec3::new(0.02, -0.03, 0.04);
        let to = l.elbow[0] + by;
        let one = l.moved(Joint::LeftElbow, to, false);
        assert_eq!((one.elbow[0], one.elbow[1]), (to, l.elbow[1]));
        let two = l.moved(Joint::LeftElbow, to, true);
        assert!((two.elbow[1] - l.elbow[1] - Vec3::new(-0.02, -0.03, 0.04)).length() < 1e-6);
        let neck = l.moved(Joint::Neck, l.neck + by, true);
        assert_eq!(neck, l.moved(Joint::Neck, l.neck + by, false));
    }

    #[test]
    fn impossible_bodies_are_explained() {
        let l = Landmarks::placeholder();
        assert_eq!(l.check(), Ok(()));
        for (joint, to, why) in [
            (Joint::LeftHip, Vec3::new(0.1, 0.1, 0.0), "knees"),
            (Joint::RightShoulder, Vec3::new(0.5, 1.4, 0.0), "cross"),
            (Joint::Neck, Vec3::ZERO, "neck"),
            (Joint::LeftWrist, l.elbow[0], "apart"),
            (Joint::LeftKnee, Vec3::NAN, "valid"),
        ] {
            let err = l.moved(joint, to, false).check().unwrap_err();
            assert!(err.contains(why), "{joint:?}: {err}");
        }
    }
}
