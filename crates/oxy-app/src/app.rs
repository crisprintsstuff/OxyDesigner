//! Application state and the workspace shell.
//!
//! Layout (the Oxy family layout shared with OxyCharacter, ADR-0007): brand
//! and menu bar, workspace tabs with quick actions, a contextual tool-options
//! bar, the tool rail on the left, the 3D view and the 2D pattern canvas side
//! by side, the inspector cards on the right and a status bar.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Margin, RichText};
use oxy_doc::{DocEvent, Document, PatternCommand, SelItem};
use oxy_math::{DVec2, Transform2};
use oxy_mesh::{TriMesh, primitives};
use oxy_pattern::Hit;
use oxy_render::{Camera2d, Canvas2d, MeshHandle, OrbitCamera, Shape2d, Viewport3d};

use crate::canvas_tools::{SewMode, ToolKind, ToolState, View};
use crate::garment::{Garment, Tool3d};
use crate::project_ui::{NEW, OPEN, PendingAction, ProjectUi, SAVE, SAVE_AS};
use crate::theme::{self, ACCENT, BAR, TEXT, TEXT_DIM, TOOL_BAR};
use crate::view_pane::{RenderState, ViewPane};

const UNDO: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Z);
const REDO: egui::KeyboardShortcut = egui::KeyboardShortcut::new(
    egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT),
    egui::Key::Z,
);
const REDO_ALTERNATE: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Y);

/// Display colour of imported or placeholder avatars (a warm grey).
const AVATAR_COLOR: [f32; 4] = [0.62, 0.60, 0.58, 1.0];

/// The workspaces along the top, each with its own inspector and options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Workspace {
    #[default]
    Pattern,
    Sewing,
    Fabric,
    Simulate,
}

impl Workspace {
    pub const ALL: [Workspace; 4] = [
        Workspace::Pattern,
        Workspace::Sewing,
        Workspace::Fabric,
        Workspace::Simulate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Pattern => "Pattern",
            Self::Sewing => "Sewing",
            Self::Fabric => "Fabric",
            Self::Simulate => "Simulate",
        }
    }

    fn icon(self) -> theme::Icon {
        match self {
            Self::Pattern => theme::Icon::Pattern,
            Self::Sewing => theme::Icon::Sew,
            Self::Fabric => theme::Icon::Fabric,
            Self::Simulate => theme::Icon::Avatar,
        }
    }
}

/// GPU-side state, available once eframe has created the wgpu device.
struct Gpu {
    viewport: Viewport3d,
    canvas: Canvas2d,
    pane3d: ViewPane,
    pane2d: ViewPane,
}

struct LoadedModel {
    avatar: Option<std::sync::Arc<oxy_pattern::Avatar>>,
    name: String,
    handle: MeshHandle,
    vertices: usize,
    triangles: usize,
    /// Body parts and measurements; `None` for props.
    body: Option<oxy_avatar::Body>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Layout {
    #[default]
    Split,
    Three,
    Two,
}

pub struct OxyApp {
    layout: Layout,
    pub(crate) egui_ctx: egui::Context,
    pub(crate) files: ProjectUi,
    gpu: Gpu,
    pub(crate) camera3d: OrbitCamera,
    pub(crate) camera2d: Camera2d,
    model: Option<LoadedModel>,
    pub(crate) doc: Document,
    /// The canvas shapes need rebuilding from the document.
    pub(crate) canvas_dirty: bool,
    pub(crate) tools: ToolState,
    pub(crate) mesh_preview: crate::mesh_preview::MeshPreview,
    pub(crate) garment: Garment,
    pub(crate) joints: crate::joints::JointEditor,
    pub(crate) workspace: Workspace,
    /// Fabric highlighted in the fabric library.
    pub(crate) fabric_selected: String,
    /// Piece name being edited in the inspector.
    pub(crate) rename: Option<(oxy_pattern::PieceId, String)>,
    /// Frame the 2D canvas on its first layout (its size is unknown before).
    pub(crate) frame_canvas_pending: bool,
    pub(crate) status: String,
    show_about: bool,
    show_help: bool,
    script: crate::Script,
    frames: u32,
}

/// What the user should know about an imported avatar.
fn import_status(name: &str, p: &oxy_avatar::import::Prepared) -> String {
    let height = p.mesh.bounds().size().y;
    let mut parts = vec![format!("Loaded {name}"), format!("{height:.2} m tall")];
    parts.extend(p.corrections.notes());
    if p.landmarks.is_none() {
        parts.push("no body found, pieces not moved".into());
    } else if !(0.5..=2.6).contains(&height) {
        parts.push("check its size".into());
    }
    parts.join(" · ")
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
        Self::from_renderer(&cc.egui_ctx, &RenderState::from(rs.clone()), initial_path)
    }

    pub(crate) fn from_renderer(
        ctx: &egui::Context,
        rs: &RenderState,
        initial_path: Option<PathBuf>,
    ) -> anyhow::Result<Self> {
        let info = rs.adapter.get_info();
        tracing::info!(adapter = %info.name, backend = ?info.backend, "GPU initialised");
        theme::install(ctx);

        let mut viewport = Viewport3d::new(&rs.device);
        viewport.clear_color = theme::render_rgba(theme::VIEWPORT_BG_SRGB, 1.0);
        let mut canvas = Canvas2d::new(&rs.device);
        canvas.background = theme::render_rgba(theme::CANVAS_BG_SRGB, 1.0);
        canvas.grid_minor = theme::render_rgba([0.13, 0.16, 0.20], 1.0);
        canvas.grid_major = theme::render_rgba([0.19, 0.23, 0.29], 1.0);

        let mut app = Self {
            layout: Layout::Split,
            egui_ctx: ctx.clone(),
            files: ProjectUi::new(rs.native.is_none()),
            gpu: Gpu {
                viewport,
                canvas,
                pane3d: ViewPane::new(rs),
                pane2d: ViewPane::new(rs),
            },
            camera3d: OrbitCamera::default(),
            camera2d: Camera2d::default(),
            model: None,
            doc: oxy_doc::sample::t_shirt(),
            canvas_dirty: true,
            tools: ToolState::default(),
            mesh_preview: Default::default(),
            garment: Garment::default(),
            joints: Default::default(),
            workspace: Workspace::Pattern,
            fabric_selected: oxy_material::DEFAULT_FABRIC.into(),
            rename: None,
            frame_canvas_pending: true,
            status: format!("GPU: {} ({:?})", info.name, info.backend),
            show_about: false,
            show_help: false,
            script: crate::Script::default(),
            frames: 0,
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
                app.load_mesh(&path);
            }
        }
        Ok(app)
    }

    /// Apply scripted options (screenshots and headless checks).
    pub fn set_script(&mut self, script: crate::Script) {
        // A different starter garment (only before the user has edited anything).
        if let Some(doc) = script
            .sample
            .as_deref()
            .and_then(oxy_doc::sample::by_name)
            .filter(|_| !self.doc.history().can_undo())
        {
            self.replace_document(doc);
        }
        if let Some(w) = script.workspace {
            self.set_workspace(w);
        }
        if script.simulate {
            self.garment.running = true;
        }
        let first = self.doc.pattern().pieces().next().map(|(id, _)| id);
        if script.select_first
            && let Some(id) = first
        {
            self.doc.select([SelItem::Piece(id)]);
        }
        if let Some(name) = &script.select {
            let found = self
                .doc
                .pattern()
                .pieces()
                .find(|(_, p)| &p.name == name)
                .map(|(id, _)| id);
            match found {
                Some(id) => self.doc.select([SelItem::Piece(id)]),
                None => tracing::warn!("--select: no piece called {name}"),
            }
        }
        if script.select_seam {
            self.tools.selected_seam = self.doc.pattern().seams().next().map(|s| s.0);
        }
        if script.mesh_preview {
            self.mesh_preview.enabled = true;
        }
        self.script = script;
    }

    /// Take the scripted screenshot after the requested number of frames,
    /// save it, then quit.
    fn scripted_screenshot(&mut self, ctx: &egui::Context) {
        if self.script.screenshot.is_none() {
            return;
        }
        self.frames += 1;
        if self.frames < self.script.frames.max(1) || self.garment.drape().is_none() {
            return;
        }
        let path = self
            .script
            .screenshot
            .take()
            .expect("screenshot was requested");
        // Nobody is there to answer "save changes?".
        self.files.allow_close = true;
        let ctx2 = ctx.clone();
        ctx.request_screenshot(move |image| {
            match save_png(&path, &image) {
                Ok(()) => tracing::info!("screenshot saved to {}", path.display()),
                Err(e) => tracing::error!("could not save {}: {e}", path.display()),
            }
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx2.request_repaint();
        });
    }

    fn set_model(&mut self, rs: &RenderState, name: String, mesh: &TriMesh) {
        if let Some(old) = self.model.take() {
            self.gpu.viewport.remove_mesh(old.handle);
        }
        let handle = self.gpu.viewport.add_mesh(&rs.device, mesh, AVATAR_COLOR);
        self.model = Some(LoadedModel {
            avatar: self.doc.pattern().scene().avatar.clone(),
            body: oxy_doc::fitting::body_of(self.doc.pattern().scene().avatar.as_deref()),
            name,
            handle,
            vertices: mesh.vertex_count(),
            triangles: mesh.triangle_count(),
        });
        self.garment.set_body(mesh);
        self.joints = Default::default();
        if !self.can_edit_joints() && self.garment.tool == Tool3d::Joints {
            self.garment.tool = Tool3d::Grab;
        }
        self.camera3d.frame(self.gpu.viewport.bounds());
    }

    fn sync_avatar(&mut self, rs: &RenderState) {
        let avatar = &self.doc.pattern().scene().avatar;
        if let (Some(model), Some(new)) = (&mut self.model, avatar)
            && let Some(old) = &model.avatar
            && !std::sync::Arc::ptr_eq(old, new)
            && old.name == new.name
            && old.same_surface(new)
        {
            // Only the joints moved: keep the view, the drape and the mesh.
            model.body = oxy_doc::fitting::body_of(Some(new));
            model.avatar = Some(new.clone());
            self.joints.cancel();
            return;
        }
        if self
            .model
            .as_ref()
            .is_some_and(|m| match (&m.avatar, avatar) {
                (None, None) => true,
                (Some(old), Some(new)) => std::sync::Arc::ptr_eq(old, new),
                _ => false,
            })
        {
            return;
        }
        if let Some(a) = avatar {
            match TriMesh::from_positions(a.positions.to_vec(), a.triangles.to_vec()) {
                Ok(mesh) => self.set_model(rs, a.name.clone(), &mesh),
                Err(err) => self.status = format!("Invalid avatar: {err}"),
            }
        } else {
            self.set_model(
                rs,
                "Placeholder figure".into(),
                &primitives::placeholder_figure(),
            );
        }
    }

    fn load_mesh(&mut self, path: &Path) {
        match oxy_io::import_avatar(path) {
            Ok(imported) => {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                self.status = import_status(&name, &imported);
                tracing::info!("{}", self.status);
                self.run(PatternCommand::FitAvatar(Some(std::sync::Arc::new(
                    oxy_pattern::Avatar {
                        name,
                        positions: imported.mesh.positions.into(),
                        triangles: imported.mesh.triangles.into(),
                        landmarks: imported.landmarks,
                    },
                ))));
            }
            Err(e) => {
                tracing::error!("failed to import {}: {e}", path.display());
                self.status = format!("Import failed: {e}");
            }
        }
    }

    /// The avatar's parts and measurements, unless it is a prop.
    pub(crate) fn body(&self) -> Option<&oxy_avatar::Body> {
        self.model.as_ref()?.body.as_ref()
    }

    fn open_dialog(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Import avatar mesh")
            .add_filter("Meshes (OBJ, glTF)", oxy_io::MESH_EXTENSIONS)
            .pick_file();
        if let Some(path) = picked {
            self.load_mesh(&path);
        }
    }

    /// Export the current drape as glTF or OBJ + MTL (File menu).
    fn export_garment(&mut self) {
        let Some(pieces) = self.garment.export_pieces() else {
            return;
        };
        let stem = self.doc.title();
        let picked = rfd::FileDialog::new()
            .set_title("Export garment")
            .add_filter("glTF binary", &["glb"])
            .add_filter("Wavefront OBJ", &["obj"])
            .set_file_name(format!("{stem}.glb"))
            .save_file();
        let Some(mut path) = picked else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("glb");
        }
        self.status = match oxy_io::export_garment(&path, pieces) {
            Ok(()) => format!("Exported {} pieces to {}", pieces.len(), path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    fn frame_canvas(&mut self) {
        let (w, h) = self.gpu.pane2d.target().size();
        let b = self.doc.pattern().bounds();
        if !b.is_empty() {
            self.camera2d
                .frame(b.min, b.max, DVec2::new(f64::from(w), f64::from(h)), 40.0);
        }
    }

    fn frame_all(&mut self) {
        if self.layout != Layout::Two {
            self.camera3d.frame_in(
                self.gpu.viewport.bounds(),
                self.gpu.pane3d.target().aspect(),
            );
        }
        if self.layout != Layout::Three {
            self.frame_canvas();
        }
    }

    fn frame_selection(&mut self) {
        let pieces = self.doc.selection.pieces();
        if self.layout != Layout::Two {
            self.camera3d.frame_in(
                self.garment.selected_bounds(&pieces),
                self.gpu.pane3d.target().aspect(),
            );
        }
        if self.layout != Layout::Three {
            let b = pieces
                .iter()
                .map(|&id| self.doc.pattern().piece_bounds(id))
                .fold(oxy_math::Aabb2::EMPTY, oxy_math::Aabb2::union);
            let (w, h) = self.gpu.pane2d.target().size();
            if !b.is_empty() {
                self.camera2d
                    .frame(b.min, b.max, DVec2::new(w as f64, h as f64), 40.);
            }
        }
    }

    fn layouts(&mut self, ui: &mut egui::Ui) {
        for (layout, label) in [
            (Layout::Split, "Split"),
            (Layout::Three, "3D"),
            (Layout::Two, "2D"),
        ] {
            if theme::chip(ui, label, self.layout == layout, true).clicked() {
                self.layout = layout;
            }
        }
    }

    fn isolate_button(&mut self, ui: &mut egui::Ui) {
        let active = self.garment.is_isolated();
        let pieces = self.doc.selection.pieces();
        if theme::chip(
            ui,
            if active { "Restore all" } else { "Isolate" },
            active,
            active || self.garment.can_isolate(&pieces),
        )
        .on_hover_text("Show only selected panels in 3D without changing the simulation (I)")
        .clicked()
        {
            self.garment.toggle_isolation(&pieces);
        }
    }

    // ------------------------------------------------------------------ bars

    fn top_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("menu")
            .show_separator_line(false)
            .frame(theme::bar_frame(BAR))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(29.0);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                    theme::brand_mark(ui.painter(), rect);
                    ui.label(RichText::new("OxyDesigner").strong().size(14.0).color(TEXT));
                    if self.doc.is_dirty() {
                        let (dot, resp) =
                            ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, ACCENT);
                        resp.on_hover_text("Unsaved changes");
                    }
                    ui.separator();
                    egui::MenuBar::new().ui(ui, |ui| self.menus(ui));
                });
                theme::hairline(ui);
            });
    }

    fn workspace_bar(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("workspaces")
            .show_separator_line(false)
            .frame(theme::bar_frame(BAR))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let title = self.doc.title();
                    let reserved = theme::WORKSPACE_TAB_WIDTH * Workspace::ALL.len() as f32 + 156.0;
                    let title_width = (ui.available_width() - reserved).clamp(44.0, 180.0);
                    ui.add_sized(
                        [title_width, 30.0],
                        egui::Label::new(RichText::new(&title).size(12.0).color(TEXT)).truncate(),
                    )
                    .on_hover_text(title);
                    ui.separator();
                    for w in Workspace::ALL {
                        if theme::workspace_tab(ui, w.label(), w.icon(), self.workspace == w)
                            .clicked()
                        {
                            self.set_workspace(w);
                        }
                    }
                    if ui.available_width() > 430.0 {
                        ui.separator();
                        self.layouts(ui);
                        ui.separator();
                        self.isolate_button(ui);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.trailing_tools(ui);
                    });
                });
                theme::hairline(ui);
            });
    }

    pub(crate) fn set_workspace(&mut self, w: Workspace) {
        self.workspace = w;
        if w != Workspace::Simulate {
            self.garment.tool = Tool3d::Grab;
        }
        self.joints.cancel();
        match w {
            Workspace::Sewing => self.tools.set_kind(ToolKind::Sew),
            _ if self.tools.kind == ToolKind::Sew => self.tools.set_kind(ToolKind::Select),
            _ => {}
        }
    }

    fn trailing_tools(&mut self, ui: &mut egui::Ui) {
        let running = self.garment.running;
        let (icon, tip) = if running {
            (theme::Icon::Pause, "Pause the simulation (Space)")
        } else {
            (theme::Icon::Play, "Simulate (Space)")
        };
        if theme::icon_button(ui, icon, tip, running, true).clicked() {
            self.garment.running = !running;
        }
        if theme::icon_button(
            ui,
            theme::Icon::Reset,
            "Reset the drape to the arrangement",
            false,
            true,
        )
        .clicked()
        {
            self.garment.reset();
        }
        let redo = self.doc.history().redo_label().map(|l| format!("Redo {l}"));
        if theme::icon_button(
            ui,
            theme::Icon::Redo,
            redo.clone().unwrap_or_else(|| "Redo".into()),
            false,
            redo.is_some(),
        )
        .clicked()
        {
            self.doc.redo();
        }
        let undo = self.doc.history().undo_label().map(|l| format!("Undo {l}"));
        if theme::icon_button(
            ui,
            theme::Icon::Undo,
            undo.clone().unwrap_or_else(|| "Undo".into()),
            false,
            undo.is_some(),
        )
        .clicked()
        {
            self.doc.undo();
        }
    }

    fn tool_options(&mut self, root: &mut egui::Ui) {
        egui::Panel::top("tool-options")
            .show_separator_line(false)
            .frame(theme::bar_frame(TOOL_BAR))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(24.0);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    match self.workspace {
                        Workspace::Pattern | Workspace::Sewing | Workspace::Fabric => {
                            if self.workspace == Workspace::Sewing {
                                for (label, mode) in [("Inspect", SewMode::Inspect), ("Sew", SewMode::Whole), ("Partial", SewMode::Partial)] {
                                    let on = self.tools.kind == ToolKind::Sew
                                        && self.tools.sew_mode == mode;
                                    if theme::chip(ui, label, on, true).clicked() {
                                        self.tools.set_kind(ToolKind::Sew);
                                        self.tools.sew_mode = mode;
                                    }
                                }
                                let on = self.tools.kind == ToolKind::Notch;
                                if theme::chip(ui, "Notch", on, true)
                                    .on_hover_text("Mark points that must meet (N)")
                                    .clicked()
                                {
                                    self.tools.set_kind(ToolKind::Notch);
                                }
                            } else {
                                ui.label(RichText::new(self.tools.kind.label()).strong().color(TEXT));
                            }
                            if theme::chip(ui, "Grid snap", self.tools.grid_snap, true)
                                .on_hover_text("Snap to the grid (hold Alt to disable all snapping)")
                                .clicked()
                            {
                                self.tools.grid_snap = !self.tools.grid_snap;
                            }
                            ui.add_enabled(
                                self.tools.grid_snap,
                                egui::DragValue::new(&mut self.tools.grid_mm)
                                    .range(0.5..=500.0)
                                    .suffix(" mm")
                                    .speed(0.5),
                            );
                            if theme::chip(ui, "Sim mesh", self.mesh_preview.enabled, true)
                                .on_hover_text("Show each piece's simulation mesh")
                                .clicked()
                            {
                                self.mesh_preview.enabled = !self.mesh_preview.enabled;
                            }
                            ui.separator();
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if self.tools.sew_mode == SewMode::Partial {
                                        self.tools.partial_hint()
                                    } else if self.tools.sew_mode == SewMode::Inspect {
                                        "Select a seam · drag either endpoint along its edge in 2D or 3D · Esc cancels"
                                    } else {
                                        self.tools.kind.hint()
                                    }).size(11.5).color(TEXT_DIM),
                                )
                                .truncate(),
                            );
                        }
                        Workspace::Simulate => {
                            for t in [Tool3d::Grab, Tool3d::Pin, Tool3d::Move, Tool3d::Rotate] {
                                let enabled = !self.garment.running || matches!(t, Tool3d::Grab | Tool3d::Pin);
                                if theme::chip(ui, t.label(), self.garment.tool == t, enabled).clicked() {
                                    self.garment.tool = t;
                                }
                            }
                            let editable = self.can_edit_joints();
                            let on = self.garment.tool == Tool3d::Joints;
                            let chip = theme::chip(ui, "Joints", on, editable && !self.garment.running);
                            if chip
                                .on_hover_text(if editable {
                                    "Move the avatar's joints"
                                } else {
                                    "Import an avatar to move its joints"
                                })
                                .clicked()
                            {
                                self.garment.tool = Tool3d::Joints;
                            }
                            ui.separator();
                            let hint = match self.garment.tool {
                                Tool3d::Grab => {
                                    "Click to select · drag cloth while playing · drag empty space to orbit"
                                }
                                Tool3d::Move | Tool3d::Rotate => "Drag an axis to place · Esc cancels · placement resets the edited drape and pins",
                                Tool3d::Pin => "Click cloth in 3D to pin or unpin it",
                                Tool3d::Joints => "Drag a joint into the middle of the limb · Esc cancels · pieces follow the body",
                            };
                            ui.add(
                                egui::Label::new(RichText::new(hint).size(11.5).color(TEXT_DIM))
                                    .truncate(),
                            );
                        }
                    }
                });
                theme::hairline(ui);
            });
    }

    fn rail(&mut self, root: &mut egui::Ui) {
        egui::Panel::left("rail")
            .exact_size(theme::RAIL_WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::RAIL)
                    .inner_margin(Margin::symmetric(0, 8)),
            )
            .show(root, |ui| {
                // Short windows scroll; the bar would cover the icons.
                egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            for t in ToolKind::ALL {
                                let tip = format!("{} ({:?})", t.label(), t.key());
                                if theme::icon_button(ui, t.icon(), tip, self.tools.kind == t, true)
                                    .clicked()
                                {
                                    self.tools.set_kind(t);
                                    if t == ToolKind::Sew {
                                        self.set_workspace(Workspace::Sewing);
                                    }
                                }
                            }
                            ui.add_space(6.0);
                            for (t, icon, tip) in [
                                (Tool3d::Grab, theme::Icon::Grab, "Grab cloth in 3D"),
                                (Tool3d::Pin, theme::Icon::Pin, "Pin cloth in 3D"),
                            ] {
                                let on =
                                    self.workspace == Workspace::Simulate && self.garment.tool == t;
                                if theme::icon_button(ui, icon, tip, on, true).clicked() {
                                    self.garment.tool = t;
                                    self.workspace = Workspace::Simulate;
                                }
                            }
                            ui.add_space(6.0);
                            if theme::icon_button(
                                ui,
                                theme::Icon::Frame,
                                "Frame all (F)",
                                false,
                                true,
                            )
                            .clicked()
                            {
                                self.frame_all();
                            }
                            if theme::icon_button(
                                ui,
                                theme::Icon::Mesh,
                                "Show the simulation mesh",
                                self.mesh_preview.enabled,
                                true,
                            )
                            .clicked()
                            {
                                self.mesh_preview.enabled = !self.mesh_preview.enabled;
                            }
                        });
                    });
            });
    }

    fn menus(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui
                .add(egui::Button::new("New project").shortcut_text(ui.ctx().format_shortcut(&NEW)))
                .clicked()
            {
                ui.close();
                self.request(PendingAction::New);
            }
            if ui
                .add(
                    egui::Button::new("Open project…")
                        .shortcut_text(ui.ctx().format_shortcut(&OPEN)),
                )
                .clicked()
            {
                ui.close();
                self.request(PendingAction::Open(None));
            }
            if ui
                .add(egui::Button::new("Save").shortcut_text(ui.ctx().format_shortcut(&SAVE)))
                .clicked()
            {
                ui.close();
                self.save();
            }
            if ui
                .add(
                    egui::Button::new("Save as…").shortcut_text(ui.ctx().format_shortcut(&SAVE_AS)),
                )
                .clicked()
            {
                ui.close();
                self.save_as();
            }
            ui.separator();
            if ui.button("Import avatar mesh…").clicked() {
                ui.close();
                self.open_dialog();
            }
            if ui
                .add_enabled(
                    self.garment.export_pieces().is_some(),
                    egui::Button::new("Export garment…"),
                )
                .on_hover_text("Save the draped garment as glTF (.glb) or OBJ + MTL (metres, Y up)")
                .clicked()
            {
                ui.close();
                self.export_garment();
            }
            if ui.button("Use placeholder avatar").clicked() {
                ui.close();
                self.run(PatternCommand::FitAvatar(None));
                self.status = "Placeholder avatar restored".into();
            }
            ui.separator();
            if !self.files.embedded && ui.button("Quit").clicked() {
                ui.close();
                self.request(PendingAction::Quit);
            }
        });
        ui.menu_button("Edit", |ui| {
            let undo = self.doc.history().undo_label().map(|l| format!("Undo {l}"));
            if ui
                .add_enabled(
                    undo.is_some(),
                    egui::Button::new(undo.unwrap_or("Undo".into()))
                        .shortcut_text(ui.ctx().format_shortcut(&UNDO)),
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
                        .shortcut_text(ui.ctx().format_shortcut(&REDO)),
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
            ui.separator();
            for (label, rotate, mirror) in [
                ("Rotate 90° left", std::f64::consts::FRAC_PI_2, false),
                ("Rotate 90° right", -std::f64::consts::FRAC_PI_2, false),
                ("Flip horizontally", 0.0, true),
            ] {
                if ui
                    .add_enabled(has_pieces, egui::Button::new(label))
                    .clicked()
                {
                    ui.close();
                    self.transform_selection(rotate, mirror);
                }
            }
            let p = self.doc.pattern();
            let can_mirror = self
                .doc
                .selection
                .pieces()
                .iter()
                .any(|&id| p.twin_piece(id).is_none());
            if ui
                .add_enabled(can_mirror, egui::Button::new("Add linked mirror"))
                .clicked()
            {
                ui.close();
                self.mirror_selected();
            }
            if ui
                .add_enabled(
                    has_pieces,
                    egui::Button::new("Delete selected pieces or lines").shortcut_text("Del"),
                )
                .clicked()
            {
                ui.close();
                self.delete_selected();
            }
        });
        ui.menu_button("View", |ui| {
            ui.horizontal(|ui| {
                self.layouts(ui);
                self.isolate_button(ui);
            });
            ui.separator();
            if ui
                .add_enabled(
                    !self.doc.selection.pieces().is_empty(),
                    egui::Button::new("Frame selection").shortcut_text("Shift+F"),
                )
                .clicked()
            {
                self.frame_selection();
                ui.close();
            }
            if ui
                .add(egui::Button::new("Frame all").shortcut_text("F"))
                .clicked()
            {
                ui.close();
                self.frame_all();
            }
            ui.separator();
            ui.label("Orthographic");
            ui.horizontal(|ui| {
                for (label, yaw) in [
                    ("Front", 0.0),
                    ("Side", std::f32::consts::FRAC_PI_2),
                    ("Back", std::f32::consts::PI),
                ] {
                    if ui.button(label).clicked() {
                        self.camera3d.orthographic = true;
                        self.camera3d.yaw = yaw;
                        self.camera3d.pitch = 0.;
                        ui.close();
                    }
                }
            });
            if ui.button("Perspective").clicked() {
                self.camera3d.orthographic = false;
                ui.close();
            }
            ui.separator();
            ui.checkbox(&mut self.gpu.viewport.wireframe, "Cloth wireframe");
            ui.checkbox(&mut self.garment.face_colors, "Face colours")
                .on_hover_text("Front · mint (orange when selected)   Back · gold");
            ui.add(
                egui::Slider::new(&mut self.garment.avatar_alpha, 0.0..=1.0).text("Avatar opacity"),
            );
            ui.checkbox(&mut self.gpu.viewport.show_grid, "Ground grid");
            ui.checkbox(&mut self.mesh_preview.enabled, "Show simulation mesh");
            ui.checkbox(&mut self.garment.visible, "Show garment in 3D");
            ui.separator();
            for w in Workspace::ALL {
                if ui
                    .add(egui::Button::new(w.label()).selected(self.workspace == w))
                    .clicked()
                {
                    ui.close();
                    self.set_workspace(w);
                }
            }
        });
        ui.menu_button("Simulation", |ui| {
            let running = self.garment.running;
            if ui
                .add(
                    egui::Button::new(if running { "Pause" } else { "Simulate" })
                        .shortcut_text("Space"),
                )
                .clicked()
            {
                ui.close();
                self.garment.running = !running;
            }
            if ui.button("Reset drape").clicked() {
                ui.close();
                self.garment.reset();
            }
            if ui.button("Clear pins").clicked() {
                ui.close();
                self.run(PatternCommand::SetPins(Vec::new()));
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("Controls").clicked() {
                ui.close();
                self.show_help = true;
            }
            if ui.button("About OxyDesigner").clicked() {
                ui.close();
                self.show_about = true;
            }
        });
    }

    fn status_bar(&self, root: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .show_separator_line(false)
            .frame(theme::bar_frame(BAR).inner_margin(Margin::symmetric(10, 3)))
            .show(root, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let p = self.doc.pattern();
                    let issues = oxy_pattern::lint::lint(p).len();
                    let mut stats = format!(
                        "Pattern · {} pieces · {} seams · {} selected",
                        p.piece_count(),
                        p.seams().count(),
                        self.doc.selection.len()
                    );
                    if let Some(d) = self.garment.drape() {
                        stats += &format!(" · cloth {} particles", d.particle_count());
                    }
                    if let Some(m) = &self.model {
                        stats += &format!(
                            " · avatar {} ({} verts, {} tris)",
                            m.name, m.vertices, m.triangles
                        );
                    }
                    if self.mesh_preview.enabled {
                        let (v, t, angle, _) = self.mesh_preview.stats();
                        stats += &format!(" · sim mesh {v} v / {t} t, min {angle:.0}°");
                    }
                    ui.label(RichText::new(stats).size(11.0).color(TEXT_DIM))
                        .on_hover_text(
                            "3D: left-drag orbit · right/middle or Shift-drag pan · wheel zoom\n\
                             2D: right/middle-drag pan · wheel zoom · F frames",
                        );
                    if issues > 0 {
                        ui.label(
                            RichText::new(format!(
                                "{issues} pattern warning{}",
                                if issues == 1 { "" } else { "s" }
                            ))
                            .size(11.0)
                            .color(theme::WARN),
                        );
                    }
                    let reserve = 220.0;
                    let msg_w = (ui.available_width() - reserve).max(16.0);
                    ui.add_sized(
                        [msg_w, 16.0],
                        egui::Label::new(RichText::new(&self.status).size(11.0).color(TEXT_DIM))
                            .truncate(),
                    )
                    .on_hover_text(&self.status);
                    let running = self.garment.running;
                    theme::status_dot(ui, running);
                    let sewing = self.garment.drape().is_some_and(|d| d.sewing);
                    let state = if self.garment.is_rebuilding() {
                        "Preparing drape"
                    } else {
                        match (running, sewing) {
                            (true, true) => "Sewing",
                            (true, false) => "Simulating",
                            (false, _) => "Paused",
                        }
                    };
                    ui.label(RichText::new(state).size(11.0).color(if running {
                        TEXT
                    } else {
                        TEXT_DIM
                    }));
                    ui.label(RichText::new(self.workspace.label()).size(11.0).color(TEXT));
                    let dt = ui.input(|i| i.stable_dt).max(1e-4);
                    ui.label(
                        RichText::new(format!("{:.0} FPS", 1.0 / dt))
                            .size(11.0)
                            .color(TEXT_DIM),
                    );
                });
            });
    }

    // ------------------------------------------------------------------ views

    fn update_garment(&mut self, rs: &RenderState) {
        if let Some(model) = &self.model {
            let mut color = AVATAR_COLOR;
            color[3] = self.garment.avatar_alpha;
            self.gpu.viewport.set_visible(model.handle, color[3] > 0.);
            self.gpu.viewport.set_face_colors(model.handle, color, None);
        }
        if let Some(msg) = self.garment.update(
            self.doc.pattern(),
            &mut self.gpu.viewport,
            &rs.device,
            &rs.queue,
        ) {
            self.status = msg;
        }
        self.garment
            .preview_placement(self.doc.pattern(), &mut self.gpu.viewport, &rs.queue);
        self.garment
            .highlight(&mut self.gpu.viewport, &self.doc.selection);
    }

    fn viewport_3d(&mut self, ui: &mut egui::Ui, rs: &RenderState) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let ppp = ui.ctx().pixels_per_point();

        // The garment takes the drag when it grabs cloth; otherwise navigate:
        // left-drag orbit, right/middle or Shift+left drag pan, scroll zoom.
        let press = ui.input(|i| i.pointer.press_origin());
        let placing = self
            .garment
            .placement_input(&response, &self.camera3d, rect, &mut self.doc)
            .unwrap_or_else(|err| {
                self.status = err.to_string();
                true
            })
            || self.joints_input(&response, rect);
        if self.garment.tool == Tool3d::Pin
            && response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(cmd) = self
                .garment
                .pin_edit(self.doc.pattern(), &self.camera3d, rect, pos)
        {
            self.run(cmd);
        }
        if !placing
            && self.tools.sew_mode != SewMode::Partial
            && response.clicked()
            && self.garment.can_select()
            && let Some(pos) = response.interact_pointer_pos()
        {
            if self.tools.sew_mode == SewMode::Inspect {
                self.inspect_hit(self.garment.seam_at(
                    self.doc.pattern(),
                    &self.camera3d,
                    rect,
                    pos,
                ));
            } else {
                let piece = self.garment.panel_at(&self.camera3d, rect, pos);
                self.doc.select_click(
                    piece.map(SelItem::Piece),
                    ui.input(|i| i.modifiers.shift || i.modifiers.command),
                );
            }
        }
        let editing = match self.tools.sew_mode {
            SewMode::Inspect => self.range_input(&response, None),
            SewMode::Partial => self.partial_input(&response, None),
            SewMode::Whole => false,
        };
        let used = self.tools.sew_mode == SewMode::Whole
            && self.garment.pointer(&response, &self.camera3d, rect, press);
        let shift = ui.input(|i| i.modifiers.shift);
        let delta = response.drag_delta() * ppp;
        let panning = response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
            || (shift && response.dragged_by(egui::PointerButton::Primary));
        if panning && !placing && !editing {
            self.camera3d.pan(delta.x, delta.y, rect.height() * ppp);
        } else if response.dragged_by(egui::PointerButton::Primary) && !used && !placing && !editing
        {
            self.camera3d.orbit(-delta.x * 0.008, delta.y * 0.008);
        }
        if response.hovered() && !placing {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera3d.zoom((-scroll * 0.002).exp());
            }
            if !ui.ctx().text_edit_focused()
                && ui.input(|i| i.key_pressed(egui::Key::F) && i.modifiers.is_none())
            {
                self.camera3d
                    .frame_in(self.gpu.viewport.bounds(), rect.aspect_ratio());
            }
        }

        self.update_garment(rs);
        self.gpu.pane3d.fit(rs, rect, ppp);
        let mut encoder = rs.device.create_command_encoder(&Default::default());
        self.gpu.viewport.render(
            &rs.queue,
            &mut encoder,
            self.gpu.pane3d.target(),
            &self.camera3d,
        );
        rs.queue.submit([encoder.finish()]);
        self.gpu.pane3d.paint(ui, rect, rs);
        let painter = ui.painter().with_clip_rect(rect);
        theme::paint_vignette(&painter, rect);
        self.garment.overlay(&painter, &self.camera3d, rect);
        if self.workspace == Workspace::Sewing {
            self.garment.paint_seams(
                &painter,
                &self.camera3d,
                rect,
                self.doc.pattern(),
                &self.tools,
            );
        }
        self.garment
            .paint_handles(&painter, &self.camera3d, rect, &self.doc);
        self.paint_joints(&painter, rect);
        let badge = match (self.camera3d.orthographic, self.garment.is_isolated()) {
            (true, true) => "Ortho · isolated",
            (true, false) => "Ortho",
            (false, true) => "3D · isolated",
            _ => "3D",
        };
        theme::view_badge(&painter, rect.left_top() + egui::vec2(10.0, 8.0), badge);
        if !self.garment.running {
            painter.text(
                rect.center_bottom() + egui::vec2(0.0, -14.0),
                egui::Align2::CENTER_BOTTOM,
                "Press Space to simulate",
                egui::FontId::proportional(12.0),
                TEXT_DIM,
            );
        }
        paint_view_border(&painter, rect);
    }

    fn canvas_2d(&mut self, ui: &mut egui::Ui, rs: &RenderState) {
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
        let view = View {
            rect,
            ppp,
            camera: self.camera2d,
            size_px: view_size,
        };

        self.canvas_input(ui, &response, &view);

        if let Some(pos) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let local = (pos - rect.min) * ppp;
                self.camera2d.zoom_at(
                    f64::from((scroll * 0.002).exp()),
                    DVec2::new(f64::from(local.x), f64::from(local.y)),
                    view_size,
                );
            }
            if !ui.ctx().text_edit_focused()
                && ui.input(|i| i.key_pressed(egui::Key::F) && i.modifiers.is_none())
            {
                self.frame_canvas();
            }
            let backspace_deletes = self.tools.kind == ToolKind::Select;
            if !ui.ctx().text_edit_focused()
                && ui.input(|i| {
                    i.key_pressed(egui::Key::Delete)
                        || (backspace_deletes && i.key_pressed(egui::Key::Backspace))
                })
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
        self.gpu.pane2d.paint(ui, rect, rs);
        // Overlays use the camera as rendered this frame.
        let view = View {
            rect,
            ppp,
            camera: self.camera2d,
            size_px: view_size,
        };
        self.update_mesh_preview();
        self.draw_mesh_preview(&ui.painter().with_clip_rect(rect), &view);
        self.canvas_overlay(ui, &view);
        let painter = ui.painter().with_clip_rect(rect);
        theme::view_badge(
            &painter,
            rect.left_top() + egui::vec2(10.0, 8.0),
            "2D pattern",
        );
        paint_view_border(&painter, rect);
    }
}

fn save_png(path: &Path, image: &egui::ColorImage) -> anyhow::Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let [w, h] = image.size;
    let mut enc = png::Encoder::new(file, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header()?;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    writer.write_image_data(&bytes)?;
    Ok(())
}

fn paint_view_border(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(theme::RADIUS),
        egui::Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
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

    pub(crate) fn delete_selected(&mut self) {
        // The notch tool never deletes the piece behind a notch.
        if self.tools.kind == ToolKind::Notch {
            self.delete_selected_notch();
            return;
        }
        let lines = self.doc.selection.lines();
        if !lines.is_empty() {
            let _ = self
                .doc
                .execute(&PatternCommand::DeleteInternalLines(lines));
        }
        let pieces = self.doc.selection.pieces();
        if !pieces.is_empty() {
            let _ = self.doc.execute(&PatternCommand::DeletePieces(pieces));
        }
    }

    /// Map a hit to the item a click selects: vertices select themselves;
    /// edges and interiors select the whole piece.
    pub(crate) fn sel_item(&self, hit: Hit) -> SelItem {
        let p = self.doc.pattern();
        match hit {
            Hit::Vertex(v) => SelItem::Vertex(v),
            Hit::Edge(e, _) => p
                .edge(e)
                .map_or(SelItem::Edge(e), |e| SelItem::Piece(e.piece)),
            Hit::Line(id) => SelItem::Line(id),
            Hit::Piece(id) => SelItem::Piece(id),
        }
    }

    /// Rebuild canvas shapes when the document or selection changed.
    pub(crate) fn sync_canvas(&mut self) {
        for event in self.doc.drain_events() {
            match event {
                DocEvent::PatternChanged(changes) => {
                    if changes.pieces.is_empty() && !changes.seams_changed {
                        continue;
                    }
                    self.mesh_preview.invalidate(&changes.pieces);
                    // Seams change mesh sampling on both sides: re-mesh them.
                    if changes.seams_changed {
                        self.mesh_preview.clear();
                        self.garment.pattern_changed(
                            &self.doc.pattern().pieces().map(|(id, _)| id).collect(),
                        );
                    } else {
                        self.garment.pattern_changed(&changes.pieces);
                    }
                    self.canvas_dirty = true;
                }
                DocEvent::SelectionChanged => self.canvas_dirty = true,
            }
        }
        if !self.canvas_dirty {
            return;
        }
        self.canvas_dirty = false;
        let accent = theme::render_of(ACCENT);
        let pattern = self.doc.pattern();
        let selection = &self.doc.selection;
        let mut shapes: Vec<Shape2d> = pattern
            .pieces()
            .map(|(id, piece)| {
                let fabric = oxy_material::preset_or_default(&piece.fabric);
                // Fabric colour, toned down so outlines and seams stand out.
                let c = fabric.color.map(|v| v * 0.45 + 0.06);
                let selected = selection.contains(SelItem::Piece(id));
                let c = if selected {
                    std::array::from_fn(|i| c[i] * 0.55 + accent[i] * 0.45)
                } else {
                    c
                };
                let alpha = if piece.flags.hidden { 0.35 } else { 0.9 };
                Shape2d {
                    outline: pattern.outline_polygon(id, 2e-4),
                    fill: theme::render_rgba(c, if selected { 1.0 } else { alpha }),
                    stroke: if selected {
                        accent
                    } else {
                        theme::render_of(theme::TEXT)
                    },
                    stroke_px: if selected { 2.5 } else { 1.25 },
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
                accent
            } else {
                [0.92, 0.94, 0.96, 1.0]
            };
            shapes.push(Shape2d {
                outline: vec![
                    c + DVec2::new(-s, -s),
                    c + DVec2::new(s, -s),
                    c + DVec2::new(s, s),
                    c + DVec2::new(-s, s),
                ],
                fill: color,
                stroke: [0.01, 0.012, 0.016, 1.0],
                stroke_px: 1.0,
            });
        }
        self.gpu.canvas.set_shapes(shapes);
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Controls")
            .collapsible(false)
            .resizable(false)
            .open(&mut self.show_help)
            .show(ctx, |ui| {
                egui::Grid::new("help")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        let history = format!(
                            "{} / {}",
                            ctx.format_shortcut(&UNDO),
                            ctx.format_shortcut(&REDO),
                        );
                        for (k, v) in [
                            ("Space", "Simulate / pause"),
                            (
                                "V P R E A B L D S",
                                "Select, polygon, rectangle, ellipse, add point, bend, internal line, dart, sew",
                            ),
                            ("F", "Frame the view under the cursor"),
                            ("Shift+F", "Frame selected panels"),
                            ("I", "Isolate in 3D / restore all"),
                            ("Esc", "Cancel the current tool step"),
                            ("Del", "Delete the selection, or the selected notch"),
                            (history.as_str(), "Undo / redo"),
                            ("3D click (Grab)", "Select panel · Shift/Ctrl toggles"),
                            ("3D drag (Joints)", "Move the avatar's joints while paused"),
                            ("3D left-drag", "Orbit, or grab cloth while simulating"),
                            ("3D right/middle-drag", "Pan"),
                            ("2D right/middle-drag", "Pan"),
                            ("Wheel", "Zoom"),
                        ] {
                            ui.label(RichText::new(k).color(TEXT));
                            ui.label(RichText::new(v).color(TEXT_DIM));
                            ui.end_row();
                        }
                    });
            });
    }
}

impl eframe::App for OxyApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let Some(rs) = frame.wgpu_render_state().cloned() else {
            return;
        };
        self.draw(ui, &RenderState::from(rs));
    }
}

impl OxyApp {
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui, rs: &RenderState) {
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
                self.load_mesh(path);
            }
        }
        self.project_ui(&ui.ctx().clone());

        let text_focused = ui.ctx().text_edit_focused();
        let keyboard_focused = ui.ctx().egui_wants_keyboard_input();
        let (undo, redo, space) = ui.input_mut(|i| {
            let redo =
                !text_focused && (i.consume_shortcut(&REDO) || i.consume_shortcut(&REDO_ALTERNATE));
            let undo = !text_focused && i.consume_shortcut(&UNDO);
            let space = !keyboard_focused && i.consume_key(egui::Modifiers::NONE, egui::Key::Space);
            (undo, redo, space)
        });
        if undo {
            self.doc.undo();
        }
        if redo {
            self.doc.redo();
        }
        if space {
            self.garment.running = !self.garment.running;
        }

        if !keyboard_focused {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F)) {
                self.frame_selection();
            }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::I)) {
                self.garment.toggle_isolation(&self.doc.selection.pieces());
            }
        }
        self.top_bar(ui);
        self.sync_avatar(rs);
        self.workspace_bar(ui);
        if self.garment.running
            && matches!(
                self.garment.tool,
                Tool3d::Move | Tool3d::Rotate | Tool3d::Joints
            )
        {
            self.joints.cancel();
            self.garment.tool = Tool3d::Grab;
        }
        self.tool_options(ui);
        self.status_bar(ui);
        self.rail(ui);
        if self.tools.sew_mode == SewMode::Partial {
            self.partial_keys(ui, text_focused);
        }
        self.inspector(ui);
        if self.layout == Layout::Split {
            let view_width = ui.available_width();
            let min_view_width = (view_width * 0.35).min(220.0);
            egui::Panel::right("canvas2d")
                .resizable(true)
                .default_size(view_width * 0.48)
                .size_range(min_view_width..=(view_width - min_view_width))
                .show_separator_line(false)
                .frame(
                    egui::Frame::NONE
                        .fill(theme::CANVAS)
                        .inner_margin(Margin::symmetric(3, 6)),
                )
                .show(ui, |ui| self.canvas_2d(ui, rs));
        } else if self.layout == Layout::Three {
            // Document changes still invalidate the drape with the canvas hidden.
            self.sync_canvas();
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(theme::CANVAS)
                    .inner_margin(Margin::symmetric(3, 6)),
            )
            .show(ui, |ui| {
                if self.layout == Layout::Two {
                    self.garment.cancel_placement();
                    self.joints.cancel_drag();
                    self.canvas_2d(ui, rs);
                    self.update_garment(rs);
                } else {
                    self.viewport_3d(ui, rs);
                }
            });

        let ctx = ui.ctx().clone();
        self.help_window(&ctx);
        if self.show_about {
            egui::Window::new("About OxyDesigner")
                .collapsible(false)
                .resizable(false)
                .open(&mut self.show_about)
                .show(&ctx, |ui| {
                    ui.label(format!("OxyDesigner {}", crate::VERSION));
                    ui.label("Open, clean-room 3D garment design in Rust.");
                    ui.label("Part of the Oxy family with OxyCharacter and OxyBrush.");
                    ui.label("Licensed under MIT OR Apache-2.0.");
                });
        }

        self.scripted_screenshot(&ctx);
        // Views are re-rendered every frame; keep animating while the user interacts.
        ui.ctx().request_repaint();
    }
}
