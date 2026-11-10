//! Application state and UI layout.

use std::path::{Path, PathBuf};

use eframe::egui;
use oxy_doc::{DocEvent, Document, PatternCommand, SelItem};
use oxy_math::{DVec2, Transform2, Vec3};
use oxy_mesh::{TriMesh, primitives};
use oxy_pattern::Hit;
use oxy_render::{Camera2d, Canvas2d, MeshHandle, OrbitCamera, Shape2d, Viewport3d};

use crate::project_ui::{PendingAction, ProjectUi};
use crate::{sample, view_pane::ViewPane};

/// Linear-space colour for imported or placeholder avatars.
const AVATAR_COLOR: [f32; 4] = [0.62, 0.58, 0.55, 1.0];

/// GPU-side state, available once eframe has created the wgpu device.
struct Gpu {
    viewport: Viewport3d,
    canvas: Canvas2d,
    pane3d: ViewPane,
    pane2d: ViewPane,
}

/// What a primary-button drag on the 2D canvas is doing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CanvasDrag {
    Pan,
    Pieces(Vec<oxy_pattern::PieceId>),
    Vertices(Vec<oxy_pattern::VertexId>),
}

struct LoadedModel {
    name: String,
    handle: MeshHandle,
    vertices: usize,
    triangles: usize,
}

pub struct OxyApp {
    pub(crate) egui_ctx: egui::Context,
    pub(crate) files: ProjectUi,
    gpu: Gpu,
    camera3d: OrbitCamera,
    camera2d: Camera2d,
    model: Option<LoadedModel>,
    pub(crate) doc: Document,
    /// The canvas shapes need rebuilding from the document.
    pub(crate) canvas_dirty: bool,
    pub(crate) canvas_drag: Option<CanvasDrag>,
    /// Frame the 2D canvas on its first layout (its size is unknown before).
    pub(crate) frame_canvas_pending: bool,
    pub(crate) status: String,
    show_about: bool,
}

impl OxyApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_path: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        let rs = cc
            .wgpu_render_state
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("the wgpu renderer is not available"))?;
        let info = rs.adapter.get_info();
        tracing::info!(adapter = %info.name, backend = ?info.backend, "GPU initialised");

        let mut app = Self {
            egui_ctx: cc.egui_ctx.clone(),
            files: ProjectUi::new(),
            gpu: Gpu {
                viewport: Viewport3d::new(&rs.device),
                canvas: Canvas2d::new(&rs.device),
                pane3d: ViewPane::new(rs),
                pane2d: ViewPane::new(rs),
            },
            camera3d: OrbitCamera::default(),
            camera2d: Camera2d::default(),
            model: None,
            doc: sample::sample_document(),
            canvas_dirty: true,
            canvas_drag: None,
            frame_canvas_pending: true,
            status: format!("GPU: {} ({:?})", info.name, info.backend),
            show_about: false,
        };
        app.set_model(
            rs,
            "Placeholder figure".into(),
            &primitives::placeholder_figure(),
        );
        if let Some(path) = initial_path {
            if path.extension().and_then(|e| e.to_str()) == Some(oxy_doc::project::EXTENSION) {
                app.open_project(&path);
            } else {
                app.load_mesh(rs, &path);
            }
        }
        Ok(app)
    }

    fn set_model(&mut self, rs: &egui_wgpu::RenderState, name: String, mesh: &TriMesh) {
        if let Some(old) = self.model.take() {
            self.gpu.viewport.remove_mesh(old.handle);
        }
        let handle = self.gpu.viewport.add_mesh(&rs.device, mesh, AVATAR_COLOR);
        self.model = Some(LoadedModel {
            name,
            handle,
            vertices: mesh.vertex_count(),
            triangles: mesh.triangle_count(),
        });
        self.camera3d.frame(self.gpu.viewport.bounds());
    }

    fn load_mesh(&mut self, rs: &egui_wgpu::RenderState, path: &Path) {
        match oxy_io::import_mesh(path) {
            Ok(mut mesh) => {
                // Many assets are authored in centimetres; a body taller than
                // 10 m is almost certainly not in metres.
                if mesh.bounds().size().max_element() > 10.0 {
                    mesh.scale_translate(0.01, Vec3::ZERO);
                    tracing::info!("scaled {} from centimetres to metres", path.display());
                }
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                self.status = format!("Loaded {name}");
                self.set_model(rs, name, &mesh);
            }
            Err(e) => {
                tracing::error!("failed to import {}: {e}", path.display());
                self.status = format!("Import failed: {e}");
            }
        }
    }

    fn open_dialog(&mut self, rs: &egui_wgpu::RenderState) {
        let picked = rfd::FileDialog::new()
            .set_title("Import mesh")
            .add_filter("Meshes (OBJ, glTF)", oxy_io::MESH_EXTENSIONS)
            .pick_file();
        if let Some(path) = picked {
            self.load_mesh(rs, &path);
        }
    }

    fn frame_canvas(&mut self) {
        let (w, h) = self.gpu.pane2d.target().size();
        let b = self.doc.pattern().bounds();
        if !b.is_empty() {
            self.camera2d
                .frame(b.min, b.max, DVec2::new(f64::from(w), f64::from(h)), 40.0);
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, rs: &egui_wgpu::RenderState) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui
                    .add(egui::Button::new("New project").shortcut_text("Ctrl+N"))
                    .clicked()
                {
                    ui.close();
                    self.request(PendingAction::New);
                }
                if ui
                    .add(egui::Button::new("Open project…").shortcut_text("Ctrl+O"))
                    .clicked()
                {
                    ui.close();
                    self.request(PendingAction::Open(None));
                }
                if ui
                    .add(egui::Button::new("Save").shortcut_text("Ctrl+S"))
                    .clicked()
                {
                    ui.close();
                    self.save();
                }
                if ui
                    .add(egui::Button::new("Save as…").shortcut_text("Ctrl+Shift+S"))
                    .clicked()
                {
                    ui.close();
                    self.save_as();
                }
                ui.separator();
                if ui.button("Import mesh…").clicked() {
                    ui.close();
                    self.open_dialog(rs);
                }
                if ui.button("Reset scene").clicked() {
                    ui.close();
                    self.set_model(
                        rs,
                        "Placeholder figure".into(),
                        &primitives::placeholder_figure(),
                    );
                    self.status = "Scene reset".into();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.close();
                    self.request(PendingAction::Quit);
                }
            });
            ui.menu_button("Edit", |ui| {
                let undo = self.doc.history().undo_label().map(|l| format!("Undo {l}"));
                if ui
                    .add_enabled(
                        undo.is_some(),
                        egui::Button::new(undo.unwrap_or("Undo".into())).shortcut_text("Ctrl+Z"),
                    )
                    .clicked()
                {
                    ui.close();
                    self.doc.undo();
                }
                let redo = self.doc.history().redo_label().map(|l| format!("Redo {l}"));
                if ui
                    .add_enabled(
                        redo.is_some(),
                        egui::Button::new(redo.unwrap_or("Redo".into()))
                            .shortcut_text("Ctrl+Shift+Z"),
                    )
                    .clicked()
                {
                    ui.close();
                    self.doc.redo();
                }
                ui.separator();
                if ui.button("Add rectangle piece").clicked() {
                    ui.close();
                    self.add_piece(PatternCommand::CreateRectangle {
                        name: "Rectangle".into(),
                        size: DVec2::new(0.30, 0.20),
                        transform: Transform2::IDENTITY,
                    });
                }
                if ui.button("Add ellipse piece").clicked() {
                    ui.close();
                    self.add_piece(PatternCommand::CreateEllipse {
                        name: "Ellipse".into(),
                        radii: DVec2::new(0.15, 0.10),
                        transform: Transform2::IDENTITY,
                    });
                }
                let has_pieces = !self.doc.selection.pieces().is_empty();
                if ui
                    .add_enabled(
                        has_pieces,
                        egui::Button::new("Delete selected pieces").shortcut_text("Del"),
                    )
                    .clicked()
                {
                    ui.close();
                    self.delete_selected();
                }
            });
            ui.menu_button("View", |ui| {
                if ui.button("Frame all (F)").clicked() {
                    ui.close();
                    self.camera3d.frame(self.gpu.viewport.bounds());
                    self.frame_canvas();
                }
                ui.checkbox(&mut self.gpu.viewport.show_grid, "Ground grid");
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About OxyDesigner").clicked() {
                    ui.close();
                    self.show_about = true;
                }
            });
        });
    }

    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if let Some(m) = &self.model {
                ui.label(format!(
                    "{} — {} vertices, {} triangles",
                    m.name, m.vertices, m.triangles
                ));
                ui.separator();
            }
            let issues = oxy_pattern::lint::lint(self.doc.pattern()).len();
            ui.label(format!(
                "{} pieces, {} selected{}",
                self.doc.pattern().piece_count(),
                self.doc.selection.len(),
                if issues > 0 {
                    format!(", {issues} pattern warnings")
                } else {
                    String::new()
                }
            ));
            ui.separator();
            ui.label(&self.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let dt = ui.input(|i| i.stable_dt).max(1e-4);
                ui.label(format!("{:.0} fps", 1.0 / dt));
            });
        });
    }

    fn viewport_3d(&mut self, ui: &mut egui::Ui, rs: &egui_wgpu::RenderState) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();

        // Navigation: left-drag orbit, right/middle or Shift+left drag pan, scroll zoom.
        let shift = ui.input(|i| i.modifiers.shift);
        let delta = response.drag_delta() * ppp;
        let panning = response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
            || (shift && response.dragged_by(egui::PointerButton::Primary));
        if panning {
            self.camera3d.pan(delta.x, delta.y, rect.height() * ppp);
        } else if response.dragged_by(egui::PointerButton::Primary) {
            self.camera3d.orbit(-delta.x * 0.008, delta.y * 0.008);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera3d.zoom((-scroll * 0.002).exp());
            }
            if ui.input(|i| i.key_pressed(egui::Key::F)) {
                self.camera3d.frame(self.gpu.viewport.bounds());
            }
        }

        self.gpu.pane3d.fit(rs, rect, ppp);
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        self.gpu.viewport.render(
            &rs.queue,
            &mut encoder,
            self.gpu.pane3d.target(),
            &self.camera3d,
        );
        rs.queue.submit([encoder.finish()]);
        self.gpu.pane3d.paint(ui, rect);
        overlay_label(ui, rect, "3D");
    }

    fn canvas_2d(&mut self, ui: &mut egui::Ui, rs: &egui_wgpu::RenderState) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();
        self.gpu.pane2d.fit(rs, rect, ppp);
        if self.frame_canvas_pending && rect.width() > 1.0 {
            self.frame_canvas();
            self.frame_canvas_pending = false;
        }

        let (w, h) = self.gpu.pane2d.target().size();
        let view_size = DVec2::new(f64::from(w), f64::from(h));
        let to_screen = |pos: egui::Pos2| {
            let local = (pos - rect.min) * ppp;
            DVec2::new(f64::from(local.x), f64::from(local.y))
        };

        // Select tool: click selects; drag moves the piece or point under the
        // cursor, or pans on empty canvas. Right/middle drag always pans.
        let pick_radius = 6.0 * f64::from(ppp) / self.camera2d.pixels_per_metre;
        let hit_at = |app: &Self, pos: egui::Pos2| {
            let world = app.camera2d.screen_to_world(to_screen(pos), view_size);
            app.doc.pattern().hit_test(world, pick_radius)
        };
        let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            let item = hit_at(self, pos).map(|h| self.sel_item(h));
            match (item, additive) {
                (Some(i), true) => {
                    let mut s = self.doc.selection.clone();
                    s.toggle(i);
                    self.doc.select(s.iter());
                }
                (Some(i), false) => self.doc.select([i]),
                (None, false) => self.doc.select([]),
                (None, true) => {}
            }
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            self.canvas_drag = Some(match hit_at(self, pos).map(|h| self.sel_item(h)) {
                Some(SelItem::Vertex(v)) => {
                    if !self.doc.selection.contains(SelItem::Vertex(v)) {
                        self.doc.select([SelItem::Vertex(v)]);
                    }
                    CanvasDrag::Vertices(self.doc.selection.vertices())
                }
                Some(SelItem::Piece(p)) => {
                    if !self.doc.selection.contains(SelItem::Piece(p)) {
                        self.doc.select([SelItem::Piece(p)]);
                    }
                    CanvasDrag::Pieces(self.doc.selection.pieces())
                }
                _ => CanvasDrag::Pan,
            });
        }
        let d = response.drag_delta() * ppp;
        let d_screen = DVec2::new(f64::from(d.x), f64::from(d.y));
        let d_world = DVec2::new(d_screen.x, -d_screen.y) / self.camera2d.pixels_per_metre;
        if d != egui::Vec2::ZERO {
            let primary = response.dragged_by(egui::PointerButton::Primary);
            match (&self.canvas_drag, primary) {
                (Some(CanvasDrag::Pieces(ids)), true) => {
                    let _ = self
                        .doc
                        .execute(&PatternCommand::TranslatePieces(ids.clone(), d_world));
                }
                (Some(CanvasDrag::Vertices(ids)), true) => {
                    let _ = self
                        .doc
                        .execute(&PatternCommand::MoveVertices(ids.clone(), d_world));
                }
                _ => self.camera2d.pan(d_screen),
            }
        }
        if response.drag_stopped() {
            self.canvas_drag = None;
            self.doc.end_interaction();
        }

        if let Some(pos) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera2d
                    .zoom_at(f64::from((scroll * 0.002).exp()), to_screen(pos), view_size);
            }
            if ui.input(|i| i.key_pressed(egui::Key::F)) {
                self.frame_canvas();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace))
            {
                self.delete_selected();
            }
        }

        self.sync_canvas();
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        self.gpu.canvas.render(
            &rs.device,
            &rs.queue,
            &mut encoder,
            self.gpu.pane2d.target(),
            &self.camera2d,
        );
        rs.queue.submit([encoder.finish()]);
        self.gpu.pane2d.paint(ui, rect);
        overlay_label(ui, rect, "2D pattern");
    }
}

impl OxyApp {
    fn add_piece(&mut self, cmd: PatternCommand) {
        match self.doc.execute(&cmd) {
            Ok(changes) => self
                .doc
                .select(changes.pieces.into_iter().map(SelItem::Piece)),
            Err(e) => self.status = format!("Could not create piece: {e}"),
        }
    }

    fn delete_selected(&mut self) {
        let pieces = self.doc.selection.pieces();
        if !pieces.is_empty() {
            let _ = self.doc.execute(&PatternCommand::DeletePieces(pieces));
        }
    }

    /// Map a hit to the item a click selects: vertices select themselves;
    /// edges and interiors select the whole piece.
    fn sel_item(&self, hit: Hit) -> SelItem {
        let p = self.doc.pattern();
        match hit {
            Hit::Vertex(v) => SelItem::Vertex(v),
            Hit::Edge(e, _) => p
                .edge(e)
                .map_or(SelItem::Edge(e), |e| SelItem::Piece(e.piece)),
            Hit::Piece(id) => SelItem::Piece(id),
        }
    }

    /// Rebuild canvas shapes when the document or selection changed.
    fn sync_canvas(&mut self) {
        for event in self.doc.drain_events() {
            match event {
                DocEvent::PatternChanged(_) | DocEvent::SelectionChanged => {
                    self.canvas_dirty = true
                }
            }
        }
        if !self.canvas_dirty {
            return;
        }
        self.canvas_dirty = false;
        const PALETTE: [[f32; 3]; 6] = [
            [0.20, 0.36, 0.58],
            [0.22, 0.45, 0.40],
            [0.55, 0.38, 0.22],
            [0.45, 0.30, 0.55],
            [0.55, 0.25, 0.30],
            [0.35, 0.45, 0.20],
        ];
        let pattern = self.doc.pattern();
        let selection = &self.doc.selection;
        let mut shapes: Vec<Shape2d> = pattern
            .pieces()
            .enumerate()
            .map(|(i, (id, _))| {
                let [r, g, b] = PALETTE[i % PALETTE.len()];
                let selected = selection.contains(SelItem::Piece(id));
                Shape2d {
                    outline: pattern.outline_polygon(id, 2e-4),
                    fill: [r, g, b, if selected { 0.95 } else { 0.80 }],
                    stroke: if selected {
                        [1.0, 0.78, 0.25, 1.0]
                    } else {
                        [0.85, 0.87, 0.9, 1.0]
                    },
                    stroke_px: if selected { 2.5 } else { 1.5 },
                }
            })
            .collect();
        // Vertex handles for selected pieces and selected vertices: small squares.
        let s = 3.5 / self.camera2d.pixels_per_metre;
        for (vid, vx) in pattern.vertices() {
            let piece_selected = selection.contains(SelItem::Piece(vx.piece));
            let vertex_selected = selection.contains(SelItem::Vertex(vid));
            if !(piece_selected || vertex_selected) {
                continue;
            }
            let Some(c) = pattern.vertex_world(vid) else {
                continue;
            };
            let color = if vertex_selected {
                [1.0, 0.78, 0.25, 1.0]
            } else {
                [0.95, 0.95, 0.95, 1.0]
            };
            shapes.push(Shape2d {
                outline: vec![
                    c + DVec2::new(-s, -s),
                    c + DVec2::new(s, -s),
                    c + DVec2::new(s, s),
                    c + DVec2::new(-s, s),
                ],
                fill: color,
                stroke: [0.05, 0.05, 0.05, 1.0],
                stroke_px: 1.0,
            });
        }
        self.gpu.canvas.set_shapes(shapes);
    }
}

fn overlay_label(ui: &egui::Ui, rect: egui::Rect, text: &str) {
    ui.painter().text(
        rect.left_top() + egui::vec2(8.0, 6.0),
        egui::Align2::LEFT_TOP,
        text,
        egui::FontId::proportional(13.0),
        egui::Color32::from_gray(170),
    );
}

impl eframe::App for OxyApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let Some(rs) = frame.wgpu_render_state().cloned() else {
            return;
        };

        let dropped: Vec<PathBuf> = ui.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if let Some(path) = dropped.last() {
            if path.extension().and_then(|e| e.to_str()) == Some(oxy_doc::project::EXTENSION) {
                self.request(PendingAction::Open(Some(path.clone())));
            } else {
                self.load_mesh(&rs, path);
            }
        }
        self.project_ui(&ui.ctx().clone());

        let (undo, redo) = ui.input_mut(|i| {
            let redo = i.consume_key(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::Z,
            ) || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y);
            let undo = i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z);
            (undo, redo)
        });
        if undo {
            self.doc.undo();
        }
        if redo {
            self.doc.redo();
        }

        egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui, &rs));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::right("canvas2d")
            .resizable(true)
            .default_size(ui.available_width() * 0.45)
            .size_range(200.0..=f32::INFINITY)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.canvas_2d(ui, &rs));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| self.viewport_3d(ui, &rs));

        if self.show_about {
            egui::Window::new("About OxyDesigner")
                .collapsible(false)
                .resizable(false)
                .open(&mut self.show_about)
                .show(ui.ctx(), |ui| {
                    ui.label(format!("OxyDesigner {}", env!("CARGO_PKG_VERSION")));
                    ui.label("Open, clean-room 3D garment design in Rust.");
                    ui.label("Licensed under MIT OR Apache-2.0.");
                });
        }

        // Views are re-rendered every frame; keep animating while the user interacts.
        ui.ctx().request_repaint();
    }
}
