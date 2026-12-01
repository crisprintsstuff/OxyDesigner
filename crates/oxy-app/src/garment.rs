//! The 3D garment: builds the cloth simulation from the document, steps it,
//! uploads the draped meshes to the viewport, and handles grabbing and
//! pinning cloth in the 3D view.
//!
//! The simulation runs on the UI thread, one 1/60 s step per frame, which
//! keeps a few thousand particles interactive. The dedicated sim thread of
//! `docs/ARCHITECTURE.md` §4.1 comes with P3.1.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use oxy_collision::TriangleBvh;
use oxy_doc::drape::{self, Drape};
use oxy_math::{Mat4, Vec3, Vec4};
use oxy_mesh::TriMesh;
use oxy_pattern::{Pattern, PieceId};
use oxy_render::{MeshHandle, OrbitCamera, Viewport3d};
use oxy_sim::SimSettings;

use crate::theme;

/// Tools that act in the 3D view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool3d {
    /// Drag cloth while the simulation runs (left-drag on empty space orbits).
    #[default]
    Grab,
    /// Click cloth to pin or unpin a particle.
    Pin,
}

impl Tool3d {
    pub fn label(self) -> &'static str {
        match self {
            Self::Grab => "Grab",
            Self::Pin => "Pin",
        }
    }
}

#[derive(Debug)]
pub struct Garment {
    drape: Option<Drape>,
    handles: Vec<MeshHandle>,
    /// Rebuild before the next frame.
    dirty: bool,
    /// Pieces whose drape must restart from their arrangement.
    reset_pieces: BTreeSet<PieceId>,
    /// Restart every piece from its arrangement.
    reset_all: bool,
    pub running: bool,
    pub settings: SimSettings,
    pub tool: Tool3d,
    pub visible: bool,
    body: Option<TriangleBvh>,
    /// Particle being dragged and its depth along the view ray.
    grab: Option<(u32, f32)>,
}

impl Default for Garment {
    fn default() -> Self {
        Self {
            drape: None,
            handles: Vec::new(),
            dirty: true,
            reset_pieces: BTreeSet::new(),
            reset_all: true,
            running: false,
            settings: SimSettings::default(),
            tool: Tool3d::Grab,
            visible: true,
            body: None,
            grab: None,
        }
    }
}

/// A world-space ray through a point of the 3D view.
pub fn view_ray(camera: &OrbitCamera, rect: egui::Rect, pos: egui::Pos2) -> (Vec3, Vec3) {
    let aspect = rect.width() / rect.height().max(1.0);
    let inv = camera.view_projection(aspect).inverse();
    let ndc_x = (pos.x - rect.left()) / rect.width() * 2.0 - 1.0;
    let ndc_y = 1.0 - (pos.y - rect.top()) / rect.height() * 2.0;
    let unproject = |z: f32| {
        let p = inv * Vec4::new(ndc_x, ndc_y, z, 1.0);
        p.truncate() / p.w
    };
    let near = unproject(0.0);
    let far = unproject(1.0);
    (near, (far - near).normalize_or(Vec3::NEG_Z))
}

/// Screen position of a world point in the 3D view, if in front of the camera.
pub fn project(view_proj: Mat4, rect: egui::Rect, p: Vec3) -> Option<egui::Pos2> {
    let c = view_proj * p.extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    let n = c.truncate() / c.w;
    Some(egui::pos2(
        rect.left() + (n.x + 1.0) * 0.5 * rect.width(),
        rect.top() + (1.0 - n.y) * 0.5 * rect.height(),
    ))
}

impl Garment {
    /// New collision body (the avatar changed). The drape restarts.
    pub fn set_body(&mut self, mesh: &TriMesh) {
        self.body = Some(TriangleBvh::new(&mesh.positions, &mesh.triangles));
        self.reset();
    }

    /// The pattern changed: rebuild, restarting only the changed pieces.
    pub fn pattern_changed(&mut self, pieces: &BTreeSet<PieceId>) {
        self.dirty = true;
        self.reset_pieces.extend(pieces.iter().copied());
    }

    /// Throw away the drape and start again from the arrangement.
    pub fn reset(&mut self) {
        self.dirty = true;
        self.reset_all = true;
        self.grab = None;
    }

    /// Push edited settings into the running simulation.
    pub fn apply_settings(&mut self) {
        if let Some(d) = &mut self.drape {
            d.world.settings = self.settings;
        }
    }

    pub fn drape(&self) -> Option<&Drape> {
        self.drape.as_ref()
    }

    /// Rebuild if needed, step if running, and upload meshes. Returns a
    /// status message when something worth reporting happened.
    pub fn update(
        &mut self,
        pattern: &Pattern,
        viewport: &mut Viewport3d,
        device: &oxy_render::wgpu::Device,
        queue: &oxy_render::wgpu::Queue,
    ) -> Option<String> {
        let mut message = None;
        if self.dirty {
            message = self.rebuild(pattern, viewport, device);
        }
        let Some(d) = &mut self.drape else {
            return message;
        };
        if self.running {
            let stats = d.world.step(1.0 / 60.0);
            if stats.rolled_back {
                message = Some("Simulation became unstable; the last step was undone".into());
            }
        }
        for (i, handle) in self.handles.iter().enumerate() {
            let normals = d.world.patch_normals(d.pieces[i].patch);
            viewport.update_vertices(queue, *handle, d.piece_positions(i), &normals);
            viewport.set_visible(*handle, self.visible);
        }
        message
    }

    fn rebuild(
        &mut self,
        pattern: &Pattern,
        viewport: &mut Viewport3d,
        device: &oxy_render::wgpu::Device,
    ) -> Option<String> {
        let mut keep = if self.reset_all {
            BTreeMap::new()
        } else {
            self.drape.as_ref().map(Drape::snapshot).unwrap_or_default()
        };
        for p in &self.reset_pieces {
            keep.remove(p);
        }
        // Pins live in the simulation; keep them for pieces that keep their drape.
        let pins: Vec<(PieceId, u32)> = self
            .drape
            .as_ref()
            .map(|d| {
                (0..d.world.particle_count() as u32)
                    .filter(|&i| d.world.is_pinned(i))
                    .filter_map(|i| d.locate(i).map(|(pi, v)| (d.pieces[pi].piece, v)))
                    .filter(|(piece, _)| keep.contains_key(piece))
                    .collect()
            })
            .unwrap_or_default();
        let mut d = drape::build(pattern, self.settings, self.body.clone(), &keep);
        for (piece, v) in pins {
            if let Some(dp) = d.pieces.iter().find(|p| p.piece == piece) {
                let first = d.world.patches()[dp.patch].first_particle;
                d.world.set_pinned(first + v, true);
            }
        }
        for h in self.handles.drain(..) {
            viewport.remove_mesh(h);
        }
        for (i, dp) in d.pieces.iter().enumerate() {
            let triangles = d.world.patch_triangles(dp.patch);
            let positions = d.piece_positions(i).to_vec();
            let mut mesh = TriMesh {
                normals: vec![Vec3::Y; positions.len()],
                positions,
                triangles,
            };
            mesh.recompute_normals();
            let color = theme::render_rgba(dp.fabric.color, 1.0);
            self.handles.push(viewport.add_mesh(device, &mesh, color));
        }
        let message = (!d.skipped.is_empty()).then(|| {
            format!(
                "{} piece(s) could not be meshed for simulation: {}",
                d.skipped.len(),
                d.skipped[0].1
            )
        });
        self.drape = Some(d);
        self.dirty = false;
        self.reset_all = false;
        self.reset_pieces.clear();
        self.grab = None;
        message
    }

    /// Pick radius in metres for a cursor at `distance` from the camera.
    fn pick_radius(camera: &OrbitCamera, rect: egui::Rect, distance: f32) -> f32 {
        // About 8 screen points.
        let per_point = 2.0 * (camera.fov_y * 0.5).tan() * distance / rect.height().max(1.0);
        (per_point * 8.0).max(0.004)
    }

    fn pick(&self, camera: &OrbitCamera, rect: egui::Rect, pos: egui::Pos2) -> Option<(u32, f32)> {
        let d = self.drape.as_ref()?;
        let (origin, dir) = view_ray(camera, rect, pos);
        let radius = Self::pick_radius(camera, rect, camera.distance);
        let i = d.world.pick(origin, dir, radius)?;
        let depth = (d.world.positions()[i as usize] - origin).dot(dir);
        Some((i, depth))
    }

    /// Handle a pointer press/drag in the 3D view. Returns `true` if the
    /// garment used the input (so the camera should not orbit).
    pub fn pointer(
        &mut self,
        response: &egui::Response,
        camera: &OrbitCamera,
        rect: egui::Rect,
        press_origin: Option<egui::Pos2>,
    ) -> bool {
        let primary = response.dragged_by(egui::PointerButton::Primary);
        match self.tool {
            Tool3d::Grab => {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && self.running
                    && let Some(at) = press_origin
                {
                    self.grab = self.pick(camera, rect, at);
                }
                if let (Some((i, depth)), Some(pos)) = (self.grab, response.interact_pointer_pos())
                    && primary
                {
                    let (origin, dir) = view_ray(camera, rect, pos);
                    if let Some(d) = &mut self.drape {
                        d.world.set_drag(Some((i, origin + dir * depth)));
                    }
                }
                if (response.drag_stopped() || !self.running)
                    && self.grab.take().is_some()
                    && let Some(d) = &mut self.drape
                {
                    d.world.set_drag(None);
                }
                self.grab.is_some()
            }
            Tool3d::Pin => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && let Some((i, _)) = self.pick(camera, rect, pos)
                    && let Some(d) = &mut self.drape
                {
                    let pinned = d.world.is_pinned(i);
                    d.world.set_pinned(i, !pinned);
                    return true;
                }
                false
            }
        }
    }

    pub fn clear_pins(&mut self) {
        if let Some(d) = &mut self.drape {
            for i in 0..d.world.particle_count() as u32 {
                if d.world.is_pinned(i) {
                    d.world.set_pinned(i, false);
                }
            }
        }
    }

    /// Pins and the grabbed particle, drawn over the 3D view.
    pub fn overlay(&self, painter: &egui::Painter, camera: &OrbitCamera, rect: egui::Rect) {
        let Some(d) = &self.drape else {
            return;
        };
        let vp = camera.view_projection(rect.width() / rect.height().max(1.0));
        let x = d.world.positions();
        for i in 0..x.len() as u32 {
            if d.world.is_pinned(i)
                && let Some(s) = project(vp, rect, x[i as usize])
            {
                painter.circle(s, 3.5, theme::ACCENT, egui::Stroke::new(1.0, theme::CANVAS));
            }
        }
        if let Some((i, _)) = self.grab
            && let Some(s) = project(vp, rect, x[i as usize])
        {
            painter.circle_stroke(s, 7.0, egui::Stroke::new(1.5, theme::ACCENT));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_through_the_centre_points_at_the_target() {
        let cam = OrbitCamera::default();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(400.0, 300.0));
        let (origin, dir) = view_ray(&cam, rect, rect.center());
        let to_target = (cam.target - origin).normalize();
        assert!(dir.dot(to_target) > 0.9999, "{dir} vs {to_target}");
        // Projecting the target lands on the centre again.
        let vp = cam.view_projection(rect.width() / rect.height());
        let s = project(vp, rect, cam.target).unwrap();
        assert!((s - rect.center()).length() < 0.5);
    }

    #[test]
    fn garment_builds_from_the_sample_and_restarts_changed_pieces() {
        let doc = oxy_doc::sample::tank_top();
        let mut g = Garment::default();
        assert!(g.dirty);
        let first = doc.pattern().pieces().next().unwrap().0;
        g.pattern_changed(&[first].into_iter().collect());
        assert!(g.reset_pieces.contains(&first));
        g.reset();
        assert!(g.reset_all);
    }
}
