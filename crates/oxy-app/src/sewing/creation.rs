//! Pick one directed interval per drag. Only the final AddSeam edits the document.
use super::*;
use crate::{canvas_tools::SewStep, garment::seams::paint_segment, theme};

#[derive(Debug, Default)]
pub(crate) struct PartialDraft {
    revision: Option<u64>,
    drag: Option<Drag>,
    hover: Option<EdgeId>,
}

#[derive(Debug)]
struct Drag {
    range: SeamSegment,
    in_3d: bool,
    extend: bool,
}

impl ToolState {
    pub(crate) fn partial_hint(&self) -> &'static str {
        if self.sew.on_b {
            "Drag the matching range in either view, starting at the corresponding end"
        } else {
            "Drag along an edge in 2D or 3D to mark a range"
        }
    }

    pub(crate) fn partial_preview(&self) -> Seam {
        let mut seam = Seam {
            side_a: self.sew.side_a.clone(),
            side_b: self.sew.side_b.clone(),
            reversed: false,
            ease: 0.,
        };
        if let Some(d) = &self.partial.drag {
            if self.sew.on_b {
                seam.side_b.push(d.range);
            } else {
                seam.side_a.push(d.range);
            }
        }
        seam
    }

    pub(crate) fn paint_partial(
        &self,
        painter: &egui::Painter,
        line: impl Fn(SeamSegment) -> Vec<Pos2>,
    ) {
        if let Some(edge) = self.partial.hover {
            let pts = line(SeamSegment::whole(edge));
            if !pts.is_empty() {
                painter.add(egui::Shape::line(
                    pts,
                    egui::Stroke::new(3., theme::TEXT_DIM),
                ));
            }
        }
        let seam = self.partial_preview();
        for (side, color) in [(&seam.side_a, theme::ACCENT), (&seam.side_b, theme::GOOD)] {
            for &s in side {
                paint_segment(painter, line(s), color, true, true);
            }
        }
    }

    fn accept_range(&mut self, drag: Drag) -> SewStep {
        if (drag.range.u0 - drag.range.u1).abs() <= 1e-5 {
            return SewStep::Refused("Drag farther along the edge to give the range a length");
        }
        self.sew.click(drag.range, drag.extend)
    }
}

impl OxyApp {
    pub(crate) fn partial_keys(&mut self, ui: &egui::Ui, focused: bool) {
        self.tools.partial.hover = None;
        if self
            .tools
            .partial
            .revision
            .is_some_and(|r| r != self.doc.revision())
            || (!focused && ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            self.tools.cancel();
            self.status = "Partial sewing cancelled".into();
        } else if !focused
            && self.tools.partial.drag.is_none()
            && self.tools.sew.is_active()
            && ui.input(|i| i.key_pressed(egui::Key::Enter))
        {
            let step = self.tools.sew.finish_side();
            self.finish_partial(step);
        }
    }

    fn finish_partial(&mut self, step: SewStep) {
        if !self.tools.sew.is_active() {
            self.tools.partial = PartialDraft::default();
        }
        self.apply_sew_step(step);
    }

    fn partial_start(
        &self,
        view: Option<View>,
        rect: egui::Rect,
        origin: Pos2,
        pos: Pos2,
    ) -> Option<SeamSegment> {
        // At a corner, break ties by the direction the pointer moved.
        self.doc
            .pattern()
            .edges()
            .filter_map(|(edge, _)| {
                let (_, u0, distance) = self.project_range(edge, 0., view, rect, origin)?;
                if distance > 8. {
                    return None;
                }
                let (_, u1, offset) = self.project_range(edge, 0., view, rect, pos)?;
                Some((
                    SeamSegment { edge, u0, u1 },
                    distance + offset.min(8.) * 0.5,
                ))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|s| s.0)
    }

    /// A miss leaves the drag available for camera navigation.
    pub(crate) fn partial_input(&mut self, response: &egui::Response, view: Option<View>) -> bool {
        let three = view.is_none();
        let (origin, pos, shift) = response.ctx.input(|i| {
            (
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
                i.modifiers.shift,
            )
        });
        if let Some(drag) = &self.tools.partial.drag {
            if drag.in_3d != three {
                return false;
            }
        } else {
            if three && !self.garment.can_select() {
                return false;
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                let (Some(origin), Some(pos)) = (origin, pos) else {
                    return false;
                };
                let Some(range) = self.partial_start(view, response.rect, origin, pos) else {
                    return false;
                };
                self.tools.partial.revision = Some(self.doc.revision());
                self.tools.partial.drag = Some(Drag {
                    range,
                    in_3d: three,
                    extend: shift,
                });
            } else {
                if let Some(p) = response.hover_pos() {
                    self.tools.partial.hover = self
                        .partial_start(view, response.rect, p, p)
                        .map(|s| s.edge);
                }
                return false;
            }
        }

        let mut drag = self
            .tools
            .partial
            .drag
            .take()
            .expect("drag started in this pane");
        let edge = drag.range.edge;
        if (three && !self.garment.can_select())
            || self.tools.partial.revision != Some(self.doc.revision())
        {
            self.tools.cancel();
            return true;
        }
        let Some((_, u, _)) =
            pos.and_then(|p| self.project_range(edge, 0., view, response.rect, p))
        else {
            return true;
        };
        drag.range.u1 = u;
        self.tools.partial.hover = Some(edge);
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            let step = self.tools.accept_range(drag);
            self.finish_partial(step);
        } else if response.dragged() {
            self.tools.partial.drag = Some(drag);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_doc::{project, sample};
    use std::io::Cursor;

    fn drag(range: SeamSegment, in_3d: bool, extend: bool) -> Drag {
        Drag {
            range,
            in_3d,
            extend,
        }
    }

    #[test]
    fn partial_draft_rejects_empty_or_reused_edges_and_cancels_cleanly() {
        let mut t = ToolState::default();
        let a = SeamSegment {
            edge: EdgeId(3),
            u0: 0.9,
            u1: 0.3,
        };
        let empty = SeamSegment { u1: a.u0, ..a };
        assert!(matches!(
            t.accept_range(drag(empty, false, false)),
            SewStep::Refused(_)
        ));
        assert!(!t.sew.is_active());
        assert_eq!(t.accept_range(drag(a, false, false)), SewStep::Picking);
        assert!(matches!(
            t.accept_range(drag(a, true, false)),
            SewStep::Refused(_)
        ));
        assert_eq!(t.sew.side_a, [a]);
        let b = SeamSegment {
            edge: EdgeId(4),
            u0: 0.1,
            u1: 0.7,
        };
        t.partial.drag = Some(drag(b, true, false));
        assert_eq!(t.partial_preview().side_b, [b]);
        assert!(t.sew.side_b.is_empty());
        t.cancel();
        assert!(!t.sew.is_active());
        assert!(t.partial.drag.is_none());
    }

    #[test]
    fn partial_armhole_is_one_creation_and_reopens_with_directed_ranges() {
        let mut doc = sample::t_shirt();
        let (id, armhole) = doc
            .pattern()
            .seams()
            .find(|(_, s)| s.side_a.len() == 2)
            .unwrap();
        let mut front = armhole.side_a[0];
        let mut back = armhole.side_a[1];
        let mut cap = armhole.side_b[0];
        front.u0 = 0.2;
        back.u1 = 0.8;
        cap.u0 = 0.9;
        cap.u1 = 0.1;
        doc.execute(&PatternCommand::DeleteSeam(id)).unwrap();
        let before = doc.pattern().clone();
        let mut t = ToolState::default();
        assert_eq!(t.accept_range(drag(front, false, true)), SewStep::Picking);
        assert_eq!(t.accept_range(drag(back, false, true)), SewStep::Picking);
        assert!(!t.sew.on_b);
        assert_eq!(t.sew.finish_side(), SewStep::Picking);
        t.partial.drag = Some(drag(cap, true, false));
        let preview = t.partial_preview();
        assert!(!super::super::overlaps(doc.pattern(), None, &preview));
        let last = t.partial.drag.take().unwrap();
        let SewStep::Sew(side_a, side_b) = t.accept_range(last) else {
            panic!("expected both sides")
        };
        assert!(!t.sew.is_active());
        assert!(
            doc.execute(&PatternCommand::AddSeam {
                side_a,
                side_b,
                reversed: false
            })
            .unwrap()
            .seams_changed
        );
        assert_eq!(doc.pattern().seams().last().unwrap().1, &preview);
        doc.undo().unwrap();
        assert_eq!(doc.pattern(), &before);
        doc.redo().unwrap();
        let mut bytes = Cursor::new(Vec::new());
        project::write_project(doc.pattern(), &mut bytes).unwrap();
        bytes.set_position(0);
        let p = project::read_project(bytes).unwrap();
        assert_eq!(p.seams().last().unwrap().1, &preview);
        let d = oxy_doc::drape::build(&p, oxy_doc::drape::settings(&p), None, &Default::default());
        assert_eq!(d.skipped_seams, 0);
        for seg in [front, back, cap] {
            for u in [seg.u0, seg.u1] {
                let (_, i) = d.boundaries[&seg.edge]
                    .iter()
                    .find(|(s, _)| (s - u).abs() < 1e-8)
                    .unwrap();
                assert!(d.world.seam_state().any(|(l, _)| l.a == *i));
            }
        }
    }
}
