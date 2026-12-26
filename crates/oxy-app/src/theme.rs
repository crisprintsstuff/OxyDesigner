//! Oxy family theme, shared with OxyCharacter and OxyBrush.
//!
//! Colours, spacing, corner radii and widget painters for the editor chrome.
//! The tokens match OxyCharacter's `theme.rs` (dark slate workspace with a
//! terracotta accent, Roboto UI type), so the apps read as one family; see
//! ADR-0007. This module depends only on egui.
//!
//! Icons are original geometry drawn in [`paint_icon`]; no icon font or
//! third-party artwork. The proportional typeface is Roboto (Apache-2.0),
//! bundled under `assets/fonts/` (see `assets/PROVENANCE.md`). egui's
//! built-in monospace stays as the numeric face and as a glyph fallback.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Pos2, Rect, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, WidgetText, epaint::Shadow,
};

/// Gap between floating cards, in logical pixels.
pub const GAP: f32 = 6.0;
/// Corner radius of panels and cards.
pub const RADIUS: u8 = 6;
/// Corner radius of buttons, fields and rows.
pub const RADIUS_SM: u8 = 4;
/// Width of the vertical tool rail.
pub const RAIL_WIDTH: f32 = 42.0;

// Same values as OxyCharacter's workspace palette.
const CANVAS_RGB: [u8; 3] = [18, 22, 30];
const BAR_RGB: [u8; 3] = [25, 30, 39];
const TOOL_RGB: [u8; 3] = [22, 27, 35];
const PANEL_RGB: [u8; 3] = [25, 30, 39];
const WIDGET_RGB: [u8; 3] = [32, 39, 49];
const WIDGET_HOVER_RGB: [u8; 3] = [43, 51, 64];
const BORDER_RGB: [u8; 3] = [51, 62, 76];
const TEXT_RGB: [u8; 3] = [224, 229, 236];
const TEXT_DIM_RGB: [u8; 3] = [165, 175, 191];
const TEXT_FAINT_RGB: [u8; 3] = [124, 134, 150];
const ACCENT_RGB: [u8; 3] = [224, 122, 79];
const GOOD_RGB: [u8; 3] = [141, 202, 169];
const WARN_RGB: [u8; 3] = [232, 178, 92];
const ROW_RGB: [u8; 3] = [33, 40, 50];

const fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Window background behind the panels (the gutters).
pub const CANVAS: Color32 = rgb(CANVAS_RGB);
/// Top bar and status bar.
pub const BAR: Color32 = rgb(BAR_RGB);
/// Contextual tool-options bar (a step darker than the menu bar).
pub const TOOL_BAR: Color32 = rgb(TOOL_RGB);
/// Vertical icon rail.
pub const RAIL: Color32 = rgb(BAR_RGB);
/// Cards and dialogs.
pub const PANEL: Color32 = rgb(PANEL_RGB);
/// Inputs, chips, thumbnail wells.
pub const WIDGET: Color32 = rgb(WIDGET_RGB);
/// Hover fill for wells and rows.
pub const WIDGET_HOVER: Color32 = rgb(WIDGET_HOVER_RGB);
/// Hairline borders.
pub const BORDER: Color32 = rgb(BORDER_RGB);
/// Primary text.
pub const TEXT: Color32 = rgb(TEXT_RGB);
/// Secondary text.
pub const TEXT_DIM: Color32 = rgb(TEXT_DIM_RGB);
/// Disabled and hint text.
pub const TEXT_FAINT: Color32 = rgb(TEXT_FAINT_RGB);
/// Selection, slider fill, active pill.
pub const ACCENT: Color32 = rgb(ACCENT_RGB);
/// "Running" / OK status.
pub const GOOD: Color32 = rgb(GOOD_RGB);
/// World X, Y and Z handles over the shaded garment.
pub const AXIS_COLORS: [Color32; 3] = [
    rgb([255, 112, 107]),
    rgb([113, 228, 161]),
    rgb([108, 180, 255]),
];
/// Warnings (pattern problems, unmeshed pieces).
pub const WARN: Color32 = rgb(WARN_RGB);
/// Selected list row (muted accent, not a solid pill).
pub const ROW_SELECTED: Color32 = rgb(ROW_RGB);

/// Clear colour of the 3D viewport, sRGB 0–1 (OxyCharacter's viewport).
pub const VIEWPORT_BG_SRGB: [f32; 3] = [32.0 / 255.0, 40.0 / 255.0, 54.0 / 255.0];
/// Background of the 2D pattern canvas, sRGB 0–1 (a step darker).
pub const CANVAS_BG_SRGB: [f32; 3] = [24.0 / 255.0, 30.0 / 255.0, 40.0 / 255.0];

/// Colour for the wgpu views. The views' output reaches the screen as
/// display (sRGB-encoded) values, so theme colours are passed through as they
/// are; converting them to linear first would show them far too dark.
pub fn render_rgba(srgb: [f32; 3], alpha: f32) -> [f32; 4] {
    [srgb[0], srgb[1], srgb[2], alpha]
}

/// [`render_rgba`] of an egui colour.
pub fn render_of(c: Color32) -> [f32; 4] {
    let f = |v: u8| f32::from(v) / 255.0;
    [f(c.r()), f(c.g()), f(c.b()), f(c.a())]
}

/// egui colour of an sRGB 0–1 triple.
pub fn color_of(srgb: [f32; 3]) -> Color32 {
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(b(srgb[0]), b(srgb[1]), b(srgb[2]))
}

const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");

/// Install Roboto and the dark visuals. Call once, not every frame.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts
        .font_data
        .insert("roboto".to_owned(), Arc::new(FontData::from_static(ROBOTO)));
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .expect("proportional family")
        .insert(0, "roboto".to_owned());
    // Monospace stays egui's built-in face; Roboto covers glyphs it lacks.
    fonts
        .families
        .get_mut(&FontFamily::Monospace)
        .expect("monospace family")
        .push("roboto".to_owned());
    ctx.set_fonts(fonts);

    ctx.global_style_mut(|s| {
        s.text_styles.insert(
            TextStyle::Small,
            FontId::new(11.0, FontFamily::Proportional),
        );
        s.text_styles
            .insert(TextStyle::Body, FontId::new(13.0, FontFamily::Proportional));
        s.text_styles.insert(
            TextStyle::Button,
            FontId::new(13.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Heading,
            FontId::new(15.0, FontFamily::Proportional),
        );
        s.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(12.0, FontFamily::Monospace),
        );
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(8.0, 3.0);
        s.spacing.slider_width = 140.0;
        s.spacing.interact_size = Vec2::new(36.0, 18.0);
        s.spacing.menu_margin = Margin::same(6);
        s.spacing.window_margin = Margin::same(12);
        s.spacing.slider_rail_height = 3.0;
    });
    ctx.set_visuals(visuals());
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = CANVAS;
    v.faint_bg_color = Color32::from_rgb(30, 36, 46);
    v.code_bg_color = CANVAS;
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    round(&mut v.widgets.noninteractive, RADIUS_SM);

    v.widgets.inactive.bg_fill = WIDGET;
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    round(&mut v.widgets.inactive, RADIUS_SM);

    v.widgets.hovered.bg_fill = WIDGET_HOVER;
    v.widgets.hovered.weak_bg_fill = WIDGET_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.linear_multiply(0.65));
    v.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    round(&mut v.widgets.hovered, RADIUS_SM);

    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.45);
    v.widgets.active.weak_bg_fill = v.widgets.active.bg_fill;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    round(&mut v.widgets.active, RADIUS_SM);

    v.widgets.open.bg_fill = WIDGET;
    v.widgets.open.weak_bg_fill = WIDGET;
    v.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT);
    v.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    round(&mut v.widgets.open, RADIUS_SM);

    v.selection.bg_fill = ACCENT.linear_multiply(0.45);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(RADIUS_SM);
    v.window_shadow = Shadow {
        offset: [0, 6],
        blur: 18,
        spread: 0,
        color: Color32::from_black_alpha(90),
    };
    v.popup_shadow = v.window_shadow;
    v.slider_trailing_fill = true;
    v
}

fn round(w: &mut egui::style::WidgetVisuals, radius: u8) {
    w.corner_radius = CornerRadius::same(radius);
}

/// Full-width bar used by the menu, tool options and status strips.
pub fn bar_frame(fill: Color32) -> Frame {
    Frame::NONE
        .fill(fill)
        .inner_margin(Margin::symmetric(10, 5))
}

/// Rounded inspector card. `height` is the outer size, including the border.
pub fn card<R>(ui: &mut Ui, height: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::empty());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(RADIUS), PANEL);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(8.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(inner);
    add(&mut child)
}

/// Card heading in the inspector style.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).strong().size(12.5).color(TEXT));
}

/// Small dim caption.
pub fn caption(ui: &mut Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text).size(11.5).color(TEXT_DIM));
}

/// Colours of the brand mark's outer ring every 15°, counter-clockwise from
/// +x. The stops at 45° and 225° lie in the split. Keep both tables in step
/// with `tools/release/make_icon.py`, which draws the app icon.
const MARK_OUTER: [[u8; 3]; 24] = [
    [44, 152, 154],
    [66, 195, 192],
    [76, 216, 206],
    [76, 216, 206],
    [50, 156, 169],
    [75, 183, 188],
    [112, 210, 212],
    [168, 238, 234],
    [200, 254, 248],
    [158, 233, 232],
    [132, 222, 223],
    [104, 206, 208],
    [73, 176, 181],
    [41, 143, 156],
    [35, 130, 139],
    [35, 130, 139],
    [50, 136, 146],
    [38, 112, 126],
    [34, 122, 130],
    [41, 161, 162],
    [54, 210, 195],
    [43, 178, 173],
    [29, 117, 127],
    [36, 124, 133],
];
/// The same for the inner ring.
const MARK_INNER: [[u8; 3]; 24] = [
    [56, 146, 155],
    [42, 131, 140],
    [44, 130, 140],
    [44, 130, 140],
    [42, 182, 173],
    [32, 147, 152],
    [32, 120, 132],
    [24, 105, 121],
    [24, 102, 112],
    [24, 106, 119],
    [28, 111, 122],
    [28, 118, 131],
    [42, 149, 157],
    [58, 184, 180],
    [77, 221, 209],
    [77, 221, 209],
    [38, 118, 128],
    [50, 134, 144],
    [70, 164, 172],
    [98, 198, 196],
    [122, 217, 217],
    [144, 227, 224],
    [106, 205, 205],
    [84, 179, 181],
];

/// Blend the brand mark's colour stops at `angle` radians from +x, y up.
fn mark_color(stops: &[[u8; 3]; 24], angle: f32) -> Color32 {
    let t = angle.to_degrees().rem_euclid(360.0) / 15.0;
    let i = t as usize % 24;
    let (a, b) = (stops[i], stops[(i + 1) % 24]);
    let mix = |k: usize| egui::lerp(f32::from(a[k])..=f32::from(b[k]), t.fract()).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

/// The OxyDesigner mark: a teal double ring split along a diagonal.
pub fn brand_mark(painter: &egui::Painter, rect: Rect) {
    const STEPS: usize = 24;
    /// Ring boundaries and half the split's width, in outer radii.
    const MIDDLE: f32 = 0.752;
    const INNER: f32 = 0.527;
    const HALF_GAP: f32 = 0.079;
    let center = rect.center();
    let radius = rect.width().min(rect.height()) / 2.0;
    for (stops, from, to) in [(&MARK_OUTER, MIDDLE, 1.0f32), (&MARK_INNER, INNER, MIDDLE)] {
        let mid = (from + to) / 2.0;
        // Keep the split visible at menu bar size.
        let gap = (HALF_GAP.max(1.5 / radius) / mid).min(0.5).asin();
        for start in [45f32.to_radians(), 225f32.to_radians()] {
            let (a, b) = (start + gap, start + std::f32::consts::PI - gap);
            let path = (0..=STEPS)
                .map(|i| {
                    let t = egui::lerp(a..=b, i as f32 / STEPS as f32);
                    center + Vec2::new(t.cos(), -t.sin()) * (radius * mid)
                })
                .collect();
            let stroke = egui::epaint::PathStroke::new_uv(radius * (to - from), move |_, p| {
                mark_color(stops, (center.y - p.y).atan2(p.x - center.x))
            });
            painter.add(egui::epaint::PathShape::line(path, stroke));
        }
    }
}

/// Original geometric icons. Drawn to fit `rect`; no third-party artwork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Select,
    Polygon,
    Rectangle,
    Ellipse,
    AddPoint,
    Bend,
    /// Needle and stitches.
    Sew,
    /// Four-way arrows: grab and drag cloth.
    /// A crease: a dashed line across cloth.
    Line,
    /// A wedge cut into an edge.
    Dart,
    /// A mark on an edge, pointing into the cloth.
    Notch,
    Grab,
    Pin,
    Play,
    Pause,
    Reset,
    Undo,
    Redo,
    Frame,
    /// A pattern piece outline.
    Pattern,
    /// Fabric swatch with a folded corner.
    Fabric,
    /// Figure: arrangement around the avatar.
    Avatar,
    Mesh,
}

#[cfg(test)]
impl Icon {
    pub const ALL: [Icon; 22] = [
        Icon::Select,
        Icon::Polygon,
        Icon::Rectangle,
        Icon::Ellipse,
        Icon::AddPoint,
        Icon::Bend,
        Icon::Sew,
        Icon::Line,
        Icon::Dart,
        Icon::Notch,
        Icon::Grab,
        Icon::Pin,
        Icon::Play,
        Icon::Pause,
        Icon::Reset,
        Icon::Undo,
        Icon::Redo,
        Icon::Frame,
        Icon::Pattern,
        Icon::Fabric,
        Icon::Avatar,
        Icon::Mesh,
    ];
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let p = |x: f32, y: f32| c + Vec2::new(x * s, y * s);
    let line = |a: Pos2, b: Pos2| {
        painter.line_segment([a, b], stroke);
    };
    match icon {
        Icon::Select => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(-0.22, -0.34),
                    p(0.22, 0.04),
                    p(0.02, 0.06),
                    p(0.12, 0.32),
                    p(0.04, 0.35),
                    p(-0.06, 0.1),
                    p(-0.22, 0.22),
                ],
                stroke,
            ));
        }
        Icon::Polygon => {
            let pts = vec![p(-0.3, 0.28), p(-0.18, -0.3), p(0.3, -0.12), p(0.2, 0.3)];
            painter.add(egui::Shape::closed_line(pts.clone(), stroke));
            for q in pts {
                painter.circle_filled(q, 1.8, color);
            }
        }
        Icon::Rectangle => {
            let r = Rect::from_center_size(c, Vec2::new(s * 0.66, s * 0.5));
            painter.rect_stroke(r, CornerRadius::same(1), stroke, StrokeKind::Inside);
        }
        Icon::Ellipse => {
            let pts = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    p(0.34 * a.cos(), 0.24 * a.sin())
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
        }
        Icon::AddPoint => {
            line(p(-0.34, 0.2), p(0.34, 0.2));
            painter.circle_filled(p(0.0, 0.2), 3.0, color);
            line(p(0.0, -0.34), p(0.0, -0.06));
            line(p(-0.14, -0.2), p(0.14, -0.2));
        }
        Icon::Bend => {
            let pts = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let x = -0.32 + 0.64 * t;
                    p(x, 0.24 - 0.5 * (1.0 - (2.0 * t - 1.0).powi(2)))
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_filled(p(0.0, -0.26), 2.2, color);
        }
        Icon::Sew => {
            // Needle on a diagonal, eye at the top, then a dashed stitch line.
            line(p(-0.3, 0.3), p(0.2, -0.2));
            painter.circle_stroke(p(0.26, -0.26), s * 0.07, stroke);
            for k in 0..3 {
                let x = -0.34 + k as f32 * 0.22;
                line(p(x, 0.36), p(x + 0.12, 0.36));
            }
        }
        Icon::Line => {
            // Two halves of cloth either side of a dashed crease.
            for y in [-1.0, 1.0] {
                line(p(-0.26, 0.32 * y), p(0.26, 0.32 * y));
            }
            for x in [-0.34, -0.06, 0.22] {
                line(p(x, 0.0), p(x + 0.12, 0.0));
            }
        }
        Icon::Dart => {
            line(p(-0.36, 0.28), p(-0.14, 0.28));
            line(p(-0.14, 0.28), p(0.0, -0.32));
            line(p(0.0, -0.32), p(0.14, 0.28));
            line(p(0.14, 0.28), p(0.36, 0.28));
        }
        Icon::Notch => {
            line(p(-0.36, 0.2), p(-0.12, 0.2));
            line(p(0.12, 0.2), p(0.36, 0.2));
            line(p(-0.12, 0.2), p(0.0, 0.0));
            line(p(0.0, 0.0), p(0.12, 0.2));
            line(p(-0.36, -0.24), p(0.36, -0.24));
        }
        Icon::Grab => {
            let d = 0.32;
            line(p(-d, 0.0), p(d, 0.0));
            line(p(0.0, -d), p(0.0, d));
            for (tip, a, b) in [
                (p(d, 0.0), p(d - 0.1, -0.1), p(d - 0.1, 0.1)),
                (p(-d, 0.0), p(-d + 0.1, -0.1), p(-d + 0.1, 0.1)),
                (p(0.0, d), p(-0.1, d - 0.1), p(0.1, d - 0.1)),
                (p(0.0, -d), p(-0.1, -d + 0.1), p(0.1, -d + 0.1)),
            ] {
                line(tip, a);
                line(tip, b);
            }
        }
        Icon::Pin => {
            painter.circle_stroke(p(0.0, -0.16), s * 0.15, stroke);
            line(p(0.0, -0.01), p(0.0, 0.36));
        }
        Icon::Play => {
            painter.add(egui::Shape::convex_polygon(
                vec![p(-0.2, -0.3), p(0.3, 0.0), p(-0.2, 0.3)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Pause => {
            for x in [-0.14, 0.14] {
                let r = Rect::from_center_size(p(x, 0.0), Vec2::new(s * 0.12, s * 0.56));
                painter.rect_filled(r, CornerRadius::same(1), color);
            }
        }
        Icon::Reset => {
            arc(painter, c, s * 0.32, 0.6, 5.3, stroke);
            let tip = c + Vec2::new(s * 0.32 * 0.6_f32.cos(), s * 0.32 * 0.6_f32.sin());
            painter.line_segment([tip, tip + Vec2::new(-s * 0.16, -s * 0.02)], stroke);
            painter.line_segment([tip, tip + Vec2::new(0.02, s * 0.16)], stroke);
        }
        Icon::Undo => arrow(painter, c, s, -1.0, stroke),
        Icon::Redo => arrow(painter, c, s, 1.0, stroke),
        Icon::Frame => {
            let d = s * 0.28;
            let a = s * 0.14;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let o = Vec2::new(sx * d, sy * d);
                painter.line_segment([c + o, c + o + Vec2::new(-sx * a, 0.0)], stroke);
                painter.line_segment([c + o, c + o + Vec2::new(0.0, sy * -a)], stroke);
            }
        }
        Icon::Pattern => {
            // A bodice-like block with a dashed grainline.
            painter.add(egui::Shape::closed_line(
                vec![
                    p(-0.28, 0.34),
                    p(0.28, 0.34),
                    p(0.28, -0.12),
                    p(0.12, -0.32),
                    p(0.04, -0.22),
                    p(-0.04, -0.22),
                    p(-0.12, -0.32),
                    p(-0.28, -0.12),
                ],
                stroke,
            ));
            line(p(0.0, -0.08), p(0.0, 0.2));
        }
        Icon::Fabric => {
            painter.add(egui::Shape::closed_line(
                vec![
                    p(-0.3, -0.3),
                    p(0.3, -0.3),
                    p(0.3, 0.1),
                    p(0.1, 0.3),
                    p(-0.3, 0.3),
                ],
                stroke,
            ));
            line(p(0.3, 0.1), p(0.1, 0.1));
            line(p(0.1, 0.1), p(0.1, 0.3));
            for k in 0..3 {
                let y = -0.18 + k as f32 * 0.12;
                line(p(-0.2, y), p(0.18, y));
            }
        }
        Icon::Avatar => {
            painter.circle_stroke(p(0.0, -0.24), s * 0.11, stroke);
            line(p(0.0, -0.13), p(0.0, 0.14));
            line(p(-0.26, 0.04), p(0.0, -0.08));
            line(p(0.26, 0.04), p(0.0, -0.08));
            line(p(0.0, 0.14), p(-0.14, 0.36));
            line(p(0.0, 0.14), p(0.14, 0.36));
        }
        Icon::Mesh => {
            let (a, b, cc, d) = (p(-0.3, 0.3), p(0.3, 0.3), p(0.3, -0.3), p(-0.3, -0.3));
            painter.add(egui::Shape::closed_line(vec![a, b, cc, d], stroke));
            line(a, cc);
            line(p(0.0, 0.3), p(0.3, 0.0));
            line(p(-0.3, 0.0), p(0.0, -0.3));
        }
    }
}

fn arrow(painter: &egui::Painter, c: Pos2, s: f32, dir: f32, stroke: Stroke) {
    painter.line_segment(
        [
            c + Vec2::new(-dir * s * 0.28, 0.0),
            c + Vec2::new(dir * s * 0.28, 0.0),
        ],
        stroke,
    );
    let tip = c + Vec2::new(dir * s * 0.28, 0.0);
    painter.line_segment([tip, tip + Vec2::new(-dir * s * 0.16, -s * 0.14)], stroke);
    painter.line_segment([tip, tip + Vec2::new(-dir * s * 0.16, s * 0.14)], stroke);
}

fn arc(painter: &egui::Painter, center: Pos2, radius: f32, start: f32, end: f32, stroke: Stroke) {
    let steps = 14;
    let pts = (0..=steps)
        .map(|i| {
            let t = start + (end - start) * (i as f32 / steps as f32);
            center + Vec2::new(radius * t.cos(), radius * t.sin())
        })
        .collect();
    painter.add(egui::Shape::line(pts, stroke));
}

/// Square icon button. `selected` paints the accent fill used by the rail.
pub fn icon_button(
    ui: &mut Ui,
    icon: Icon,
    tip: impl Into<WidgetText>,
    selected: bool,
    enabled: bool,
) -> egui::Response {
    icon_button_sized(ui, icon, tip, selected, enabled, 32.0)
}

pub fn icon_button_sized(
    ui: &mut Ui,
    icon: Icon,
    tip: impl Into<WidgetText>,
    selected: bool,
    enabled: bool,
    size: f32,
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), sense);
    let bg = if selected && enabled {
        ACCENT
    } else if resp.hovered() && enabled {
        WIDGET_HOVER
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS_SM), bg);
    }
    let color = if !enabled {
        TEXT_FAINT
    } else if selected {
        CANVAS
    } else {
        TEXT
    };
    if resp.has_focus() || selected {
        let stroke = Stroke::new(1.0, if resp.has_focus() { TEXT } else { ACCENT });
        ui.painter().rect_stroke(
            if resp.has_focus() {
                rect
            } else {
                rect.shrink(2.0)
            },
            RADIUS_SM,
            stroke,
            StrokeKind::Inside,
        );
        if selected {
            ui.painter().hline(
                (rect.left() + 6.0)..=(rect.right() - 6.0),
                rect.bottom() - 3.0,
                Stroke::new(1.0, color),
            );
        }
    }
    paint_icon(ui.painter(), rect.shrink(size * 0.22), icon, color);
    let tip = tip.into();
    resp.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, tip.text())
    });
    resp.on_hover_text(tip)
}

pub const WORKSPACE_TAB_WIDTH: f32 = 92.0;

/// Compact workspace tab with the active accent below its label.
pub fn workspace_tab(ui: &mut Ui, label: &str, icon: Icon, selected: bool) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(WORKSPACE_TAB_WIDTH, 30.0), Sense::click());
    let painter = ui.painter();
    if selected || response.hovered() || response.has_focus() {
        let fill = if selected { ROW_SELECTED } else { WIDGET_HOVER };
        let stroke = Stroke::new(1.0, if response.has_focus() { ACCENT } else { BORDER });
        painter.rect(rect, RADIUS_SM, fill, stroke, StrokeKind::Inside);
    }
    if selected {
        painter.hline(
            (rect.left() + 7.0)..=(rect.right() - 7.0),
            rect.bottom() - 1.0,
            Stroke::new(2.0, ACCENT),
        );
    }
    let at = rect.left_center() + Vec2::new(15.0, 0.0);
    paint_icon(
        painter,
        Rect::from_center_size(at, Vec2::splat(15.0)),
        icon,
        if selected { ACCENT } else { TEXT_DIM },
    );
    painter.text(
        rect.left_center() + Vec2::new(27.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        if selected { TEXT } else { TEXT_DIM },
    );
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, label));
    response
}

/// Toggle chip.
pub fn chip(ui: &mut Ui, label: &str, on: bool, enabled: bool) -> egui::Response {
    let w = (label.len() as f32).mul_add(7.0, 16.0).max(28.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), sense);
    let bg = if on && enabled {
        ACCENT
    } else if resp.hovered() && enabled {
        WIDGET_HOVER
    } else {
        WIDGET
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0, if on && enabled { ACCENT } else { BORDER }),
        StrokeKind::Inside,
    );
    let color = if !enabled {
        TEXT_FAINT
    } else if on {
        CANVAS
    } else {
        TEXT
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        color,
    );
    resp
}

/// Inspector list row: optional colour swatch, label on the left, trailing
/// text on the right.
pub fn selectable_row(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    swatch: Option<Color32>,
    label: &str,
    trailing: &str,
    selected: bool,
) -> egui::Response {
    ui.push_id(id, |ui| {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
        if selected {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), ROW_SELECTED);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(5), WIDGET_HOVER);
        }
        let mut x = rect.left() + 8.0;
        if let Some(c) = swatch {
            let r = Rect::from_center_size(egui::pos2(x + 6.0, rect.center().y), Vec2::splat(12.0));
            ui.painter().rect_filled(r, CornerRadius::same(3), c);
            ui.painter().rect_stroke(
                r,
                CornerRadius::same(3),
                Stroke::new(1.0, BORDER),
                StrokeKind::Inside,
            );
            x += 20.0;
        }
        ui.painter().text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.5),
            if selected { Color32::WHITE } else { TEXT },
        );
        if !trailing.is_empty() {
            ui.painter().text(
                rect.right_center() + Vec2::new(-8.0, 0.0),
                egui::Align2::RIGHT_CENTER,
                trailing,
                FontId::proportional(11.0),
                if selected { Color32::WHITE } else { ACCENT },
            );
        }
        if selected {
            ui.painter().vline(
                rect.left() + 1.0,
                (rect.top() + 6.0)..=(rect.bottom() - 6.0),
                Stroke::new(2.0, ACCENT),
            );
        }
        resp
    })
    .inner
}

/// Filled status dot (green when `on`).
pub fn status_dot(ui: &mut Ui, on: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 14.0), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), 4.0, if on { GOOD } else { TEXT_FAINT });
}

/// One-pixel line along the bottom of the current panel.
pub fn hairline(ui: &Ui) {
    let r = ui.max_rect();
    ui.painter().line_segment(
        [r.left_bottom(), r.right_bottom()],
        Stroke::new(1.0, BORDER),
    );
}

/// Darken the edges of a viewport, as OxyCharacter does.
pub fn paint_vignette(painter: &egui::Painter, rect: Rect) {
    let depth = (rect.width().min(rect.height()) * 0.25).min(110.0);
    let edge = Color32::from_black_alpha(140);
    let clear = Color32::TRANSPARENT;
    let r = |min: Pos2, max: Pos2| Rect::from_min_max(min, max);
    shade(
        painter,
        r(
            rect.left_top(),
            egui::pos2(rect.right(), rect.top() + depth),
        ),
        [edge, edge, clear, clear],
    );
    shade(
        painter,
        r(
            egui::pos2(rect.left(), rect.bottom() - depth),
            rect.right_bottom(),
        ),
        [clear, clear, edge, edge],
    );
    shade(
        painter,
        r(
            rect.left_top(),
            egui::pos2(rect.left() + depth, rect.bottom()),
        ),
        [edge, clear, edge, clear],
    );
    shade(
        painter,
        r(
            egui::pos2(rect.right() - depth, rect.top()),
            rect.right_bottom(),
        ),
        [clear, edge, clear, edge],
    );
}

/// Gradient quad; colours are top-left, top-right, bottom-left, bottom-right.
fn shade(painter: &egui::Painter, rect: Rect, [tl, tr, bl, br]: [Color32; 4]) {
    if rect.width() <= 1.0 || rect.height() <= 1.0 {
        return;
    }
    let uv = Pos2::ZERO;
    let v = |pos, color| egui::epaint::Vertex { pos, uv, color };
    let mut mesh = egui::Mesh::default();
    mesh.vertices.extend([
        v(rect.left_top(), tl),
        v(rect.right_top(), tr),
        v(rect.right_bottom(), br),
        v(rect.left_bottom(), bl),
    ]);
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

/// Small rounded label in a view's corner ("3D", "2D pattern").
pub fn view_badge(painter: &egui::Painter, at: Pos2, text: &str) {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.5), TEXT_DIM);
    let r = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(7.0, 3.0));
    painter.rect(
        r,
        CornerRadius::same(RADIUS_SM),
        Color32::from_black_alpha(110),
        Stroke::new(1.0, BORDER),
        StrokeKind::Inside,
    );
    painter.galley(at, galley, TEXT_DIM);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Oxy family tokens must not drift from OxyCharacter's.
    #[test]
    fn palette_matches_the_oxy_family() {
        assert_eq!(ACCENT, Color32::from_rgb(224, 122, 79));
        assert_eq!(CANVAS, Color32::from_rgb(18, 22, 30));
        assert_eq!(PANEL, Color32::from_rgb(25, 30, 39));
        assert_eq!(TEXT, Color32::from_rgb(224, 229, 236));
        // Text stays clearly lighter than the panel it sits on.
        let luma = |c: Color32| {
            0.2126 * f32::from(c.r()) + 0.7152 * f32::from(c.g()) + 0.0722 * f32::from(c.b())
        };
        assert!(luma(TEXT) - luma(PANEL) > 140.0);
    }

    #[test]
    fn render_colours_round_trip() {
        assert_eq!(color_of([1.0, 0.5, 0.0]), Color32::from_rgb(255, 128, 0));
        let c = render_of(ACCENT);
        assert_eq!(color_of([c[0], c[1], c[2]]), ACCENT);
        assert_eq!(render_rgba([0.1, 0.2, 0.3], 0.5), [0.1, 0.2, 0.3, 0.5]);
    }

    #[test]
    fn roboto_file_is_a_font() {
        assert!(ROBOTO.len() > 10_000);
        let tag = &ROBOTO[..4];
        assert!(
            tag == [0x00, 0x01, 0x00, 0x00] || tag == b"true" || tag == b"OTTO",
            "expected a TrueType or OpenType file"
        );
    }

    #[test]
    fn widgets_paint_without_panicking() {
        let ctx = egui::Context::default();
        install(&ctx);
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(!workspace_tab(ui, "Pattern", Icon::Pattern, true).clicked());
            assert!(!chip(ui, "Grid", true, true).clicked());
            assert!(!selectable_row(ui, "front", Some(ACCENT), "Front", "20 mm", true).clicked());
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            for icon in Icon::ALL {
                paint_icon(ui.painter(), rect, icon, TEXT);
            }
            brand_mark(ui.painter(), rect);
            paint_vignette(
                ui.painter(),
                Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0)),
            );
            view_badge(ui.painter(), Pos2::ZERO, "3D");
        });
        output.drop_without_applying_deltas();
    }

    #[test]
    fn brand_mark_matches_the_app_icon() {
        let icon = eframe::icon_data::from_png_bytes(include_bytes!(
            "../../../tools/release/oxydesigner.png"
        ))
        .unwrap();
        for (stops, r) in [(&MARK_OUTER, 0.88f32), (&MARK_INNER, 0.64)] {
            // Away from the split, at the radii `make_icon.py` draws.
            for deg in (0..360)
                .step_by(10)
                .filter(|d| (d % 180 - 45i32).abs() > 14)
            {
                let a = (deg as f32).to_radians();
                let at = |v: f32| (128.0 + 88.0 * r * v) as usize;
                let i = 4 * (at(-a.sin()) * icon.width as usize + at(a.cos()));
                let want = mark_color(stops, a);
                for k in 0..3 {
                    let d = icon.rgba[i + k].abs_diff(want[k]);
                    assert!(
                        d <= 12,
                        "{deg}° at {r}: {:?} {want:?}",
                        &icon.rgba[i..i + 3]
                    );
                }
            }
        }
    }
}
