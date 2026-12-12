//! The 3D garment: builds the cloth simulation from the document, steps it,
//! uploads the draped meshes to the viewport, and handles grabbing and
//! pinning cloth in the 3D view.
//!
//! A worker owns the solver. The editor submits bounded batches and renders
//! the latest completed frame for the current pattern revision.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc;
use std::time::Instant;

use eframe::egui;
use oxy_collision::TriangleBvh;
use oxy_doc::drape::{self, Drape};
use oxy_io::obj_export::ExportPiece;
use oxy_math::{Mat4, Ray3, Vec2, Vec3, Vec4};
use oxy_mesh::TriMesh;
use oxy_pattern::{Pattern, PieceId};
use oxy_render::{MeshHandle, OrbitCamera, Viewport3d};
use oxy_sim::{SimSettings, StepStats};

use crate::theme;

mod placement;
pub(crate) mod seams;

const SIM_STEP: f64 = 1.0 / 60.0;
const MAX_STEPS: usize = 4;

/// Tools that act in the 3D view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool3d {
    /// Drag cloth while the simulation runs (left-drag on empty space orbits).
    #[default]
    Grab,
    /// Click cloth to pin or unpin a particle.
    Pin,
    /// Translate the visible selection along a world axis while paused.
    Move,
    /// Rotate the visible selection about a shared pivot while paused.
    Rotate,
}

impl Tool3d {
    pub fn label(self) -> &'static str {
        match self {
            Self::Grab => "Grab",
            Self::Pin => "Pin",
            Self::Move => "Move",
            Self::Rotate => "Rotate",
        }
    }
}

#[derive(Debug)]
pub struct Garment {
    placement: Option<placement::Drag>,
    previewed: bool,
    frame: Option<DrapeFrame>,
    export: Vec<ExportPiece>,
    worker: Worker,
    in_flight: bool,
    frame_revision: Option<u64>,
    revision: u64,
    last_tick: Instant,
    accumulated: f64,
    was_running: bool,
    drag: Option<(u32, Vec3)>,
    pins: Vec<PinEdit>,
    handles: Vec<MeshHandle>,
    /// The worker needs a new pattern snapshot.
    dirty: bool,
    /// Pieces whose drape must restart from their arrangement.
    reset_pieces: BTreeSet<PieceId>,
    /// Restart every piece from its arrangement.
    reset_all: bool,
    pub running: bool,
    pub settings: SimSettings,
    pub tool: Tool3d,
    pub visible: bool,
    pub face_colors: bool,
    pub avatar_alpha: f32,
    isolated: BTreeSet<PieceId>,
    body: Option<TriangleBvh>,
    /// Particle being dragged and its depth along the view ray.
    grab: Option<(u32, f32)>,
}

impl Default for Garment {
    fn default() -> Self {
        Self {
            frame: None,
            placement: None,
            previewed: false,
            export: Vec::new(),
            worker: Worker::start(),
            in_flight: false,
            frame_revision: None,
            revision: 0,
            last_tick: Instant::now(),
            accumulated: 0.0,
            was_running: false,
            drag: None,
            pins: Vec::new(),
            handles: Vec::new(),
            dirty: true,
            reset_pieces: BTreeSet::new(),
            reset_all: true,
            running: false,
            settings: SimSettings::default(),
            tool: Tool3d::Grab,
            visible: true,
            face_colors: false,
            avatar_alpha: 1.0,
            isolated: BTreeSet::new(),
            body: None,
            grab: None,
        }
    }
}

/// One bounded batch from the editor. The worker owns the solver world.
struct Work {
    revision: u64,
    rebuild: Option<Rebuild>,
    settings: SimSettings,
    steps: usize,
    drag: Option<(u32, Vec3)>,
    pins: Vec<PinEdit>,
}

struct Rebuild {
    pattern: Pattern,
    body: Option<TriangleBvh>,
    reset_all: bool,
    reset_pieces: BTreeSet<PieceId>,
}

#[derive(Debug)]
enum PinEdit {
    Toggle(u32),
    Clear,
}

#[derive(Debug)]
pub struct DrapeFrame {
    pub stats: StepStats,
    pub time: f32,
    pub seam_links: usize,
    pub sewing: bool,
    // Same order as the exported meshes, including when a panel was skipped.
    pieces: Vec<PieceId>,
    boundaries: std::sync::Arc<drape::BoundaryMap>,
    positions: Vec<Vec3>,
    pinned: Vec<u32>,
    meshes: Vec<(Vec<Vec3>, Vec<Vec3>)>,
}

impl DrapeFrame {
    pub fn particle_count(&self) -> usize {
        self.positions.len()
    }

    pub fn pinned_count(&self) -> usize {
        self.pinned.len()
    }
}

struct Completed {
    revision: u64,
    topology: Option<Vec<ExportPiece>>,
    frame: DrapeFrame,
    message: Option<String>,
}

#[derive(Debug)]
struct Worker {
    jobs: mpsc::Sender<Work>,
    results: mpsc::Receiver<Completed>,
}

impl Worker {
    fn start() -> Self {
        let (jobs, requests) = mpsc::channel();
        let (responses, results) = mpsc::channel();
        std::thread::spawn(move || {
            let mut drape = None;
            while let Ok(work) = requests.recv() {
                let result = simulate(&mut drape, work);
                if responses.send(result).is_err() {
                    break;
                }
            }
        });
        Self { jobs, results }
    }
}

fn simulate(drape: &mut Option<Drape>, work: Work) -> Completed {
    let mut message = None;
    let topology = work.rebuild.map(|job| {
        let mut keep = if job.reset_all {
            BTreeMap::new()
        } else {
            drape.as_ref().map(Drape::snapshot).unwrap_or_default()
        };
        for piece in &job.reset_pieces {
            keep.remove(piece);
        }
        let pins: Vec<_> = drape
            .iter()
            .flat_map(|d| {
                (0..d.world.particle_count() as u32)
                    .filter(|&i| d.world.is_pinned(i))
                    .filter_map(|i| d.locate(i).map(|(pi, v)| (d.pieces[pi].piece, v)))
            })
            .filter(|(piece, _)| keep.contains_key(piece))
            .collect();
        let mut next = drape::build(&job.pattern, work.settings, job.body, &keep);
        for (piece, vertex) in pins {
            if let Some(dp) = next.pieces.iter().find(|p| p.piece == piece) {
                let patch = next.world.patches()[dp.patch];
                if vertex < patch.particle_count {
                    next.world.set_pinned(patch.first_particle + vertex, true);
                }
            }
        }
        if let Some((_, error)) = next.skipped.first() {
            message = Some(format!(
                "{} piece(s) could not be meshed for simulation: {error}",
                next.skipped.len()
            ));
        }
        let topology = next.export_pieces(&job.pattern);
        *drape = Some(next);
        topology
    });

    let d = drape
        .as_mut()
        .expect("first simulation job builds the drape");
    d.world.settings = work.settings;
    d.world.set_drag(work.drag);
    for edit in work.pins {
        match edit {
            PinEdit::Toggle(i) => d.world.set_pinned(i, !d.world.is_pinned(i)),
            PinEdit::Clear => {
                for i in 0..d.world.particle_count() as u32 {
                    if d.world.is_pinned(i) {
                        d.world.set_pinned(i, false);
                    }
                }
            }
        }
    }
    for _ in 0..work.steps {
        if d.world.step(SIM_STEP as f32).rolled_back {
            message = Some("Simulation became unstable; the last step was undone".into());
            break;
        }
    }

    Completed {
        revision: work.revision,
        topology,
        frame: DrapeFrame {
            boundaries: d.boundaries.clone(),
            stats: d.world.last_stats(),
            time: d.world.time(),
            seam_links: d.world.seam_link_count(),
            sewing: d.world.is_sewing(),
            pieces: d.pieces.iter().map(|p| p.piece).collect(),
            positions: d.world.positions().to_vec(),
            pinned: (0..d.world.particle_count() as u32)
                .filter(|&i| d.world.is_pinned(i))
                .collect(),
            meshes: d
                .pieces
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    (
                        d.piece_positions(i).to_vec(),
                        d.world.patch_normals(p.patch),
                    )
                })
                .collect(),
        },
        message,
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
        self.invalidate();
        self.reset_pieces.extend(pieces.iter().copied());
    }

    fn invalidate(&mut self) {
        self.placement = None;
        self.revision += 1;
        self.dirty = true;
        self.grab = None;
        self.drag = None;
        self.pins.clear();
    }

    /// Throw away the drape and start again from the arrangement.
    pub fn reset(&mut self) {
        self.invalidate();
        self.reset_all = true;
        self.reset_pieces.clear();
        self.accumulated = 0.0;
    }

    pub fn replace_project(&mut self) {
        self.running = false;
        self.frame = None;
        self.frame_revision = None;
        self.export.clear();
        self.isolated.clear();
        self.reset();
    }

    pub fn drape(&self) -> Option<&DrapeFrame> {
        self.frame.as_ref()
    }

    pub fn is_rebuilding(&self) -> bool {
        self.dirty || (self.in_flight && self.frame_revision != Some(self.revision))
    }

    pub fn export_pieces(&self) -> Option<&[ExportPiece]> {
        (self.frame_revision == Some(self.revision) && !self.export.is_empty())
            .then_some(self.export.as_slice())
    }

    /// Apply the latest worker result, then submit at most one more batch.
    pub fn update(
        &mut self,
        pattern: &Pattern,
        viewport: &mut Viewport3d,
        device: &oxy_render::wgpu::Device,
        queue: &oxy_render::wgpu::Queue,
    ) -> Option<String> {
        let mut message = None;
        match self.worker.results.try_recv() {
            Ok(result) => {
                self.in_flight = false;
                if result.revision == self.revision {
                    message = self.apply_result(result, viewport, device, queue);
                }
            }
            Err(mpsc::TryRecvError::Disconnected) if self.in_flight => {
                self.in_flight = false;
                self.running = false;
                message = Some("Simulation worker stopped".into());
            }
            Err(_) => {}
        }

        for (index, &handle) in self.handles.iter().enumerate() {
            viewport.set_visible(
                handle,
                self.frame
                    .as_ref()
                    .is_some_and(|f| self.shown(f.pieces[index])),
            );
        }

        let now = Instant::now();
        if self.running && self.was_running {
            self.accumulated = (self.accumulated + (now - self.last_tick).as_secs_f64())
                .min(SIM_STEP * MAX_STEPS as f64);
        } else {
            self.accumulated = 0.0;
        }
        self.last_tick = now;
        self.was_running = self.running;
        let steps = (self.accumulated / SIM_STEP) as usize;

        if !self.in_flight && (self.dirty || steps > 0 || !self.pins.is_empty()) {
            let rebuild = self.dirty.then(|| Rebuild {
                pattern: pattern.clone(),
                body: self.body.clone(),
                reset_all: std::mem::take(&mut self.reset_all),
                reset_pieces: std::mem::take(&mut self.reset_pieces),
            });
            self.dirty = false;
            self.accumulated -= steps as f64 * SIM_STEP;
            let work = Work {
                revision: self.revision,
                rebuild,
                settings: self.settings,
                steps,
                drag: self.drag,
                pins: std::mem::take(&mut self.pins),
            };
            if self.worker.jobs.send(work).is_ok() {
                self.in_flight = true;
            } else {
                self.running = false;
                message = Some("Simulation worker stopped".into());
            }
        }
        message
    }

    fn apply_result(
        &mut self,
        mut result: Completed,
        viewport: &mut Viewport3d,
        device: &oxy_render::wgpu::Device,
        queue: &oxy_render::wgpu::Queue,
    ) -> Option<String> {
        if let Some(topology) = result.topology {
            for handle in self.handles.drain(..) {
                viewport.remove_mesh(handle);
            }
            for piece in &topology {
                let mesh = TriMesh {
                    positions: piece.positions.clone(),
                    normals: piece.normals.clone(),
                    triangles: piece.triangles.clone(),
                };
                let color = theme::render_rgba(piece.color, 1.0);
                self.handles.push(viewport.add_cloth(device, &mesh, color));
            }
            self.export = topology;
        }
        let meshes = std::mem::take(&mut result.frame.meshes);
        for ((handle, piece), (positions, normals)) in
            self.handles.iter().zip(&mut self.export).zip(meshes)
        {
            viewport.update_vertices(queue, *handle, &positions, &normals);
            piece.positions = positions;
            piece.normals = normals;
        }
        self.isolated.retain(|id| result.frame.pieces.contains(id));
        self.frame = Some(result.frame);
        self.frame_revision = Some(result.revision);
        result.message
    }

    pub fn is_isolated(&self) -> bool {
        !self.isolated.is_empty()
    }

    pub fn can_isolate(&self, pieces: &[PieceId]) -> bool {
        self.visible
            && self.frame_revision == Some(self.revision)
            && self
                .frame
                .as_ref()
                .is_some_and(|f| pieces.iter().any(|id| f.pieces.contains(id)))
    }

    pub fn toggle_isolation(&mut self, pieces: &[PieceId]) {
        if self.is_isolated() {
            self.isolated.clear();
        } else if self.can_isolate(pieces)
            && let Some(frame) = &self.frame
        {
            self.isolated.extend(
                pieces
                    .iter()
                    .copied()
                    .filter(|id| frame.pieces.contains(id)),
            );
        }
    }

    fn shown(&self, id: PieceId) -> bool {
        self.visible && (!self.is_isolated() || self.isolated.contains(&id))
    }

    // The worker appends patches in export order. Keep original particle indices.
    fn visible_ranges(&self) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
        let mut start = 0;
        self.frame
            .iter()
            .flat_map(|f| &f.pieces)
            .zip(&self.export)
            .filter_map(move |(&id, mesh)| {
                let range = start..start + mesh.positions.len();
                start = range.end;
                self.shown(id).then_some(range)
            })
    }

    pub fn selected_bounds(&self, pieces: &[PieceId]) -> oxy_math::Aabb3 {
        oxy_math::Aabb3::from_points(
            self.frame
                .iter()
                .flat_map(|f| &f.pieces)
                .zip(&self.export)
                .filter(|(id, _)| self.shown(**id) && pieces.contains(id))
                .flat_map(|(_, m)| m.positions.iter().copied()),
        )
    }

    /// Pick the nearest visible panel, triangle index and point in local pattern metres.
    fn panel_hit(&self, ray: &Ray3) -> Option<(PieceId, usize, Vec2)> {
        if !self.can_select() {
            return None;
        }
        let mut closest = f32::INFINITY;
        let mut hit = None;
        for (&id, mesh) in self
            .frame
            .as_ref()?
            .pieces
            .iter()
            .zip(self.export_pieces()?)
        {
            if !self.shown(id) {
                continue;
            }
            for (index, tri) in mesh.triangles.iter().enumerate() {
                let [a, b, c] = tri.map(|i| mesh.positions[i as usize]);
                if let Some((t, weights)) = ray.triangle_hit(a, b, c)
                    && t < closest
                {
                    closest = t;
                    let [u, v, w] = tri.map(|i| mesh.uvs[i as usize]);
                    hit = Some((id, index, u * weights.x + v * weights.y + w * weights.z));
                }
            }
        }
        if hit.is_some()
            && self.avatar_alpha >= 1.0
            && self
                .body
                .as_ref()
                .is_some_and(|body| body.occludes(ray, closest))
        {
            return None;
        }
        hit
    }

    /// A stale frame or an active pin tool must not even clear the selection.
    pub fn can_select(&self) -> bool {
        self.visible && self.tool != Tool3d::Pin && self.frame_revision == Some(self.revision)
    }

    pub fn panel_at(
        &self,
        camera: &OrbitCamera,
        rect: egui::Rect,
        pos: egui::Pos2,
    ) -> Option<PieceId> {
        let (origin, dir) = view_ray(camera, rect, pos);
        self.panel_hit(&Ray3 { origin, dir })
            .map(|(piece, _, _)| piece)
    }

    /// Override display colours only. Export and fabric assignments stay intact.
    pub fn highlight(&self, viewport: &mut Viewport3d, selection: &oxy_doc::Selection) {
        let Some(frame) = &self.frame else { return };
        for ((&id, &handle), mesh) in frame.pieces.iter().zip(&self.handles).zip(&self.export) {
            let color = if self.frame_revision == Some(self.revision)
                && selection.contains(oxy_doc::SelItem::Piece(id))
            {
                theme::render_of(theme::ACCENT)
            } else {
                theme::render_rgba(mesh.color, 1.0)
            };
            if self.face_colors {
                let front = if selection.contains(oxy_doc::SelItem::Piece(id)) {
                    color
                } else {
                    theme::render_of(theme::GOOD)
                };
                viewport.set_face_colors(handle, front, Some(theme::render_of(theme::WARN)));
            } else {
                viewport.set_face_colors(handle, color, None);
            }
        }
    }

    /// Pick radius in metres for a cursor at `distance` from the camera.
    fn pick_radius(camera: &OrbitCamera, rect: egui::Rect, distance: f32) -> f32 {
        // About 8 screen points.
        let per_point = 2.0 * (camera.fov_y * 0.5).tan() * distance / rect.height().max(1.0);
        (per_point * 8.0).max(0.004)
    }

    fn pick(&self, camera: &OrbitCamera, rect: egui::Rect, pos: egui::Pos2) -> Option<(u32, f32)> {
        if !self.visible || self.frame_revision != Some(self.revision) {
            return None;
        }
        let frame = self.frame.as_ref()?;
        let (origin, dir) = view_ray(camera, rect, pos);
        let radius = Self::pick_radius(camera, rect, camera.distance);
        self.visible_ranges()
            .flatten()
            .filter_map(|i| {
                let point = frame.positions[i];
                let offset = point - origin;
                let depth = offset.dot(dir);
                (depth > 0.0 && (offset - dir * depth).length() <= radius)
                    .then_some((i as u32, depth))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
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
            Tool3d::Move | Tool3d::Rotate => false,
            Tool3d::Grab => {
                if response.drag_started_by(egui::PointerButton::Primary)
                    && self.running
                    && !response.ctx.input(|i| i.modifiers.shift)
                    && let Some(at) = press_origin
                {
                    self.grab = self.pick(camera, rect, at);
                }
                if let (Some((i, depth)), Some(pos)) = (self.grab, response.interact_pointer_pos())
                    && primary
                {
                    let (origin, dir) = view_ray(camera, rect, pos);
                    self.drag = Some((i, origin + dir * depth));
                }
                if (response.drag_stopped() || !self.running) && self.grab.take().is_some() {
                    self.drag = None;
                }
                self.grab.is_some()
            }
            Tool3d::Pin => {
                if response.clicked()
                    && let Some(pos) = response.interact_pointer_pos()
                    && let Some((i, _)) = self.pick(camera, rect, pos)
                {
                    self.pins.push(PinEdit::Toggle(i));
                    return true;
                }
                false
            }
        }
    }

    pub fn clear_pins(&mut self) {
        self.pins.push(PinEdit::Clear);
    }

    /// Pins and the grabbed particle, drawn over the 3D view.
    pub fn overlay(&self, painter: &egui::Painter, camera: &OrbitCamera, rect: egui::Rect) {
        let Some(frame) = &self.frame else {
            return;
        };
        if self.placement.is_some() {
            return;
        }
        let vp = camera.view_projection(rect.width() / rect.height().max(1.0));
        let x = &frame.positions;
        for &i in &frame.pinned {
            if self.visible_ranges().any(|r| r.contains(&(i as usize)))
                && let Some(s) = project(vp, rect, x[i as usize])
            {
                painter.circle(s, 3.5, theme::ACCENT, egui::Stroke::new(1.0, theme::CANVAS));
            }
        }
        if let Some((i, _)) = self.grab
            && self.visible_ranges().any(|r| r.contains(&(i as usize)))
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
    fn project_switch_invalidates_the_old_worker_frame_and_export() {
        let shirt = oxy_doc::sample::t_shirt();
        let tank = oxy_doc::sample::tank_top();
        let mut garment = Garment::default();
        let mut drape = None;
        let rebuild = |doc: &oxy_doc::Document, revision, steps| Work {
            revision,
            rebuild: Some(Rebuild {
                pattern: doc.pattern().clone(),
                body: None,
                reset_all: true,
                reset_pieces: BTreeSet::new(),
            }),
            settings: SimSettings::default(),
            steps,
            drag: None,
            pins: Vec::new(),
        };

        let shirt_frame = simulate(&mut drape, rebuild(&shirt, garment.revision, 1));
        assert_eq!(shirt_frame.topology.as_ref().unwrap().len(), 4);
        assert!(shirt_frame.frame.time > 0.0);
        garment.frame = Some(shirt_frame.frame);
        garment.frame_revision = Some(shirt_frame.revision);
        garment.export = shirt_frame.topology.unwrap();
        garment.running = true;
        assert!(garment.export_pieces().is_some());

        garment.replace_project();
        assert!(garment.drape().is_none());
        assert!(garment.export_pieces().is_none());
        assert!(!garment.running);
        assert_ne!(shirt_frame.revision, garment.revision);

        let tank_frame = simulate(&mut drape, rebuild(&tank, garment.revision, 0));
        assert_eq!(tank_frame.topology.unwrap().len(), 2);
        assert_eq!(tank_frame.frame.time, 0.0);
        assert_eq!(tank_frame.frame.pinned_count(), 0);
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

#[cfg(test)]
mod baseline;
