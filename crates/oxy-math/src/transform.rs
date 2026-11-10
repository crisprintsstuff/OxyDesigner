//! 2D rigid/similarity transforms for placing pattern pieces on the canvas.

use glam::{DMat2, DVec2};

/// Rotation + optional mirror + translation in 2D (`p' = R·M·p + t`).
///
/// Pattern pieces are never scaled when placed, so this type has no scale.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Transform2 {
    /// Rotation angle in radians (counter-clockwise).
    pub rotation: f64,
    /// Mirror across the local Y axis (x → −x) before rotating.
    pub mirrored: bool,
    pub translation: DVec2,
}

impl Default for Transform2 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform2 {
    pub const IDENTITY: Self = Self {
        rotation: 0.0,
        mirrored: false,
        translation: DVec2::ZERO,
    };

    pub fn from_translation(t: DVec2) -> Self {
        Self {
            translation: t,
            ..Self::IDENTITY
        }
    }

    pub fn from_rotation(angle: f64) -> Self {
        Self {
            rotation: angle,
            ..Self::IDENTITY
        }
    }

    /// Linear part as a matrix.
    pub fn matrix(&self) -> DMat2 {
        let r = DMat2::from_angle(self.rotation);
        if self.mirrored {
            r * DMat2::from_diagonal(DVec2::new(-1.0, 1.0))
        } else {
            r
        }
    }

    pub fn apply_point(&self, p: DVec2) -> DVec2 {
        self.matrix() * p + self.translation
    }

    pub fn apply_vector(&self, v: DVec2) -> DVec2 {
        self.matrix() * v
    }

    /// `self ∘ other`: apply `other` first, then `self`.
    #[must_use]
    pub fn then_after(&self, other: &Self) -> Self {
        // R1 M1 (R2 M2 p + t2) + t1. A mirror flips the sense of the inner rotation.
        let inner_rot = if self.mirrored {
            -other.rotation
        } else {
            other.rotation
        };
        Self {
            rotation: self.rotation + inner_rot,
            mirrored: self.mirrored ^ other.mirrored,
            translation: self.apply_point(other.translation),
        }
    }

    /// This transform followed by a rotation of `angle` radians about `center`.
    #[must_use]
    pub fn rotated_about(&self, center: DVec2, angle: f64) -> Self {
        let r = Self::from_translation(center)
            .then_after(&Self::from_rotation(angle))
            .then_after(&Self::from_translation(-center));
        r.then_after(self)
    }

    /// This transform followed by a mirror across the vertical line through `center`.
    #[must_use]
    pub fn mirrored_about(&self, center: DVec2) -> Self {
        let m = Self {
            rotation: 0.0,
            mirrored: true,
            translation: DVec2::ZERO,
        };
        Self::from_translation(center)
            .then_after(&m)
            .then_after(&Self::from_translation(-center))
            .then_after(self)
    }

    #[must_use]
    pub fn inverse(&self) -> Self {
        let inv = self.matrix().inverse();
        // For a mirrored transform the linear part is its own-angle reflection.
        let rotation = if self.mirrored {
            self.rotation
        } else {
            -self.rotation
        };
        Self {
            rotation,
            mirrored: self.mirrored,
            translation: -(inv * self.translation),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;
    use proptest::prelude::*;

    fn arb_t() -> impl Strategy<Value = Transform2> {
        (-10.0..10.0f64, any::<bool>(), -5.0..5.0f64, -5.0..5.0f64).prop_map(|(r, m, x, y)| {
            Transform2 {
                rotation: r,
                mirrored: m,
                translation: DVec2::new(x, y),
            }
        })
    }

    proptest! {
        #[test]
        fn inverse_roundtrips(t in arb_t(), x in -3.0..3.0f64, y in -3.0..3.0f64) {
            let p = DVec2::new(x, y);
            let q = t.inverse().apply_point(t.apply_point(p));
            prop_assert!((q - p).length() < 1e-9);
        }

        #[test]
        fn composition_matches_sequential(a in arb_t(), b in arb_t(), x in -3.0..3.0f64, y in -3.0..3.0f64) {
            let p = DVec2::new(x, y);
            let seq = a.apply_point(b.apply_point(p));
            let comp = a.then_after(&b).apply_point(p);
            prop_assert!((seq - comp).length() < 1e-9);
        }
    }

    #[test]
    fn rotate_and_mirror_about_a_point() {
        let c = DVec2::new(1.0, 1.0);
        let t = Transform2::IDENTITY.rotated_about(c, std::f64::consts::FRAC_PI_2);
        assert!((t.apply_point(c) - c).length() < 1e-12, "centre is fixed");
        assert!((t.apply_point(DVec2::new(2.0, 1.0)) - DVec2::new(1.0, 2.0)).length() < 1e-12);
        let m = Transform2::from_translation(DVec2::new(0.5, 0.0)).mirrored_about(c);
        // (0,0) -> (0.5,0) -> mirrored across x = 1 -> (1.5, 0)
        assert!((m.apply_point(DVec2::ZERO) - DVec2::new(1.5, 0.0)).length() < 1e-12);
        assert!(m.mirrored);
    }

    #[test]
    fn quarter_turn() {
        let t = Transform2::from_rotation(std::f64::consts::FRAC_PI_2);
        let p = t.apply_point(DVec2::X);
        assert_relative_eq!(p.x, 0.0, epsilon = 1e-12);
        assert_relative_eq!(p.y, 1.0, epsilon = 1e-12);
    }
}
