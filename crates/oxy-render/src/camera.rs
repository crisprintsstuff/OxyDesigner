use oxy_math::{Aabb3, DVec2, Mat4, Vec3};

/// Turntable camera orbiting a target point. Y is up. Units: metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitCamera {
    pub target: Vec3,
    pub distance: f32,
    /// Rotation around +Y, radians. 0 looks along −Z (from +Z towards the target).
    pub yaw: f32,
    /// Elevation, radians, clamped to just under ±90°.
    pub pitch: f32,
    /// Vertical field of view, radians.
    pub fov_y: f32,
    /// Parallel projection with the same scale at the orbit target.
    pub orthographic: bool,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 1.0, 0.0),
            distance: 3.5,
            yaw: 0.35,
            pitch: 0.15,
            fov_y: 35f32.to_radians(),
            orthographic: false,
        }
    }
}

impl OrbitCamera {
    const MAX_PITCH: f32 = 1.55;
    const MIN_DISTANCE: f32 = 0.02;
    const MAX_DISTANCE: f32 = 500.0;

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Y)
    }

    /// Clip planes scale with distance to keep depth precision useful.
    pub fn projection(&self, aspect: f32) -> Mat4 {
        let near = (self.distance * 0.01).max(0.001);
        let far = self.distance * 100.0 + 10.0;
        let aspect = aspect.max(1e-3);
        if self.orthographic {
            let h = self.distance * (0.5 * self.fov_y).tan();
            Mat4::orthographic_rh(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            Mat4::perspective_rh(self.fov_y, aspect, near, far)
        }
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection(aspect) * self.view()
    }

    /// Rotate by angles in radians.
    pub fn orbit(&mut self, d_yaw: f32, d_pitch: f32) {
        self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + d_pitch).clamp(-Self::MAX_PITCH, Self::MAX_PITCH);
    }

    /// Pan by a screen-space delta in pixels, for a viewport `height_px` tall,
    /// so the point under the cursor follows the cursor at the target depth.
    pub fn pan(&mut self, dx_px: f32, dy_px: f32, height_px: f32) {
        let metres_per_px = 2.0 * self.distance * (self.fov_y * 0.5).tan() / height_px.max(1.0);
        let view = self.view();
        let right = view.row(0).truncate();
        let up = view.row(1).truncate();
        self.target += (-right * dx_px + up * dy_px) * metres_per_px;
    }

    /// Multiply the distance by `factor` (< 1 zooms in).
    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance * factor).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }

    /// Frame all eight corners, including in a narrow split pane.
    pub fn frame_in(&mut self, bounds: Aabb3, aspect: f32) {
        if bounds.is_empty() {
            return;
        }
        self.target = bounds.center();
        let basis = self.view();
        let slope = (self.fov_y * 0.5).tan();
        let r = bounds.size() * 0.5;
        let mut distance = Self::MIN_DISTANCE;
        for x in [-r.x, r.x] {
            for y in [-r.y, r.y] {
                for z in [-r.z, r.z] {
                    let v = basis.transform_vector3(Vec3::new(x, y, z));
                    let depth = if self.orthographic { 0.0 } else { v.z };
                    distance = distance
                        .max(depth + (v.x.abs() / aspect.max(0.001)).max(v.y.abs()) / slope);
                }
            }
        }
        self.distance = (distance * 1.12).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }

    /// Fit a bounding box in view, keeping the current angles.
    pub fn frame(&mut self, bounds: Aabb3) {
        if bounds.is_empty() {
            return;
        }
        let radius = (bounds.size().length() * 0.5).max(0.05);
        self.target = bounds.center();
        self.distance =
            (radius / (self.fov_y * 0.5).sin() * 1.1).clamp(Self::MIN_DISTANCE, Self::MAX_DISTANCE);
    }
}

/// 2D canvas camera. World units are metres (pattern space, +Y up); screen
/// units are physical pixels with +Y down and the origin at the top-left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera2d {
    /// World point shown at the centre of the view.
    pub center: DVec2,
    /// Zoom: physical pixels per metre.
    pub pixels_per_metre: f64,
}

impl Default for Camera2d {
    fn default() -> Self {
        Self {
            center: DVec2::ZERO,
            pixels_per_metre: 1000.0,
        }
    }
}

impl Camera2d {
    const MIN_ZOOM: f64 = 20.0; // 1 px = 5 cm
    const MAX_ZOOM: f64 = 200_000.0; // 1 px = 5 µm

    pub fn screen_to_world(&self, screen: DVec2, view_size: DVec2) -> DVec2 {
        let d = screen - view_size * 0.5;
        self.center + DVec2::new(d.x, -d.y) / self.pixels_per_metre
    }

    pub fn world_to_screen(&self, world: DVec2, view_size: DVec2) -> DVec2 {
        let d = (world - self.center) * self.pixels_per_metre;
        view_size * 0.5 + DVec2::new(d.x, -d.y)
    }

    /// Pan by a screen-space delta in pixels.
    pub fn pan(&mut self, delta_px: DVec2) {
        self.center -= DVec2::new(delta_px.x, -delta_px.y) / self.pixels_per_metre;
    }

    /// Zoom by `factor` around a screen point, which stays fixed on screen.
    pub fn zoom_at(&mut self, factor: f64, screen: DVec2, view_size: DVec2) {
        let anchor = self.screen_to_world(screen, view_size);
        self.pixels_per_metre =
            (self.pixels_per_metre * factor).clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
        let moved = self.screen_to_world(screen, view_size);
        self.center += anchor - moved;
    }

    /// Fit a world-space rectangle with a margin of `margin_px` on each side.
    pub fn frame(&mut self, min: DVec2, max: DVec2, view_size: DVec2, margin_px: f64) {
        let size = (max - min).max(DVec2::splat(1e-3));
        let avail = (view_size - DVec2::splat(2.0 * margin_px)).max(DVec2::ONE);
        self.center = (min + max) * 0.5;
        self.pixels_per_metre = (avail / size)
            .min_element()
            .clamp(Self::MIN_ZOOM, Self::MAX_ZOOM);
    }

    /// World → clip-space matrix for a view of `view_size` pixels.
    pub fn clip_from_world(&self, view_size: DVec2) -> Mat4 {
        let s = 2.0 * self.pixels_per_metre / view_size.max(DVec2::ONE);
        let t = -self.center * s;
        Mat4::from_cols_array(&[
            s.x as f32, 0.0, 0.0, 0.0, //
            0.0, s.y as f32, 0.0, 0.0, //
            0.0, 0.0, 1.0, 0.0, //
            t.x as f32, t.y as f32, 0.0, 1.0,
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn eye_distance_matches() {
        let mut c = OrbitCamera::default();
        c.orbit(1.0, 0.5);
        assert_relative_eq!(c.eye().distance(c.target), c.distance, epsilon = 1e-5);
    }

    #[test]
    fn pitch_is_clamped() {
        let mut c = OrbitCamera::default();
        c.orbit(0.0, 10.0);
        assert!(c.pitch <= 1.55);
    }

    #[test]
    fn target_projects_to_screen_centre() {
        let c = OrbitCamera::default();
        let clip = c.view_projection(1.5) * c.target.extend(1.0);
        assert_relative_eq!(clip.x / clip.w, 0.0, epsilon = 1e-5);
        assert_relative_eq!(clip.y / clip.w, 0.0, epsilon = 1e-5);
    }

    #[test]
    fn framed_box_is_visible() {
        let mut c = OrbitCamera::default();
        let b = Aabb3::new(Vec3::new(-0.3, 0.0, -0.2), Vec3::new(0.3, 1.7, 0.2));
        c.frame(b);
        let vp = c.view_projection(1.0);
        for corner in [b.min, b.max, Vec3::new(b.min.x, b.max.y, b.max.z)] {
            let p = vp * corner.extend(1.0);
            let ndc = p.truncate() / p.w;
            assert!(ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0, "{ndc}");
        }
    }

    #[test]
    fn frame_selection_fits_narrow_panes_and_ortho_rays_stay_parallel() {
        let b = Aabb3::new(-Vec3::ONE, Vec3::ONE);
        for orthographic in [false, true] {
            let mut c = OrbitCamera {
                orthographic,
                ..OrbitCamera::default()
            };
            c.frame_in(b, 0.3);
            let vp = c.view_projection(0.3);
            for p in [b.min, b.max, Vec3::new(1., 1., -1.)] {
                let ndc = vp.project_point3(p);
                assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0);
            }
            if orthographic {
                let normal = (c.eye() - c.target).normalize();
                let a = vp.project_point3(Vec3::X);
                let b = vp.project_point3(Vec3::X + normal);
                assert!(a.truncate().distance(b.truncate()) < 1e-5);
            }
        }
    }

    #[test]
    fn camera2d_roundtrip_and_zoom_anchor() {
        let mut c = Camera2d {
            center: DVec2::new(0.3, -0.1),
            pixels_per_metre: 800.0,
        };
        let size = DVec2::new(640.0, 480.0);
        let s = DVec2::new(100.0, 50.0);
        let w = c.screen_to_world(s, size);
        assert!((c.world_to_screen(w, size) - s).length() < 1e-9);
        c.zoom_at(2.5, s, size);
        assert!((c.screen_to_world(s, size) - w).length() < 1e-12);
    }

    #[test]
    fn camera2d_clip_matrix_matches_screen_mapping() {
        let c = Camera2d {
            center: DVec2::new(0.2, 0.1),
            pixels_per_metre: 500.0,
        };
        let size = DVec2::new(800.0, 600.0);
        let w = DVec2::new(0.5, -0.2);
        let s = c.world_to_screen(w, size);
        let clip = c.clip_from_world(size) * oxy_math::Vec4::new(w.x as f32, w.y as f32, 0.0, 1.0);
        let expected = DVec2::new(s.x / size.x * 2.0 - 1.0, 1.0 - s.y / size.y * 2.0);
        assert_relative_eq!(f64::from(clip.x), expected.x, epsilon = 1e-5);
        assert_relative_eq!(f64::from(clip.y), expected.y, epsilon = 1e-5);
    }
}
