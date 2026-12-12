//! Rays and planes for 3D picking and placement.

use glam::Vec3;

/// A ray `origin + t · dir` for `t ≥ 0`. `dir` is unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ray3 {
    pub origin: Vec3,
    pub dir: Vec3,
}

impl Ray3 {
    /// Create a ray; `dir` is normalised. Returns `None` for a zero direction.
    pub fn new(origin: Vec3, dir: Vec3) -> Option<Self> {
        dir.try_normalize().map(|dir| Self { origin, dir })
    }

    pub fn at(&self, t: f32) -> Vec3 {
        self.origin + self.dir * t
    }

    /// Ray parameter where the ray meets a triangle (Möller–Trumbore), or
    /// `None` if it misses. Both faces count as hits.
    pub fn intersect_triangle(&self, a: Vec3, b: Vec3, c: Vec3) -> Option<f32> {
        self.triangle_hit(a, b, c).map(|(distance, _)| distance)
    }

    /// Distance along the ray and barycentric weights in (a, b, c) order.
    /// Accepts either winding and skips parallel or degenerate triangles.
    pub fn triangle_hit(&self, a: Vec3, b: Vec3, c: Vec3) -> Option<(f32, Vec3)> {
        const EPS: f32 = 1e-9;
        let (e1, e2) = (b - a, c - a);
        let p = self.dir.cross(e2);
        let det = e1.dot(p);
        if det.abs() < EPS {
            return None;
        }
        let inv = 1.0 / det;
        let s = self.origin - a;
        let u = s.dot(p) * inv;
        if !(0.0..=1.0).contains(&u) {
            return None;
        }
        let q = s.cross(e1);
        let v = self.dir.dot(q) * inv;
        if v < 0.0 || u + v > 1.0 {
            return None;
        }
        let t = e2.dot(q) * inv;
        (t >= 0.0).then_some((t, Vec3::new(1.0 - u - v, u, v)))
    }

    /// Ray parameter of the nearest point where the ray enters an AABB
    /// (slab test). `Some(0)` if the origin is inside.
    pub fn intersect_aabb(&self, bounds: &crate::Aabb3) -> Option<f32> {
        let inv = self.dir.recip();
        let t1 = (bounds.min - self.origin) * inv;
        let t2 = (bounds.max - self.origin) * inv;
        let t_near = t1.min(t2).max_element().max(0.0);
        let t_far = t1.max(t2).min_element();
        (t_near <= t_far).then_some(t_near)
    }
}

/// A plane `{ p : normal · p = distance }`. `normal` is unit length.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Plane {
    pub normal: Vec3,
    pub distance: f32,
}

impl Plane {
    /// The ground plane `y = 0`.
    pub const GROUND: Self = Self {
        normal: Vec3::Y,
        distance: 0.0,
    };

    /// Plane through `point` with the given normal (normalised). `None` for a zero normal.
    pub fn from_point_normal(point: Vec3, normal: Vec3) -> Option<Self> {
        normal.try_normalize().map(|n| Self {
            normal: n,
            distance: n.dot(point),
        })
    }

    /// Signed distance from the plane; positive on the side the normal points to.
    pub fn signed_distance(&self, p: Vec3) -> f32 {
        self.normal.dot(p) - self.distance
    }

    pub fn project(&self, p: Vec3) -> Vec3 {
        p - self.normal * self.signed_distance(p)
    }

    /// Ray parameter where the ray crosses the plane, if it does for `t ≥ 0`.
    pub fn intersect_ray(&self, ray: &Ray3) -> Option<f32> {
        let denom = self.normal.dot(ray.dir);
        if denom.abs() < 1e-9 {
            return None;
        }
        let t = -self.signed_distance(ray.origin) / denom;
        (t >= 0.0).then_some(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Aabb3;

    fn ray(o: [f32; 3], d: [f32; 3]) -> Ray3 {
        Ray3::new(Vec3::from(o), Vec3::from(d)).unwrap()
    }

    #[test]
    fn triangle_hit_and_miss() {
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
        let t = ray([0.25, 0.25, 2.0], [0.0, 0.0, -1.0]).intersect_triangle(a, b, c);
        assert_eq!(t, Some(2.0));
        let r = ray([0.25, 0.5, 2.0], [0.0, 0.0, -1.0]);
        assert_eq!(
            r.triangle_hit(a, b, c),
            Some((2.0, Vec3::new(0.25, 0.25, 0.5)))
        );
        assert_eq!(
            r.triangle_hit(a, c, b),
            Some((2.0, Vec3::new(0.25, 0.5, 0.25)))
        );
        assert_eq!(r.triangle_hit(a, a, c), None);
        assert!(
            ray([0.8, 0.8, 2.0], [0.0, 0.0, -1.0])
                .intersect_triangle(a, b, c)
                .is_none()
        );
        // Behind the origin.
        assert!(
            ray([0.25, 0.25, 2.0], [0.0, 0.0, 1.0])
                .intersect_triangle(a, b, c)
                .is_none()
        );
    }

    #[test]
    fn aabb_slab_test() {
        let b = Aabb3::new(Vec3::splat(-1.0), Vec3::splat(1.0));
        assert_eq!(
            ray([-5.0, 0.0, 0.0], [1.0, 0.0, 0.0]).intersect_aabb(&b),
            Some(4.0)
        );
        assert_eq!(
            ray([0.0, 0.0, 0.0], [0.0, 1.0, 0.0]).intersect_aabb(&b),
            Some(0.0)
        );
        assert!(
            ray([-5.0, 3.0, 0.0], [1.0, 0.0, 0.0])
                .intersect_aabb(&b)
                .is_none()
        );
    }

    #[test]
    fn plane_ray_and_distance() {
        let p = Plane::GROUND;
        let r = ray([0.0, 2.0, 0.0], [0.0, -1.0, 0.0]);
        assert_eq!(p.intersect_ray(&r), Some(2.0));
        assert_eq!(p.signed_distance(Vec3::new(3.0, -0.5, 1.0)), -0.5);
        let q =
            Plane::from_point_normal(Vec3::new(0.0, 0.0, 2.0), Vec3::new(0.0, 0.0, 3.0)).unwrap();
        assert_eq!(
            q.project(Vec3::new(1.0, 1.0, 5.0)),
            Vec3::new(1.0, 1.0, 2.0)
        );
        assert!(Ray3::new(Vec3::ZERO, Vec3::ZERO).is_none());
    }
}
