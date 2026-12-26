//! Moving the avatar's joints by hand, in the 3D view or by number. The
//! document changes when a drag or a typed value ends, so cancelling never
//! touches undo, pins or the drape.

use eframe::egui::{self, Pos2, Rect, Stroke};
use oxy_avatar::{Joint, Landmarks};
use oxy_doc::PatternCommand;
use oxy_math::Vec3;
use oxy_mesh::TriMesh;
use oxy_render::OrbitCamera;

use crate::app::OxyApp;
use crate::garment::{Tool3d, project, view_ray};
use crate::theme;

const PICK_RADIUS: f32 = 12.0;

/// State of the Joints tool.
#[derive(Debug)]
pub(crate) struct JointEditor {
    selected: Option<Joint>,
    /// Move the joint on the other side too.
    both: bool,
    /// Where the pointer took hold, on the view plane through the joint.
    held: Option<Vec3>,
    /// Moved joints that are not in the document yet.
    edit: Option<Landmarks>,
}

impl Default for JointEditor {
    fn default() -> Self {
        Self {
            selected: None,
            both: true,
            held: None,
            edit: None,
        }
    }
}

impl JointEditor {
    /// The 3D view is hidden; numbers can still be typed.
    pub(crate) fn cancel_drag(&mut self) {
        if self.held.is_some() {
            self.cancel();
        }
    }

    pub(crate) fn cancel(&mut self) {
        self.held = None;
        self.edit = None;
    }
}

/// Joint under the pointer. In a side view joints overlap: the selected one
/// wins, then the one nearest to the viewer.
fn pick(
    joints: &Landmarks,
    selected: Option<Joint>,
    camera: &OrbitCamera,
    rect: Rect,
    pos: Pos2,
) -> Option<Joint> {
    let view_projection = camera.view_projection(rect.aspect_ratio());
    let view = camera.view();
    let under = |j: &Joint| {
        project(view_projection, rect, joints.get(*j))
            .is_some_and(|p| p.distance(pos) <= PICK_RADIUS)
    };
    let towards_viewer = |j: &Joint| view.transform_point3(joints.get(*j)).z;
    selected.filter(under).or_else(|| {
        Joint::ALL
            .into_iter()
            .filter(under)
            .max_by(|a, b| towards_viewer(a).total_cmp(&towards_viewer(b)))
    })
}

/// Point under the pointer on the plane through `at` that faces the camera.
fn on_view_plane(camera: &OrbitCamera, rect: Rect, at: Vec3, pos: Pos2) -> Option<Vec3> {
    let normal = camera.view().inverse().transform_vector3(Vec3::Z);
    let (origin, dir) = view_ray(camera, rect, pos);
    let slope = dir.dot(normal);
    (slope.abs() > 1e-4).then(|| origin + dir * ((at - origin).dot(normal) / slope))
}

impl OxyApp {
    /// The joints as shown: with the edit in progress, if any.
    fn shown_joints(&self) -> Option<Landmarks> {
        let body = self.body()?;
        Some(self.joints.edit.unwrap_or(*body.landmarks()))
    }

    /// Joints of the placeholder are part of the program, not the project.
    pub(crate) fn can_edit_joints(&self) -> bool {
        self.doc.pattern().scene().avatar.is_some()
    }

    fn commit_joints(&mut self) {
        self.joints.held = None;
        let Some(edit) = self.joints.edit.take() else {
            return;
        };
        if self.body().is_some_and(|b| *b.landmarks() == edit) {
            return;
        }
        if let Err(why) = edit.check() {
            self.status = format!("Joint not moved: {why}");
            return;
        }
        let place = |app: &Self| -> Vec<_> {
            app.doc
                .pattern()
                .pieces()
                .map(|(_, p)| p.arrangement)
                .collect()
        };
        let before = place(self);
        self.status.clear();
        self.run(PatternCommand::SetLandmarks(edit));
        if self.status.is_empty() {
            let after = place(self);
            let moved = after.iter().zip(&before).filter(|(a, b)| a != b);
            self.status = match moved.count() {
                0 => "Joint moved".into(),
                1 => "Joint moved · 1 piece followed".into(),
                n => format!("Joint moved · {n} pieces followed"),
            };
        }
    }

    /// Pointer input in the 3D view. Returns whether the tool used it.
    pub(crate) fn joints_input(&mut self, response: &egui::Response, rect: Rect) -> bool {
        if self.garment.tool != Tool3d::Joints {
            return false;
        }
        let Some(shown) = self.shown_joints() else {
            return false;
        };
        let camera = &self.camera3d;
        let (origin, shift, cancel) = response.ctx.input(|i| {
            (
                i.pointer.press_origin(),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Escape) || !i.focused,
            )
        });
        let primary = egui::PointerButton::Primary;
        let at = |pos| pick(&shown, self.joints.selected, camera, rect, pos);
        if response.clicked() {
            let hit = response.interact_pointer_pos().and_then(at);
            self.joints.selected = hit;
            return hit.is_some();
        }
        if !shift
            && response.drag_started_by(primary)
            && let Some(start) = origin
            && let Some(joint) = at(start)
        {
            self.joints.held = on_view_plane(camera, rect, shown.get(joint), start);
            self.joints.selected = Some(joint);
        }
        let (Some(from), Some(joint)) = (self.joints.held, self.joints.selected) else {
            return false;
        };
        if cancel {
            response.ctx.stop_dragging();
            self.joints.cancel();
            return true;
        }
        if let Some(body) = self.body()
            && let Some(pos) = response.interact_pointer_pos()
            && let Some(to) = on_view_plane(&self.camera3d, rect, from, pos)
        {
            let old = body.landmarks();
            let to = old.get(joint) + (to - from);
            self.joints.edit = Some(old.moved(joint, to, self.joints.both));
        }
        if response.drag_stopped_by(primary) {
            self.commit_joints();
        } else if !response.dragged_by(primary) {
            self.joints.cancel();
        }
        true
    }

    pub(crate) fn paint_joints(&self, painter: &egui::Painter, rect: Rect) {
        if self.garment.tool != Tool3d::Joints {
            return;
        }
        let (Some(shown), Some(body)) = (self.shown_joints(), self.body()) else {
            return;
        };
        let camera = &self.camera3d;
        let view_projection = camera.view_projection(rect.aspect_ratio());
        let at = |j| project(view_projection, rect, shown.get(j));
        let hovered = painter
            .ctx()
            .pointer_hover_pos()
            .filter(|p| rect.contains(*p) && self.joints.held.is_none())
            .and_then(|p| pick(&shown, self.joints.selected, camera, rect, p));
        let bad = shown.check().err();
        let bone = if bad.is_some() {
            theme::WARN
        } else {
            theme::TEXT
        };
        for (a, b) in Joint::BONES {
            if let (Some(a), Some(b)) = (at(a), at(b)) {
                painter.line_segment([a, b], Stroke::new(4.0, theme::CANVAS));
                painter.line_segment([a, b], Stroke::new(1.5, bone));
            }
        }
        let twin = self
            .joints
            .selected
            .and_then(Joint::twin)
            .filter(|_| self.joints.both);
        for joint in Joint::ALL {
            let Some(p) = at(joint) else { continue };
            let selected = self.joints.selected == Some(joint);
            let radius = if selected || hovered == Some(joint) {
                7.0
            } else {
                5.0
            };
            let fill = if selected { theme::ACCENT } else { theme::TEXT };
            painter.circle(p, radius, fill, Stroke::new(2.0, theme::CANVAS));
            if twin == Some(joint) {
                painter.circle_stroke(p, radius + 2.5, Stroke::new(1.5, theme::ACCENT));
            }
        }
        if let Some(joint) = hovered.or(self.joints.selected)
            && let Some(p) = at(joint)
        {
            let by = shown.get(joint).distance(body.landmarks().get(joint));
            let mut text = joint.label().to_owned();
            if by > 5e-4 {
                text += &format!(" · {:.0} mm", by * 1000.0);
            }
            if let Some(why) = bad {
                text += &format!(" · {why}");
            }
            let font = egui::FontId::proportional(11.5);
            let size = painter
                .layout_no_wrap(text.clone(), font, theme::TEXT)
                .size();
            let last = rect.right_bottom() - size - egui::vec2(12.0, 8.0);
            let corner = (p + egui::vec2(14.0, 10.0)).min(last);
            theme::view_badge(painter, corner, &text);
        }
    }

    /// Measurements and joints of the avatar, in the Simulate inspector.
    pub(crate) fn body_properties(&mut self, ui: &mut egui::Ui) {
        let editable = self.can_edit_joints();
        let editing = self.garment.tool == Tool3d::Joints;
        theme::heading(ui, "Body");
        let Some(shown) = self.shown_joints() else {
            theme::caption(
                ui,
                "No body found in this mesh. Place its joints to measure it and \
                 hang pieces from its parts.",
            );
            if ui.button("Place joints").clicked() {
                self.place_joints();
            }
            ui.separator();
            return;
        };
        if let Some(m) = self.body().map(oxy_avatar::Body::measurements) {
            let cm = |v: f32| format!("{:.0} cm", v * 100.0);
            theme::caption(
                ui,
                format!(
                    "Height {} · chest {} · waist {}\nhips {} · arm {}",
                    cm(m.height),
                    cm(m.chest),
                    cm(m.waist),
                    cm(m.hips),
                    cm(m.arm)
                ),
            );
        }
        if editing {
            let mut typing = false;
            if let Some(joint) = self.joints.selected {
                ui.label(egui::RichText::new(joint.label()).color(theme::TEXT));
                let mut to = shown.get(joint);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for (axis, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                        ui.label(egui::RichText::new(name).color(theme::TEXT_DIM));
                        let mut cm = to[axis] * 100.0;
                        let value = egui::DragValue::new(&mut cm).speed(0.1).max_decimals(1);
                        let r = ui.add(value.suffix(" cm"));
                        typing |= r.dragged() || r.has_focus();
                        if r.changed() {
                            to[axis] = cm / 100.0;
                            // From the document, so `both` mirrors the whole move once.
                            self.joints.edit = self
                                .body()
                                .map(|b| b.landmarks().moved(joint, to, self.joints.both));
                        }
                    }
                });
            } else {
                theme::caption(
                    ui,
                    "Drag a joint into the middle of the limb. Check it from the front and the side.",
                );
            }
            if !typing && self.joints.held.is_none() {
                self.commit_joints();
            }
            ui.horizontal_wrapped(|ui| {
                if theme::chip(ui, "Both sides", self.joints.both, true)
                    .on_hover_text("Mirror each move to the joint on the other side")
                    .clicked()
                {
                    self.joints.both = !self.joints.both;
                }
                if ui
                    .button("Find from shape")
                    .on_hover_text("Measure all joints on the mesh again, replacing these")
                    .clicked()
                {
                    self.find_joints();
                }
            });
        } else if editable && ui.button("Adjust joints").clicked() {
            self.garment.running = false;
            self.garment.tool = Tool3d::Joints;
        }
        ui.separator();
    }

    fn avatar_mesh(&self) -> Option<TriMesh> {
        let a = self.doc.pattern().scene().avatar.as_ref()?;
        TriMesh::from_positions(a.positions.to_vec(), a.triangles.to_vec()).ok()
    }

    /// Start from average proportions on a mesh that was not recognised.
    fn place_joints(&mut self) {
        match self
            .avatar_mesh()
            .as_ref()
            .and_then(Landmarks::by_proportions)
        {
            Some(l) => {
                self.garment.running = false;
                self.garment.tool = Tool3d::Joints;
                self.run(PatternCommand::SetLandmarks(l));
                self.status = "Drag each joint into place, then hang pieces from the body".into();
            }
            None => self.status = "This mesh has no height to place joints on".into(),
        }
    }

    fn find_joints(&mut self) {
        match self.avatar_mesh().as_ref().and_then(Landmarks::measure) {
            Some(l) => {
                self.joints.edit = Some(l);
                self.commit_joints();
            }
            None => self.status = "No body found in this mesh, joints not changed".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front() -> (OrbitCamera, Rect) {
        let camera = OrbitCamera {
            yaw: 0.0,
            pitch: 0.0,
            target: Vec3::Y,
            distance: 3.0,
            ..Default::default()
        };
        (
            camera,
            Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0)),
        )
    }

    #[test]
    fn a_joint_follows_the_pointer_at_its_own_depth() {
        let l = Landmarks::placeholder();
        for orthographic in [false, true] {
            let (mut camera, rect) = front();
            camera.orthographic = orthographic;
            let vp = camera.view_projection(rect.aspect_ratio());
            let from = l.get(Joint::LeftElbow);
            let to = from + Vec3::new(0.03, -0.05, 0.0);
            let screen = |p| project(vp, rect, p).unwrap();
            assert_eq!(
                pick(&l, None, &camera, rect, screen(from)),
                Some(Joint::LeftElbow)
            );
            let held = on_view_plane(&camera, rect, from, screen(from)).unwrap();
            let now = on_view_plane(&camera, rect, held, screen(to)).unwrap();
            assert!((from + (now - held)).distance(to) < 1e-4, "{now} {held}");
        }
    }

    #[test]
    fn overlapping_joints_pick_the_selected_then_the_nearest() {
        let l = Landmarks::placeholder();
        let (mut camera, rect) = front();
        // From the avatar's left, its left hip hides the right one.
        camera.yaw = std::f32::consts::FRAC_PI_2;
        camera.orthographic = true;
        let vp = camera.view_projection(rect.aspect_ratio());
        let at = project(vp, rect, l.get(Joint::LeftHip)).unwrap();
        let hip = |selected| pick(&l, selected, &camera, rect, at);
        let near = if camera.eye().x > 0.0 {
            Joint::LeftHip
        } else {
            Joint::RightHip
        };
        assert_eq!(hip(None), Some(near));
        assert_eq!(hip(near.twin()), near.twin());
        assert_eq!(hip(Some(Joint::Neck)), Some(near));
        assert_eq!(pick(&l, None, &camera, rect, Pos2::new(5.0, 5.0)), None);
    }
}
