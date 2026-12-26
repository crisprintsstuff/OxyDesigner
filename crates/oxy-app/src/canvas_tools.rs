//! 2D canvas tools (P1.4, P3.2): select/move, polygon, rectangle, ellipse,
//! add point, bend and sew (lines and darts are in [`crate::drafting`]), with snapping, typed measurements and on-canvas
//! overlays.
//!
//! Input handling turns pointer and keyboard events into document commands.
//! Overlays (previews, handles, snap markers, labels, notches, grainlines,
//! seam allowance) are drawn with egui's painter on top of the GPU-rendered
//! pattern, in screen space.

use eframe::egui::{self, Color32, Pos2, Stroke};
use oxy_doc::{PatternCommand, SelItem};
use oxy_math::{Curve2, DVec2, Transform2, offset_polyline};
use oxy_pattern::snap::{self, SnapKind, SnapSettings, Snapped};
use oxy_pattern::{EdgeId, EdgeShape, Hit, PieceId, SeamId, SeamSegment, VertexId, ops};

use crate::app::OxyApp;
use crate::theme;

/// The active canvas tool.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolKind {
    #[default]
    Select,
    Polygon,
    Rectangle,
    Ellipse,
    AddPoint,
    Bend,
    /// Two clicks place a fold or guide inside a piece.
    Line,
    /// Drag from an edge to the dart's tip.
    Dart,
    /// Click an edge to mark a point that must meet its partner.
    Notch,
    /// Click one edge, then the edge to sew it to.
    Sew,
}

impl ToolKind {
    pub const ALL: [ToolKind; 10] = [
        Self::Select,
        Self::Polygon,
        Self::Rectangle,
        Self::Ellipse,
        Self::AddPoint,
        Self::Bend,
        Self::Line,
        Self::Dart,
        Self::Notch,
        Self::Sew,
    ];

    pub fn icon(self) -> theme::Icon {
        match self {
            Self::Select => theme::Icon::Select,
            Self::Polygon => theme::Icon::Polygon,
            Self::Rectangle => theme::Icon::Rectangle,
            Self::Ellipse => theme::Icon::Ellipse,
            Self::AddPoint => theme::Icon::AddPoint,
            Self::Bend => theme::Icon::Bend,
            Self::Line => theme::Icon::Line,
            Self::Dart => theme::Icon::Dart,
            Self::Notch => theme::Icon::Notch,
            Self::Sew => theme::Icon::Sew,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Polygon => "Polygon",
            Self::Rectangle => "Rectangle",
            Self::Ellipse => "Ellipse",
            Self::AddPoint => "Add point",
            Self::Bend => "Bend",
            Self::Line => "Internal line",
            Self::Dart => "Dart",
            Self::Notch => "Notch",
            Self::Sew => "Sew",
        }
    }

    pub fn key(self) -> egui::Key {
        match self {
            Self::Select => egui::Key::V,
            Self::Polygon => egui::Key::P,
            Self::Rectangle => egui::Key::R,
            Self::Ellipse => egui::Key::E,
            Self::AddPoint => egui::Key::A,
            Self::Bend => egui::Key::B,
            Self::Line => egui::Key::L,
            Self::Dart => egui::Key::D,
            Self::Notch => egui::Key::N,
            Self::Sew => egui::Key::S,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Select => {
                "Click to select · drag to move · drag empty space to box-select · drag curve handles to reshape"
            }
            Self::Polygon => {
                "Click to add points · click the first point, double-click or Enter to finish · type a length (mm) + Enter · Shift: 15° steps · Backspace: undo point"
            }
            Self::Rectangle => "Drag corner to corner · or type W x H in mm + Enter",
            Self::Ellipse => "Drag from the centre · Shift: circle · or type RX x RY in mm + Enter",
            Self::AddPoint => "Click on an edge to insert a point",
            Self::Bend => "Drag an edge or internal line to curve it through the cursor",
            Self::Line => {
                "Click the start, then the end, inside one piece · type a length (mm) + Enter · Shift: 15° steps · set the fold angle in Properties"
            }
            Self::Dart => {
                "Drag from an edge to the dart tip · Shift: square to the edge · type a width, or width x depth over an edge, in mm + Enter"
            }
            Self::Notch => {
                "Click an edge to add a notch · Shift-click a sewn edge to mark both sides · drag to move · Del removes · type a distance (mm) from the nearer end + Enter"
            }
            Self::Sew => {
                "Click an edge near where the seam starts, then the edge to sew it to (same end) · Shift-click adds more edges to a side · Enter ends a side · Esc cancels"
            }
        }
    }

    /// Tools that place points (snap marker and numeric entry).
    fn draws(self) -> bool {
        !matches!(self, Self::Select | Self::Sew)
    }
}

/// A primary-button drag in progress.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Pieces(Vec<PieceId>),
    /// Move points; the anchor follows the (snapped) cursor at `grab` offset.
    Vertices {
        ids: Vec<VertexId>,
        anchor: VertexId,
        grab: DVec2,
    },
    /// Move a curve control point: index 0 = quad `c` / cubic `c1`, 1 = cubic `c2`.
    Handle {
        edge: EdgeId,
        index: usize,
    },
    BoxSelect {
        start: DVec2,
    },
    /// Rectangle or ellipse being dragged out from `start`.
    Shape {
        start: DVec2,
    },
    Bend {
        edge: EdgeId,
    },
    /// Reshape an internal line.
    Line(crate::drafting::LineDrag),
    /// Slide a notch along its edge; `grab` is from the cursor to the notch.
    Notch {
        edge: EdgeId,
        index: usize,
        grab: DVec2,
    },
    /// A dart being pulled in from an edge at normalised arc length `u`.
    Dart {
        edge: EdgeId,
        u: f64,
    },
}

/// A seam being picked with the sew tool: one or more edges per side
/// (N:M sewing).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SewDraft {
    pub side_a: Vec<SeamSegment>,
    pub side_b: Vec<SeamSegment>,
    /// Picking the second side.
    pub on_b: bool,
}

/// What a sew-tool click did.
#[derive(Clone, Debug, PartialEq)]
pub enum SewStep {
    /// Keep picking.
    Picking,
    /// Both sides are complete: sew them.
    Sew(Vec<SeamSegment>, Vec<SeamSegment>),
    /// The click was refused; the draft is unchanged.
    Refused(&'static str),
}

impl SewDraft {
    pub fn is_active(&self) -> bool {
        !self.side_a.is_empty()
    }

    /// Add an edge to the side being picked. Without `extend` (Shift) the
    /// click also finishes that side; finishing the second side sews.
    pub fn click(&mut self, seg: SeamSegment, extend: bool) -> SewStep {
        if self
            .side_a
            .iter()
            .chain(&self.side_b)
            .any(|g| g.edge == seg.edge)
        {
            return SewStep::Refused("That edge is already part of this seam");
        }
        if self.on_b {
            self.side_b.push(seg);
        } else {
            self.side_a.push(seg);
        }
        if extend {
            SewStep::Picking
        } else {
            self.finish_side()
        }
    }

    /// End the side being picked (Enter).
    pub fn finish_side(&mut self) -> SewStep {
        if !self.on_b {
            if !self.side_a.is_empty() {
                self.on_b = true;
            }
            SewStep::Picking
        } else if self.side_b.is_empty() {
            SewStep::Picking
        } else {
            let a = std::mem::take(&mut self.side_a);
            let b = std::mem::take(&mut self.side_b);
            self.on_b = false;
            SewStep::Sew(a, b)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SewMode {
    Whole,
    Partial,
    Inspect,
}

/// Tool state owned by the app.
#[derive(Debug)]
pub struct ToolState {
    pub kind: ToolKind,
    /// Points placed so far by the polygon tool (world, metres).
    pub polygon: Vec<DVec2>,
    pub drag: Option<Drag>,
    /// First end of the internal line being drawn (world).
    pub line_start: Option<DVec2>,
    /// Opening of new darts, metres.
    pub dart_width: f64,
    /// Shift held: the dart's tip stays square to the edge.
    pub(crate) dart_square: bool,
    /// Notch selected by the notch tool: the n-th on an edge.
    pub(crate) notch: Option<(EdgeId, usize)>,
    /// Typed measurement (millimetres) for numeric entry.
    pub typed: String,
    pub grid_snap: bool,
    /// Grid snap spacing in millimetres.
    pub grid_mm: f64,
    /// Snapped cursor for the current frame, if over the canvas.
    pub(crate) hover: Option<Snapped>,
    /// Edge under the cursor (select tool), for the length label.
    hover_edge: Option<EdgeId>,
    /// Seam being picked by the sew tool.
    pub sew: SewDraft,
    pub(crate) sew_mode: SewMode,
    pub(crate) partial: crate::sewing::PartialDraft,
    pub(crate) range_drag: Option<crate::sewing::RangeDrag>,
    /// Seam highlighted in both panes and the inspector.
    pub selected_seam: Option<SeamId>,
    pub(crate) cursor_world: DVec2,
}

impl Default for ToolState {
    fn default() -> Self {
        Self {
            kind: ToolKind::Select,
            polygon: Vec::new(),
            drag: None,
            line_start: None,
            dart_width: 0.02,
            dart_square: false,
            notch: None,
            typed: String::new(),
            grid_snap: true,
            grid_mm: 10.0,
            hover: None,
            hover_edge: None,
            sew: SewDraft::default(),
            sew_mode: SewMode::Whole,
            partial: Default::default(),
            range_drag: None,
            selected_seam: None,
            cursor_world: DVec2::ZERO,
        }
    }
}

impl ToolState {
    pub fn set_kind(&mut self, kind: ToolKind) {
        self.sew_mode = SewMode::Whole;
        self.kind = kind;
        self.cancel();
    }

    /// Abandon the operation in progress.
    pub fn cancel(&mut self) {
        self.polygon.clear();
        self.drag = None;
        self.line_start = None;
        self.notch = None;
        self.typed.clear();
        self.sew = SewDraft::default();
        self.range_drag = None;
        self.partial = Default::default();
    }
}

/// Mapping between egui screen points and canvas world coordinates.
#[derive(Clone, Copy)]
pub struct View {
    pub rect: egui::Rect,
    pub ppp: f32,
    pub camera: oxy_render::Camera2d,
    pub size_px: DVec2,
}

impl View {
    pub fn to_world(self, pos: Pos2) -> DVec2 {
        let local = (pos - self.rect.min) * self.ppp;
        self.camera.screen_to_world(
            DVec2::new(f64::from(local.x), f64::from(local.y)),
            self.size_px,
        )
    }

    pub fn to_screen(self, world: DVec2) -> Pos2 {
        let s = self.camera.world_to_screen(world, self.size_px);
        self.rect.min + egui::vec2(s.x as f32, s.y as f32) / self.ppp
    }

    /// World length of `points` screen points.
    pub fn world_len(self, points: f32) -> f64 {
        f64::from(points * self.ppp) / self.camera.pixels_per_metre
    }
}

/// Format a length in metres as millimetres.
pub fn fmt_mm(m: f64) -> String {
    format!("{:.1} mm", m * 1000.0)
}

/// Parse a typed length in millimetres ("150", "12.5") into metres.
pub fn parse_length_mm(s: &str) -> Option<f64> {
    let v: f64 = s.trim().parse().ok()?;
    (v > 0.0 && v.is_finite()).then_some(v / 1000.0)
}

/// Parse "W x H" in millimetres ("300x200", "300 * 200"); a single number
/// means a square/circle. Returns metres.
pub fn parse_dims_mm(s: &str) -> Option<DVec2> {
    let s = s.trim().to_ascii_lowercase();
    let mut parts = s.split(['x', '*']).map(str::trim);
    let a = parse_length_mm(parts.next()?)?;
    let b = match parts.next() {
        Some(p) => parse_length_mm(p)?,
        None => a,
    };
    parts.next().is_none().then_some(DVec2::new(a, b))
}

const SNAP_COLOR: Color32 = Color32::from_rgb(120, 182, 240);
const PREVIEW_COLOR: Color32 = theme::ACCENT;
const HANDLE_COLOR: Color32 = theme::ACCENT;
const LABEL_BG: Color32 = Color32::from_rgba_premultiplied(18, 22, 30, 220);

/// Seam colours, cycled per seam (original choice, readable on the canvas).
pub const SEAM_COLORS: [Color32; 6] = [
    Color32::from_rgb(240, 160, 90),
    Color32::from_rgb(120, 200, 170),
    Color32::from_rgb(140, 170, 240),
    Color32::from_rgb(230, 130, 170),
    Color32::from_rgb(210, 200, 110),
    Color32::from_rgb(170, 140, 230),
];

impl OxyApp {
    pub(crate) fn inspect_hit(&mut self, hit: Option<crate::garment::seams::SeamHit>) {
        self.tools.selected_seam = hit.map(|h| h.seam);
        self.status = hit.map_or_else(
            || "No seam selected".into(),
            |h| {
                let seg = h.segment;
                format!(
                    "{} · {:.1}% → {:.1}% along edge",
                    seg.edge,
                    seg.u0 * 100.,
                    seg.u1 * 100.
                )
            },
        );
    }

    fn snap_settings(&self, view: &View) -> SnapSettings {
        SnapSettings {
            radius: view.world_len(8.0),
            grid: self.tools.grid_snap.then_some(self.tools.grid_mm / 1000.0),
            // A dragged line must not stick to its own ends.
            line_ends: !matches!(self.tools.drag, Some(Drag::Line(_))),
            ..Default::default()
        }
    }

    /// Snap without looking at modifier keys.
    pub(crate) fn snap_plain(&self, view: &View, world: DVec2) -> Snapped {
        snap::snap(self.doc.pattern(), world, &self.snap_settings(view), &[])
    }

    /// Snap the cursor; Alt disables snapping.
    pub(crate) fn snap_cursor(
        &self,
        ui: &egui::Ui,
        view: &View,
        world: DVec2,
        ignore: &[PieceId],
    ) -> Snapped {
        if ui.input(|i| i.modifiers.alt) {
            return Snapped {
                point: world,
                kind: SnapKind::Free,
            };
        }
        // A linked mirror moves with the dragged piece, so it is no target either.
        let p = self.doc.pattern();
        let mut ignore = ignore.to_vec();
        ignore.extend(ignore.clone().into_iter().filter_map(|id| p.twin_piece(id)));
        snap::snap(p, world, &self.snap_settings(view), &ignore)
    }

    /// Handle canvas input for the active tool.
    pub fn canvas_input(&mut self, ui: &egui::Ui, response: &egui::Response, view: &View) {
        if self.tools.sew_mode == SewMode::Inspect && self.range_input(response, Some(*view)) {
            return;
        }
        // Tool hotkeys and Escape (only while the canvas is hovered).
        if response.hovered() && !ui.ctx().text_edit_focused() {
            let pressed: Vec<ToolKind> = ToolKind::ALL
                .into_iter()
                .filter(|t| ui.input(|i| i.key_pressed(t.key()) && i.modifiers.is_none()))
                .collect();
            if let Some(&t) = pressed.last() {
                self.tools.set_kind(t);
            }
            if self.tools.sew_mode != SewMode::Partial
                && ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                if self.tools.range_drag.is_some()
                    || self.tools.drag.is_some()
                    || !self.tools.polygon.is_empty()
                    || !self.tools.typed.is_empty()
                    || self.tools.sew.is_active()
                    || self.tools.line_start.is_some()
                    || self.tools.notch.is_some()
                {
                    self.tools.cancel();
                } else {
                    self.tools.set_kind(ToolKind::Select);
                }
            }
            self.numeric_entry(ui);
        }

        // Right/middle drag always pans; scroll zooms at the cursor.
        if response.dragged_by(egui::PointerButton::Secondary)
            || response.dragged_by(egui::PointerButton::Middle)
        {
            let d = response.drag_delta() * view.ppp;
            self.camera2d
                .pan(DVec2::new(f64::from(d.x), f64::from(d.y)));
        }

        if self.tools.sew_mode == SewMode::Partial {
            self.partial_input(response, Some(*view));
            return;
        }
        let Some(pos) = response
            .hover_pos()
            .or_else(|| response.interact_pointer_pos())
        else {
            self.tools.hover = None;
            self.tools.hover_edge = None;
            return;
        };
        if self.tools.sew_mode == SewMode::Inspect {
            if response.clicked() {
                self.inspect_hit(crate::garment::seams::pick(
                    self.doc.pattern(),
                    pos,
                    |seg| self.segment_polyline(&seg, view),
                ));
            }
            return;
        }
        let cursor = view.to_world(pos);
        self.tools.cursor_world = cursor;
        // egui reports a drag only after the pointer has moved a few pixels;
        // drags must start where the button went down, not where they were
        // recognised.
        let origin = ui
            .input(|i| i.pointer.press_origin())
            .filter(|_| response.drag_started())
            .map_or(cursor, |p| view.to_world(p));
        let shift = ui.input(|i| i.modifiers.shift);

        let mut hover = self.snap_cursor(ui, view, cursor, &[]);
        let from = match self.tools.kind {
            ToolKind::Polygon => self.tools.polygon.last().copied(),
            ToolKind::Line => self.tools.line_start,
            _ => None,
        };
        if let Some(last) = from.filter(|_| shift) {
            hover = Snapped {
                point: snap::constrain_angle(last, cursor, 15f64.to_radians()),
                kind: SnapKind::Free,
            };
        }
        self.tools.hover = Some(hover);
        self.tools.hover_edge = match self.doc.pattern().hit_test(cursor, view.world_len(6.0)) {
            Some(Hit::Edge(e, _)) => Some(e),
            _ => None,
        };

        match self.tools.kind {
            ToolKind::Select => self.select_tool(ui, response, view, cursor, origin),
            ToolKind::Polygon => self.polygon_tool(ui, response, view, hover),
            ToolKind::Rectangle | ToolKind::Ellipse => {
                let start = self.snap_cursor(ui, view, origin, &[]).point;
                self.shape_tool(ui, response, hover, start);
            }
            ToolKind::AddPoint => {
                if response.clicked() {
                    let target = match hover.kind {
                        SnapKind::OnEdge(e, u) => Some((e, u)),
                        SnapKind::Midpoint(e) => Some((e, 0.5)),
                        _ => None,
                    };
                    if let Some((e, u)) = target {
                        if let Err(err) = self.doc.execute(&PatternCommand::SplitEdge(e, u)) {
                            self.status = format!("Cannot add a point there: {err}");
                        }
                    }
                }
            }
            ToolKind::Bend => self.bend_tool(response, view, cursor, origin),
            ToolKind::Line => {
                if response.clicked() {
                    self.line_click(hover.point);
                }
            }
            ToolKind::Dart => self.dart_tool(response, view, hover, origin, shift),
            ToolKind::Notch => self.notch_tool(response, view, hover, [cursor, origin], shift),
            ToolKind::Sew => self.sew_tool(ui, response, view, cursor),
        }

        if response.drag_stopped() {
            self.tools.drag = None;
            self.doc.end_interaction();
        }
    }

    /// Collect typed digits for numeric entry; Enter applies, Backspace edits.
    fn numeric_entry(&mut self, ui: &egui::Ui) {
        if !self.tools.kind.draws() {
            return;
        }
        let (text, enter, backspace) = ui.input(|i| {
            let text: String = i
                .events
                .iter()
                .filter_map(|e| {
                    if let egui::Event::Text(t) = e {
                        Some(t.as_str())
                    } else {
                        None
                    }
                })
                .collect::<String>()
                .chars()
                .filter(|c| c.is_ascii_digit() || matches!(c, '.' | 'x' | 'X' | '*'))
                .collect();
            (
                text,
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Backspace),
            )
        });
        self.tools.typed.push_str(&text);
        if backspace && self.tools.typed.pop().is_none() && self.tools.kind == ToolKind::Polygon {
            self.tools.polygon.pop();
        }
        if !enter {
            return;
        }
        let typed = std::mem::take(&mut self.tools.typed);
        let at = self
            .tools
            .hover
            .map_or(self.tools.cursor_world, |h| h.point);
        match self.tools.kind {
            ToolKind::Polygon => match (typed.is_empty(), self.tools.polygon.last().copied()) {
                (true, _) => self.finish_polygon(),
                (false, Some(last)) => {
                    // Place the next point `typed` mm from the last point, towards the cursor.
                    if let Some(len) = parse_length_mm(&typed) {
                        let dir = (at - last).try_normalize().unwrap_or(DVec2::X);
                        self.tools.polygon.push(last + dir * len);
                    }
                }
                (false, None) => self.status = "Click the first point, then type a length".into(),
            },
            ToolKind::Rectangle => match parse_dims_mm(&typed) {
                Some(size) => self.create_rect(at, at + size),
                None => self.status = format!("Could not read “{typed}” as W x H in mm"),
            },
            ToolKind::Ellipse => match parse_dims_mm(&typed) {
                Some(r) => self.create_ellipse(at, r),
                None => self.status = format!("Could not read “{typed}” as RX x RY in mm"),
            },
            ToolKind::Line => self.line_typed(&typed, at),
            ToolKind::Dart => self.dart_typed(&typed),
            ToolKind::Notch => self.notch_typed(&typed),
            _ => {}
        }
    }

    fn select_tool(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        cursor: DVec2,
        origin: DVec2,
    ) {
        let pick = view.world_len(6.0);
        let additive = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if response.clicked() {
            let item = self
                .doc
                .pattern()
                .hit_test(cursor, pick)
                .map(|h| self.sel_item(h));
            self.doc.select_click(item, additive);
        }

        if response.drag_started_by(egui::PointerButton::Primary) {
            let drag = if let Some((edge, index)) = self.handle_at(view, origin) {
                Drag::Handle { edge, index }
            } else if let Some(line) = self.line_part_at(view, origin) {
                Drag::Line(line)
            } else {
                match self
                    .doc
                    .pattern()
                    .hit_test(origin, pick)
                    .map(|h| self.sel_item(h))
                {
                    Some(SelItem::Vertex(v)) => {
                        if !self.doc.selection.contains(SelItem::Vertex(v)) {
                            self.doc.select([SelItem::Vertex(v)]);
                        }
                        let anchor_pos = self.doc.pattern().vertex_world(v).unwrap_or(origin);
                        Drag::Vertices {
                            ids: self.doc.selection.vertices(),
                            anchor: v,
                            grab: anchor_pos - origin,
                        }
                    }
                    Some(SelItem::Piece(p)) => {
                        if !self.doc.selection.contains(SelItem::Piece(p)) {
                            self.doc.select([SelItem::Piece(p)]);
                        }
                        Drag::Pieces(self.doc.selection.pieces())
                    }
                    Some(SelItem::Line(l)) => {
                        self.doc.select([SelItem::Line(l)]);
                        Drag::Line(self.whole_line_drag(l, origin))
                    }
                    _ => Drag::BoxSelect { start: origin },
                }
            };
            self.tools.drag = Some(drag);
        }

        if !response.dragged_by(egui::PointerButton::Primary) {
            if response.drag_stopped() {
                if let Some(Drag::BoxSelect { start }) = self.tools.drag.clone() {
                    self.box_select(start, cursor, additive);
                }
            }
            return;
        }
        let d = response.drag_delta() * view.ppp;
        let d_world = DVec2::new(f64::from(d.x), -f64::from(d.y)) / self.camera2d.pixels_per_metre;
        match self.tools.drag.clone() {
            Some(Drag::Pieces(ids)) if d_world != DVec2::ZERO => {
                let _ = self
                    .doc
                    .execute(&PatternCommand::TranslatePieces(ids, d_world));
            }
            Some(Drag::Vertices { ids, anchor, grab }) => {
                let Some(piece) = self.doc.pattern().vertex(anchor).map(|v| v.piece) else {
                    return;
                };
                let target = self.snap_cursor(ui, view, cursor + grab, &[piece]).point;
                let Some(now) = self.doc.pattern().vertex_world(anchor) else {
                    return;
                };
                let delta = target - now;
                if delta.length() > 1e-12 {
                    let _ = self.doc.execute(&PatternCommand::MoveVertices(ids, delta));
                }
            }
            Some(Drag::Handle { edge, index }) => self.drag_handle(ui, view, edge, index, cursor),
            Some(Drag::Line(d)) => {
                let target = self.snap_cursor(ui, view, cursor + d.grab, &[]).point;
                self.drag_line(d, target);
            }
            _ => {}
        }
    }

    fn box_select(&mut self, a: DVec2, b: DVec2, additive: bool) {
        let (min, max) = (a.min(b), a.max(b));
        let p = self.doc.pattern();
        let inside: Vec<SelItem> = p
            .pieces()
            .filter(|(id, _)| {
                let bb = p.piece_bounds(*id);
                !bb.is_empty() && bb.min.cmpge(min).all() && bb.max.cmple(max).all()
            })
            .map(|(id, _)| SelItem::Piece(id))
            .collect();
        if additive {
            let mut s = self.doc.selection.clone();
            inside.into_iter().for_each(|i| s.add(i));
            self.doc.select(s.iter());
        } else {
            self.doc.select(inside);
        }
    }

    /// Curve control points of selected pieces, in world space:
    /// (edge, index, endpoint it hangs from, control point).
    fn handles(&self) -> Vec<(EdgeId, usize, DVec2, DVec2)> {
        let p = self.doc.pattern();
        let mut out = Vec::new();
        for piece in self.doc.selection.pieces() {
            let Some(t) = p.piece(piece).map(|x| x.transform) else {
                continue;
            };
            for e in p.piece_edges(piece) {
                let Some(curve) = p.edge_curve(e) else {
                    continue;
                };
                let (a, b) = (t.apply_point(curve.start()), t.apply_point(curve.end()));
                match curve {
                    Curve2::Quad { c, .. } => out.push((e, 0, (a + b) * 0.5, t.apply_point(c))),
                    Curve2::Cubic { c1, c2, .. } => {
                        out.push((e, 0, a, t.apply_point(c1)));
                        out.push((e, 1, b, t.apply_point(c2)));
                    }
                    Curve2::Line { .. } => {}
                }
            }
        }
        out
    }

    fn handle_at(&self, view: &View, world: DVec2) -> Option<(EdgeId, usize)> {
        let r = view.world_len(7.0);
        self.handles()
            .into_iter()
            .map(|(e, i, _, c)| (c.distance(world), e, i))
            .filter(|(d, ..)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e, i)| (e, i))
    }

    fn drag_handle(
        &mut self,
        ui: &egui::Ui,
        view: &View,
        edge: EdgeId,
        index: usize,
        cursor: DVec2,
    ) {
        let p = self.doc.pattern();
        let Some(e) = p.edge(edge) else { return };
        let Some(t) = p.piece(e.piece).map(|x| x.transform) else {
            return;
        };
        let target = self.snap_cursor(ui, view, cursor, &[e.piece]).point;
        let local = t.inverse().apply_point(target);
        let shape = match (e.shape, index) {
            (EdgeShape::Quad { .. }, _) => EdgeShape::Quad { c: local },
            (EdgeShape::Cubic { c2, .. }, 0) => EdgeShape::Cubic { c1: local, c2 },
            (EdgeShape::Cubic { c1, .. }, _) => EdgeShape::Cubic { c1, c2: local },
            (EdgeShape::Line, _) => return,
        };
        let _ = self.doc.execute(&PatternCommand::SetEdgeShape(edge, shape));
    }

    fn polygon_tool(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        view: &View,
        hover: Snapped,
    ) {
        if response.double_clicked() {
            self.finish_polygon();
            return;
        }
        if response.clicked() {
            let closes = self.tools.polygon.len() >= 3
                && self.tools.polygon[0].distance(hover.point) <= view.world_len(8.0);
            if closes {
                self.finish_polygon();
            } else if self
                .tools
                .polygon
                .last()
                .is_none_or(|l| l.distance(hover.point) > 1e-6)
            {
                self.tools.polygon.push(hover.point);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter))
            && self.tools.typed.is_empty()
            && self.tools.polygon.len() >= 3
        {
            self.finish_polygon();
        }
    }

    fn finish_polygon(&mut self) {
        let pts = std::mem::take(&mut self.tools.polygon);
        if pts.len() < 3 {
            self.status = "A piece needs at least 3 points".into();
            return;
        }
        let origin = pts[0];
        let local: Vec<DVec2> = pts.iter().map(|p| *p - origin).collect();
        let name = self.next_piece_name();
        let cmd = PatternCommand::CreatePolygon {
            name,
            points: local,
            transform: Transform2::from_translation(origin),
        };
        self.create(cmd);
    }

    fn shape_tool(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        hover: Snapped,
        start: DVec2,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.tools.drag = Some(Drag::Shape { start });
        }
        if response.drag_stopped() {
            if let Some(Drag::Shape { start }) = self.tools.drag.take() {
                let end = hover.point;
                match self.tools.kind {
                    ToolKind::Rectangle => self.create_rect(start, end),
                    _ => {
                        let mut r = (end - start).abs();
                        if ui.input(|i| i.modifiers.shift) {
                            r = DVec2::splat(r.max_element());
                        }
                        self.create_ellipse(start, r);
                    }
                }
            }
        }
    }

    fn create_rect(&mut self, a: DVec2, b: DVec2) {
        let (min, size) = (a.min(b), (b - a).abs());
        if size.min_element() < 1e-3 {
            return;
        }
        let name = self.next_piece_name();
        self.create(PatternCommand::CreateRectangle {
            name,
            size,
            transform: Transform2::from_translation(min),
        });
    }

    fn create_ellipse(&mut self, centre: DVec2, radii: DVec2) {
        if radii.min_element() < 1e-3 {
            return;
        }
        let name = self.next_piece_name();
        self.create(PatternCommand::CreateEllipse {
            name,
            radii,
            transform: Transform2::from_translation(centre),
        });
    }

    fn create(&mut self, cmd: PatternCommand) {
        match self.doc.execute(&cmd) {
            Ok(changes) => self
                .doc
                .select(changes.pieces.into_iter().map(SelItem::Piece)),
            Err(e) => self.status = format!("Could not create piece: {e}"),
        }
    }

    fn next_piece_name(&self) -> String {
        format!("Piece {}", self.doc.pattern().piece_count() + 1)
    }

    fn bend_tool(&mut self, response: &egui::Response, view: &View, cursor: DVec2, origin: DVec2) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.tools.drag = match self.doc.pattern().hit_test(origin, view.world_len(8.0)) {
                Some(Hit::Edge(edge, _)) => Some(Drag::Bend { edge }),
                Some(Hit::Line(l)) => {
                    self.doc.select([SelItem::Line(l)]);
                    Some(Drag::Line(crate::drafting::LineDrag::bend(l)))
                }
                _ => None,
            };
        }
        if let Some(Drag::Line(d)) = self.tools.drag
            && response.dragged_by(egui::PointerButton::Primary)
        {
            self.drag_line(d, cursor);
        }
        if let Some(Drag::Bend { edge }) = self.tools.drag.clone() {
            if response.dragged_by(egui::PointerButton::Primary) {
                let p = self.doc.pattern();
                let (Some(e), Some(curve)) = (p.edge(edge), p.edge_curve(edge)) else {
                    return;
                };
                let Some(t) = p.piece(e.piece).map(|x| x.transform) else {
                    return;
                };
                let shape =
                    ops::quad_through(curve.start(), curve.end(), t.inverse().apply_point(cursor));
                let _ = self.doc.execute(&PatternCommand::SetEdgeShape(edge, shape));
            }
        }
    }

    /// Rotate (radians, counter-clockwise) or mirror the selected pieces
    /// about the centre of their combined bounds, as one undo step.
    /// The edge under `cursor` as a seam side starting at its nearer end.
    fn sew_side_at(&self, view: &View, cursor: DVec2) -> Option<SeamSegment> {
        match self.doc.pattern().hit_test(cursor, view.world_len(8.0)) {
            Some(Hit::Edge(edge, u)) => Some(if u <= 0.5 {
                SeamSegment {
                    edge,
                    u0: 0.0,
                    u1: 1.0,
                }
            } else {
                SeamSegment {
                    edge,
                    u0: 1.0,
                    u1: 0.0,
                }
            }),
            _ => None,
        }
    }

    fn sew_tool(&mut self, ui: &egui::Ui, response: &egui::Response, view: &View, cursor: DVec2) {
        let step = if response.hovered() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.tools.sew.finish_side()
        } else if response.clicked() {
            let Some(side) = self.sew_side_at(view, cursor) else {
                self.status = "Click on an edge to sew".into();
                return;
            };
            let extend = ui.input(|i| i.modifiers.shift);
            self.tools.sew.click(side, extend)
        } else {
            return;
        };
        self.apply_sew_step(step);
    }

    pub(crate) fn apply_sew_step(&mut self, step: SewStep) {
        match step {
            SewStep::Picking if self.tools.sew_mode == SewMode::Partial => {
                self.status = self.tools.partial_hint().into();
            }
            SewStep::Picking => {
                let d = &self.tools.sew;
                self.status = match (d.on_b, d.side_a.len(), d.side_b.len()) {
                    (false, n, _) if n > 0 => format!(
                        "First side: {n} edge(s) · Shift-click adds more · click or Enter to end the side"
                    ),
                    (true, n, 0) => format!(
                        "First side: {n} edge(s) · now click the edge(s) to sew it to, near the matching end"
                    ),
                    (true, _, m) => format!(
                        "Second side: {m} edge(s) · Shift-click adds more · click or Enter to sew"
                    ),
                    _ => String::new(),
                };
            }
            SewStep::Refused(why) => self.status = why.into(),
            SewStep::Sew(side_a, side_b) => {
                let cmd = PatternCommand::AddSeam {
                    side_a: side_a.clone(),
                    side_b: side_b.clone(),
                    reversed: false,
                };
                let before = self.doc.pattern().seams().count();
                match self.doc.execute(&cmd) {
                    Ok(_) => {
                        let p = self.doc.pattern();
                        let mirrored = p.seams().count() > before + 1;
                        let la = p.seam_side_length(&side_a);
                        let lb = p.seam_side_length(&side_b);
                        self.status = format!(
                            "Sewn {}:{}: {} to {} (difference {}){}",
                            side_a.len(),
                            side_b.len(),
                            fmt_mm(la),
                            fmt_mm(lb),
                            fmt_mm((la - lb).abs()),
                            if mirrored { " · mirrored too" } else { "" }
                        );
                        self.tools.selected_seam = self
                            .doc
                            .pattern()
                            .seams()
                            .filter(|(_, s)| s.side_a == side_a && s.side_b == side_b)
                            .last()
                            .map(|s| s.0);
                    }
                    Err(e) => self.status = format!("Could not sew: {e}"),
                }
            }
        }
    }

    pub fn transform_selection(&mut self, rotate: f64, mirror: bool) {
        let p = self.doc.pattern();
        let pieces = self.doc.selection.pieces();
        let bounds = pieces
            .iter()
            .map(|&id| p.piece_bounds(id))
            .fold(oxy_math::Aabb2::EMPTY, oxy_math::Aabb2::union);
        if bounds.is_empty() {
            return;
        }
        let c = bounds.center();
        let list: Vec<(PieceId, Transform2)> = pieces
            .iter()
            .filter_map(|&id| {
                let t = p.piece(id)?.transform;
                Some((
                    id,
                    if mirror {
                        t.mirrored_about(c)
                    } else {
                        t.rotated_about(c, rotate)
                    },
                ))
            })
            .collect();
        let _ = self.doc.execute(&PatternCommand::SetTransforms(list));
    }

    // ------------------------------------------------------------------
    // Overlays
    // ------------------------------------------------------------------

    /// Draw piece annotations, handles, previews, snap markers and labels.
    pub fn canvas_overlay(&self, ui: &egui::Ui, view: &View) {
        let painter = ui.painter().with_clip_rect(view.rect);
        self.draw_seams(&painter, view);
        self.draw_annotations(&painter, view);
        self.draw_lines(&painter, view);
        self.draw_links(&painter, view);
        self.draw_handles(&painter, view);
        self.draw_tool_preview(&painter, view);
    }

    /// Canvas position `at` metres along a seam side.
    fn side_point(&self, side: &[SeamSegment], at: f64) -> Option<DVec2> {
        let p = self.doc.pattern();
        let (edge, u) = p.point_on_side(side, at)?;
        let t = p.piece(p.edge(edge)?.piece)?.transform;
        Some(t.apply_point(p.point_on_edge(edge, u)?))
    }

    /// Lines between points that will meet: the ends, matched notches
    /// (solid) and `extra` fractions of the first side.
    fn draw_guides(
        &self,
        painter: &egui::Painter,
        view: &View,
        seam: &oxy_pattern::Seam,
        extra: &[f64],
        color: Color32,
    ) {
        for ([a, b], notch) in crate::notches::guides(self.doc.pattern(), seam, extra) {
            let (Some(a), Some(b)) = (
                self.side_point(&seam.side_a, a),
                self.side_point(&seam.side_b, b),
            ) else {
                continue;
            };
            let ends = [view.to_screen(a), view.to_screen(b)];
            if notch {
                painter.line_segment(ends, Stroke::new(1.5, color));
            } else {
                painter.extend(egui::Shape::dashed_line(
                    &ends,
                    Stroke::new(1.0, color),
                    6.0,
                    4.0,
                ));
            }
        }
    }

    /// Canvas polyline of one seam segment.
    fn segment_polyline(&self, seg: &SeamSegment, view: &View) -> Vec<Pos2> {
        let p = self.doc.pattern();
        let (Some(e), Some(curve)) = (p.edge(seg.edge), p.edge_curve(seg.edge)) else {
            return Vec::new();
        };
        let Some(piece) = p.piece(e.piece) else {
            return Vec::new();
        };
        let len = curve.length();
        (0..=24)
            .map(|k| {
                let u = seg.u0 + (seg.u1 - seg.u0) * f64::from(k) / 24.0;
                let local = curve.eval(curve.t_at_length(u * len));
                view.to_screen(piece.transform.apply_point(local))
            })
            .collect()
    }

    /// Seams: both sides in the seam's colour, with dashed connectors
    /// between matching points (start, middle, end).
    fn draw_seams(&self, painter: &egui::Painter, view: &View) {
        let p = self.doc.pattern();
        for (i, (id, seam)) in p.seams().enumerate() {
            let seam = self.tools.preview(id, seam);
            let selected = self.tools.selected_seam == Some(id);
            let color = SEAM_COLORS[i % SEAM_COLORS.len()];
            for seg in crate::garment::seams::directed(seam) {
                let pts = self.segment_polyline(&seg, view);
                crate::garment::seams::paint_segment(
                    painter,
                    pts,
                    color,
                    selected,
                    self.tools.sew_mode == SewMode::Inspect,
                );
            }
            // Matching marks: always on the selected seam, on all seams while
            // sewing, otherwise none (they would clutter drafting).
            if selected {
                let color = color.gamma_multiply(0.9);
                self.draw_guides(painter, view, seam, &[0.25, 0.5, 0.75], color);
            } else if self.workspace == crate::app::Workspace::Sewing
                || self.tools.kind == ToolKind::Notch
            {
                self.draw_guides(painter, view, seam, &[0.5], color.gamma_multiply(0.55));
            }
        }
        // Sew tool: the hovered edge, and the first side picked so far.
        if self.tools.sew_mode == SewMode::Partial {
            let preview = self.tools.partial_preview();
            if !preview.side_b.is_empty() {
                self.draw_guides(painter, view, &preview, &[0.5], theme::GOOD);
            }
            self.tools
                .paint_partial(painter, |s| self.segment_polyline(&s, view));
        } else if self.tools.kind == ToolKind::Sew && self.tools.sew_mode == SewMode::Whole {
            if let Some(e) = self.tools.hover_edge {
                let seg = SeamSegment::whole(e);
                let pts = self.segment_polyline(&seg, view);
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(3.0, theme::ACCENT.gamma_multiply(0.6)),
                ));
            }
            // Picked sides: the first in the accent, the second in green;
            // a dot marks where each segment starts.
            let d = &self.tools.sew;
            let mut last = None;
            for (segs, color) in [(&d.side_a, theme::ACCENT), (&d.side_b, theme::GOOD)] {
                for seg in segs {
                    let pts = self.segment_polyline(seg, view);
                    if let Some(start) = pts.first().copied() {
                        painter.circle_filled(start, 5.0, color);
                    }
                    last = pts.last().copied().or(last);
                    painter.add(egui::Shape::line(pts, Stroke::new(4.0, color)));
                }
            }
            if let Some(end) = last {
                painter.extend(egui::Shape::dashed_line(
                    &[end, view.to_screen(self.tools.cursor_world)],
                    Stroke::new(1.2, if d.on_b { theme::GOOD } else { theme::ACCENT }),
                    6.0,
                    4.0,
                ));
            }
        }
    }

    fn draw_annotations(&self, painter: &egui::Painter, view: &View) {
        let p = self.doc.pattern();
        let thin = Stroke::new(1.0, theme::TEXT);
        for (id, piece) in p.pieces() {
            let t = piece.transform;
            // Seam allowance: dashed offset of each edge that has one,
            // walked in outline (counter-clockwise) order so it lies outside.
            for oe in &piece.outline {
                let (Some(e), Some(curve)) = (p.edge(oe.edge), p.edge_curve(oe.edge)) else {
                    continue;
                };
                let Some(w) = e.seam_allowance.filter(|w| *w > 0.0) else {
                    continue;
                };
                let curve = if oe.reversed { curve.reversed() } else { curve };
                let off = offset_polyline(&curve.flatten(view.world_len(0.5).max(1e-5)), w);
                let pts: Vec<Pos2> = off
                    .iter()
                    .map(|q| view.to_screen(t.apply_point(*q)))
                    .collect();
                painter.extend(egui::Shape::dashed_line(
                    &pts,
                    Stroke::new(1.0, theme::TEXT_DIM),
                    5.0,
                    3.0,
                ));
            }
            // Notches: short ticks pointing into the piece.
            for oe in &piece.outline {
                let (Some(e), Some(curve)) = (p.edge(oe.edge), p.edge_curve(oe.edge)) else {
                    continue;
                };
                for n in &e.notches {
                    let len = curve.length();
                    let tpar = curve.t_at_length(n.u * len);
                    let at = t.apply_point(curve.eval(tpar));
                    let mut tangent = t.apply_vector(curve.tangent(tpar));
                    if oe.reversed {
                        tangent = -tangent;
                    }
                    let inward = if t.mirrored {
                        DVec2::new(tangent.y, -tangent.x)
                    } else {
                        DVec2::new(-tangent.y, tangent.x)
                    };
                    let a = view.to_screen(at);
                    let b = view.to_screen(at + inward * view.world_len(7.0));
                    painter.line_segment([a, b], Stroke::new(1.5, theme::TEXT));
                }
            }
            // Grainline (double arrow) and name at the piece centre.
            let bb = p.piece_bounds(id);
            if bb.is_empty() {
                continue;
            }
            let c = bb.center();
            let local_dir = DVec2::new(-piece.grain_angle.sin(), piece.grain_angle.cos());
            let dir = t.apply_vector(local_dir).normalize_or(DVec2::Y);
            let half = bb.size().min_element() * 0.3;
            let (a, b) = (
                view.to_screen(c - dir * half),
                view.to_screen(c + dir * half),
            );
            painter.line_segment([a, b], thin);
            for (tip, back) in [(b, a), (a, b)] {
                let v = (back - tip).normalized() * 7.0;
                let side = egui::vec2(-v.y, v.x) * 0.45;
                painter.line_segment([tip, tip + v + side], thin);
                painter.line_segment([tip, tip + v - side], thin);
            }
            let name_pos = view.to_screen(c) + egui::vec2(8.0, 0.0);
            painter.text(
                name_pos,
                egui::Align2::LEFT_CENTER,
                &piece.name,
                egui::FontId::proportional(12.0),
                theme::TEXT,
            );
        }
    }

    /// Dashed outline around the mirrors that follow the selected pieces, and
    /// rings around the points that follow the selected ones.
    fn draw_links(&self, painter: &egui::Painter, view: &View) {
        let p = self.doc.pattern();
        let stroke = Stroke::new(1.5, theme::ACCENT);
        let mut pieces = std::collections::BTreeSet::new();
        for item in self.doc.selection.iter() {
            pieces.extend(match item {
                SelItem::Piece(id) => Some(id),
                SelItem::Vertex(id) => p.vertex(id).map(|v| v.piece),
                SelItem::Line(id) => p.line(id).map(|l| l.piece),
                _ => None,
            });
            if let SelItem::Vertex(id) = item
                && let Some(at) = p.twin_vertex(id).and_then(|t| p.vertex_world(t))
            {
                painter.circle_stroke(view.to_screen(at), 6.0, stroke);
            }
        }
        for twin in pieces.iter().filter_map(|&id| p.twin_piece(id)) {
            if pieces.contains(&twin) {
                continue;
            }
            let mut pts: Vec<Pos2> = p
                .outline_polygon(twin, view.world_len(0.5).max(1e-5))
                .into_iter()
                .map(|q| view.to_screen(q))
                .collect();
            pts.extend(pts.first().copied());
            painter.extend(egui::Shape::dashed_line(&pts, stroke, 7.0, 5.0));
        }
    }

    fn draw_handles(&self, painter: &egui::Painter, view: &View) {
        for (_, _, anchor, c) in self.handles() {
            let (a, h) = (view.to_screen(anchor), view.to_screen(c));
            painter.line_segment([a, h], Stroke::new(1.0, HANDLE_COLOR.gamma_multiply(0.7)));
            painter.circle(h, 4.0, theme::CANVAS, Stroke::new(1.5, HANDLE_COLOR));
        }
    }

    fn draw_tool_preview(&self, painter: &egui::Painter, view: &View) {
        let pen = Stroke::new(1.5, PREVIEW_COLOR);
        let hover = self.tools.hover;
        let mut label: Option<String> = None;

        match (&self.tools.drag, self.tools.kind) {
            (Some(Drag::BoxSelect { start }), _) => {
                let r = egui::Rect::from_two_pos(
                    view.to_screen(*start),
                    view.to_screen(self.tools.cursor_world),
                );
                painter.rect(
                    r,
                    0.0,
                    SNAP_COLOR.gamma_multiply(0.12),
                    Stroke::new(1.0, SNAP_COLOR),
                    egui::StrokeKind::Inside,
                );
            }
            (Some(Drag::Shape { start }), kind) => {
                let end = hover.map_or(self.tools.cursor_world, |h| h.point);
                if kind == ToolKind::Rectangle {
                    let r = egui::Rect::from_two_pos(view.to_screen(*start), view.to_screen(end));
                    painter.rect_stroke(r, 0.0, pen, egui::StrokeKind::Middle);
                    let s = (end - *start).abs();
                    label = Some(format!("{} × {}", fmt_mm(s.x), fmt_mm(s.y)));
                } else {
                    let r = (end - *start).abs();
                    let pts: Vec<Pos2> = (0..=64)
                        .map(|i| {
                            let a = f64::from(i) / 64.0 * std::f64::consts::TAU;
                            view.to_screen(*start + DVec2::new(r.x * a.cos(), r.y * a.sin()))
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts, pen));
                    label = Some(format!("radii {} × {}", fmt_mm(r.x), fmt_mm(r.y)));
                }
            }
            (_, ToolKind::Polygon) if !self.tools.polygon.is_empty() => {
                let mut pts: Vec<Pos2> = self
                    .tools
                    .polygon
                    .iter()
                    .map(|q| view.to_screen(*q))
                    .collect();
                for q in &pts {
                    painter.circle_filled(*q, 3.0, PREVIEW_COLOR);
                }
                if let (Some(h), Some(&last)) = (hover, self.tools.polygon.last()) {
                    pts.push(view.to_screen(h.point));
                    let d = h.point - last;
                    label = Some(format!(
                        "{}  {:.1}°",
                        fmt_mm(d.length()),
                        d.y.atan2(d.x).to_degrees()
                    ));
                }
                painter.add(egui::Shape::line(pts, pen));
            }
            (_, ToolKind::Line) => label = self.line_preview(painter, view),
            (_, ToolKind::Dart) => label = self.dart_preview(painter, view),
            (_, ToolKind::Notch) => label = self.notch_preview(painter, view),
            (None, ToolKind::Select) => {
                if let Some(e) = self.tools.hover_edge
                    && let Some(len) = self.doc.pattern().edge_length(e)
                {
                    label = Some(fmt_mm(len));
                }
            }
            _ => {}
        }

        if !self.tools.typed.is_empty() {
            label = Some(format!("{} mm  (Enter to apply)", self.tools.typed));
        }

        // Snap marker.
        if let Some(h) = hover
            && (self.tools.kind.draws()
                || matches!(
                    self.tools.drag,
                    Some(Drag::Vertices { .. } | Drag::Handle { .. } | Drag::Line(_))
                ))
        {
            let s = view.to_screen(h.point);
            let stroke = Stroke::new(1.5, SNAP_COLOR);
            match h.kind {
                SnapKind::Vertex(_) | SnapKind::LineEnd(_) => {
                    painter.rect_stroke(
                        egui::Rect::from_center_size(s, egui::vec2(10.0, 10.0)),
                        0.0,
                        stroke,
                        egui::StrokeKind::Middle,
                    );
                }
                SnapKind::Midpoint(_) => {
                    let d = 6.0;
                    painter.add(egui::Shape::closed_line(
                        vec![
                            s + egui::vec2(0.0, -d),
                            s + egui::vec2(d, 0.0),
                            s + egui::vec2(0.0, d),
                            s + egui::vec2(-d, 0.0),
                        ],
                        stroke,
                    ));
                }
                SnapKind::OnEdge(..) => {
                    painter.circle_stroke(s, 5.0, stroke);
                }
                SnapKind::Grid => {
                    painter
                        .line_segment([s - egui::vec2(5.0, 0.0), s + egui::vec2(5.0, 0.0)], stroke);
                    painter
                        .line_segment([s - egui::vec2(0.0, 5.0), s + egui::vec2(0.0, 5.0)], stroke);
                }
                SnapKind::Free => {}
            }
        }

        if let (Some(text), Some(h)) = (label, hover) {
            let galley =
                painter.layout_no_wrap(text, egui::FontId::monospace(12.0), Color32::WHITE);
            let last = view.rect.right_bottom() - galley.size() - egui::vec2(6.0, 6.0);
            let pos = (view.to_screen(h.point) + egui::vec2(14.0, 14.0)).min(last);
            let r = egui::Rect::from_min_size(pos, galley.size()).expand(3.0);
            painter.rect_filled(r, 3.0, LABEL_BG);
            painter.galley(pos, galley, Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(edge: u64) -> SeamSegment {
        // Arena ids are opaque; build a few distinct ones through a pattern.
        let mut p = oxy_pattern::Pattern::new();
        let mut rec = oxy_pattern::Recorder::new(&mut p);
        let piece =
            ops::create_rectangle(&mut rec, "r", DVec2::new(0.1, 0.1), Transform2::IDENTITY)
                .unwrap();
        let edges = rec.pattern().piece_edges(piece);
        SeamSegment::whole(edges[edge as usize])
    }

    #[test]
    fn sew_draft_one_to_one_is_two_clicks() {
        let mut d = SewDraft::default();
        assert_eq!(d.click(seg(0), false), SewStep::Picking);
        assert!(d.on_b);
        assert_eq!(
            d.click(seg(2), false),
            SewStep::Sew(vec![seg(0)], vec![seg(2)])
        );
        assert!(!d.is_active());
    }

    #[test]
    fn sew_draft_shift_collects_several_edges_per_side() {
        let mut d = SewDraft::default();
        assert_eq!(d.click(seg(0), true), SewStep::Picking);
        assert_eq!(d.click(seg(1), false), SewStep::Picking); // ends side A with 2 edges
        assert_eq!(d.click(seg(2), true), SewStep::Picking);
        assert_eq!(
            d.finish_side(),
            SewStep::Sew(vec![seg(0), seg(1)], vec![seg(2)])
        );
    }

    #[test]
    fn sew_draft_refuses_reused_edges_and_empty_sides() {
        let mut d = SewDraft::default();
        assert_eq!(d.finish_side(), SewStep::Picking);
        assert!(!d.on_b, "an empty first side does not end");
        d.click(seg(0), false);
        assert!(matches!(d.click(seg(0), false), SewStep::Refused(_)));
        assert_eq!(
            d.finish_side(),
            SewStep::Picking,
            "an empty second side does not sew"
        );
    }

    #[test]
    fn parses_lengths_and_dimensions_in_mm() {
        assert_eq!(parse_length_mm("150"), Some(0.15));
        assert_eq!(parse_length_mm(" 12.5 "), Some(0.0125));
        assert_eq!(parse_length_mm("0"), None);
        assert_eq!(parse_length_mm("abc"), None);
        assert_eq!(parse_dims_mm("300x200"), Some(DVec2::new(0.3, 0.2)));
        assert_eq!(parse_dims_mm("300 * 200"), Some(DVec2::new(0.3, 0.2)));
        assert_eq!(parse_dims_mm("250"), Some(DVec2::new(0.25, 0.25)));
        assert_eq!(parse_dims_mm("1x2x3"), None);
        assert_eq!(parse_dims_mm("x"), None);
    }

    #[test]
    fn view_roundtrip() {
        let view = View {
            rect: egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0)),
            ppp: 2.0,
            camera: oxy_render::Camera2d {
                center: DVec2::new(0.1, 0.2),
                pixels_per_metre: 1500.0,
            },
            size_px: DVec2::new(800.0, 600.0),
        };
        let w = DVec2::new(0.3, -0.05);
        assert!((view.to_world(view.to_screen(w)) - w).length() < 1e-6);
        assert!((view.world_len(10.0) - 20.0 / 1500.0).abs() < 1e-12);
    }

    #[test]
    fn mm_format() {
        assert_eq!(fmt_mm(0.1234), "123.4 mm");
    }
}
