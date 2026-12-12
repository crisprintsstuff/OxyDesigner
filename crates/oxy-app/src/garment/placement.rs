//! Paused placement. The drag previews rest geometry on the GPU. Only
//! release changes the document, so cancelling never touches undo or pins.

use super::*;
use egui::{Pos2, Rect, Stroke};
use oxy_doc::{Document, PatternCommand};
use oxy_math::glam::DQuat;
use oxy_pattern::Arrangement;

const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

#[derive(Debug)]
pub(super) struct Drag {
    axis: usize,
    pivot: Vec3,
    tool: Tool3d,
    start: Pos2,
    amount: f32,
    original: Vec<(PieceId, Arrangement)>,
}

impl Drag {
    fn offset(&self) -> Vec3 {
        if self.tool == Tool3d::Move {
            AXES[self.axis] * self.amount
        } else {
            Vec3::ZERO
        }
    }

    fn changes(&self) -> Vec<(PieceId, Arrangement)> {
        let rotation = if self.tool == Tool3d::Rotate {
            DQuat::from_axis_angle(AXES[self.axis].as_dvec3(), self.amount.into())
        } else {
            DQuat::IDENTITY
        };
        self.original
            .iter()
            .map(|&(id, a)| {
                (
                    id,
                    a.transformed(self.pivot.as_dvec3(), rotation, self.offset().as_dvec3()),
                )
            })
            .collect()
    }
}

// Screen basis vectors in points per world metre at the selected pivot.
// Use the same ellipse for drawing, hit testing and angle measurement.
struct Handles {
    center: Pos2,
    basis: [egui::Vec2; 3],
    size: f32,
    rotate: bool,
}

impl Handles {
    fn new(camera: &OrbitCamera, rect: Rect, pivot: Vec3, rotate: bool) -> Option<Self> {
        let view = camera.view();
        let depth = if camera.orthographic {
            camera.distance
        } else {
            -view.transform_point3(pivot).z
        };
        if depth <= 0.001 {
            return None;
        }
        let scale = rect.height() / (2.0 * depth * (camera.fov_y * 0.5).tan());
        let basis = AXES.map(|axis| {
            let d = view.transform_vector3(axis);
            egui::vec2(d.x, -d.y) * scale
        });
        let center = project(camera.view_projection(rect.aspect_ratio()), rect, pivot)?;
        Some(Self {
            center,
            basis,
            size: scale,
            rotate,
        })
    }

    fn path(&self, i: usize) -> Vec<Pos2> {
        let c = self.center;
        if !self.rotate {
            let axis = self.basis[i];
            if axis.length() < self.size * 0.1 {
                return vec![];
            }
            let dir = axis.normalized();
            return vec![c + dir * 10., c + dir * 72.];
        }
        let u = self.basis[(i + 1) % 3];
        let v = self.basis[(i + 2) % 3];
        if u.rot90().dot(v).abs() < 0.08 * self.size * self.size {
            return vec![];
        }
        (0..=64)
            .map(|n| {
                let (s, t) = (std::f32::consts::TAU * n as f32 / 64.).sin_cos();
                c + (u * t + v * s) * (62. / self.size)
            })
            .collect()
    }

    fn hit(&self, pos: Pos2) -> Option<usize> {
        let mut best = 8.;
        let mut hit = None;
        for i in 0..3 {
            for line in self.path(i).windows(2) {
                let d = line[1] - line[0];
                let t = ((pos - line[0]).dot(d) / d.length_sq()).clamp(0., 1.);
                let dist = (line[0] + d * t).distance(pos);
                if dist < best {
                    best = dist;
                    hit = Some(i);
                }
            }
        }
        hit
    }

    fn amount(&self, i: usize, start: Pos2, pos: Pos2) -> f32 {
        if !self.rotate {
            let axis = self.basis[i];
            return (pos - start).dot(axis) / axis.length_sq();
        }
        let angle = |p: Pos2| {
            let d = p - self.center;
            let u = self.basis[(i + 1) % 3];
            let v = self.basis[(i + 2) % 3];
            u.rot90().dot(d).atan2(d.rot90().dot(v))
        };
        let delta = angle(pos) - angle(start);
        delta.sin().atan2(delta.cos())
    }
}

impl Garment {
    fn handles(&self, camera: &OrbitCamera, rect: Rect, doc: &Document) -> Option<Handles> {
        if self.running || !self.can_select() || !matches!(self.tool, Tool3d::Move | Tool3d::Rotate)
        {
            return None;
        }
        let pivot = if let Some(d) = &self.placement {
            d.pivot
        } else {
            let bounds = self.selected_bounds(&doc.selection.pieces());
            if bounds.is_empty() {
                return None;
            }
            bounds.center()
        };
        Handles::new(camera, rect, pivot, self.tool == Tool3d::Rotate)
    }

    pub fn cancel_placement(&mut self) {
        self.placement = None;
    }

    pub fn placement_input(
        &mut self,
        response: &egui::Response,
        camera: &OrbitCamera,
        rect: Rect,
        doc: &mut Document,
    ) -> Result<bool, oxy_doc::DocError> {
        let Some(handles) = self.handles(camera, rect, doc) else {
            self.placement = None;
            return Ok(false);
        };
        let (origin, shift, cancel) = response.ctx.input(|i| {
            (
                i.pointer.press_origin(),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Escape) || !i.focused,
            )
        });
        let primary = egui::PointerButton::Primary;
        if !shift
            && response.drag_started_by(primary)
            && let Some(start) = origin
            && let Some(axis) = handles.hit(start)
        {
            let ids = doc.selection.pieces();
            let original = self
                .frame
                .iter()
                .flat_map(|f| &f.pieces)
                .filter(|id| self.shown(**id) && ids.contains(id))
                .filter_map(|&id| doc.pattern().piece(id).map(|p| (id, p.arrangement)))
                .collect();
            self.placement = Some(Drag {
                axis,
                pivot: self.selected_bounds(&ids).center(),
                tool: self.tool,
                start,
                amount: 0.,
                original,
            });
        }
        let Some(d) = &mut self.placement else {
            return Ok(response.clicked()
                && response
                    .interact_pointer_pos()
                    .and_then(|p| handles.hit(p))
                    .is_some());
        };
        if cancel || d.tool != self.tool {
            response.ctx.stop_dragging();
            self.placement = None;
            return Ok(true);
        }
        if let Some(pos) = response.interact_pointer_pos() {
            d.amount = handles.amount(d.axis, d.start, pos);
        }
        if response.drag_stopped_by(primary) {
            let drag = self.placement.take().expect("active placement");
            if drag.amount.abs() > 1e-6 && drag.amount.is_finite() {
                doc.execute(&PatternCommand::SetArrangements(drag.changes()))?;
                doc.end_interaction();
            }
        } else if !response.dragged_by(primary) {
            self.placement = None;
        }
        Ok(true)
    }

    pub fn paint_handles(
        &self,
        painter: &egui::Painter,
        camera: &OrbitCamera,
        rect: Rect,
        doc: &Document,
    ) {
        let Some(mut h) = self.handles(camera, rect, doc) else {
            return;
        };
        if let Some(d) = &self.placement {
            h.center += h.basis[d.axis] * d.offset()[d.axis];
            let text = if h.rotate {
                format!("{:.1}°", d.amount.to_degrees())
            } else {
                format!("{:.1} mm", 1000. * d.amount)
            };
            painter.text(
                h.center + egui::vec2(12., 14.),
                egui::Align2::LEFT_TOP,
                text,
                egui::FontId::monospace(14.),
                theme::TEXT,
            );
        }
        let active = self
            .placement
            .as_ref()
            .map(|d| d.axis)
            .or_else(|| painter.ctx().pointer_hover_pos().and_then(|p| h.hit(p)));
        for (i, color) in theme::AXIS_COLORS.into_iter().enumerate() {
            let path = h.path(i);
            let Some(&end) = path.last() else { continue };
            let width = if active == Some(i) { 4. } else { 2.5 };
            painter.add(egui::Shape::line(
                path.clone(),
                Stroke::new(width + 2., theme::CANVAS),
            ));
            painter.add(egui::Shape::line(path, Stroke::new(width, color)));
            if !h.rotate {
                painter.circle(end, 10., color, Stroke::new(1.5, theme::CANVAS));
                painter.text(
                    end,
                    egui::Align2::CENTER_CENTER,
                    ["X", "Y", "Z"][i],
                    egui::FontId::monospace(13.),
                    theme::CANVAS,
                );
            }
        }
        painter.circle(h.center, 5., theme::TEXT, Stroke::new(2., theme::CANVAS));
    }

    // Preview the actual arrangement, even when the paused mesh has settled.
    // The worker snapshot and the export buffer remain untouched.
    pub fn preview_placement(
        &mut self,
        pattern: &Pattern,
        viewport: &mut Viewport3d,
        queue: &oxy_render::wgpu::Queue,
    ) {
        if self.placement.is_none() && !self.previewed {
            return;
        }
        self.previewed = self.placement.is_some();
        let Some(frame) = &self.frame else {
            return;
        };
        let changes = self
            .placement
            .as_ref()
            .map(Drag::changes)
            .unwrap_or_default();
        for ((&id, &handle), mesh) in frame.pieces.iter().zip(&self.handles).zip(&self.export) {
            if let Some((_, a)) = changes.iter().find(|(p, _)| *p == id)
                && let Some(p) = pattern.piece(id)
            {
                let positions =
                    drape::place_points(p.transform, *a, mesh.uvs.iter().map(|v| v.as_dvec2()));
                if let Ok(preview) = TriMesh::from_positions(positions, mesh.triangles.clone()) {
                    viewport.update_vertices(queue, handle, &preview.positions, &preview.normals);
                }
            } else if !self.previewed {
                viewport.update_vertices(queue, handle, &mesh.positions, &mesh.normals);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_handles_measure_metres_and_radians_in_both_projections() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800., 600.));
        for orthographic in [false, true] {
            let camera = OrbitCamera {
                yaw: 0.,
                pitch: 0.,
                orthographic,
                ..Default::default()
            };
            let mut h = Handles::new(&camera, rect, camera.target, false).expect("visible pivot");
            let start = h.center + egui::vec2(62., 0.);
            let end = h.center - egui::vec2(0., 62.);
            assert_eq!(h.hit(start), Some(0));
            assert_eq!(h.hit(end), Some(1));
            assert!(h.path(2).is_empty());
            let moved = start + egui::vec2(h.size * 0.1, 20.);
            assert!((h.amount(0, start, moved) - 0.1).abs() < 1e-5);
            h.rotate = true;
            assert_eq!(h.hit(start), Some(2));
            assert!((h.amount(2, start, end) - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        }
    }
}
