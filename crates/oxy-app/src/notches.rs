//! The Notch tool: place, slide and match alignment marks on piece edges.

use eframe::egui::{self, RichText, Stroke};
use oxy_doc::PatternCommand;
use oxy_math::DVec2;
use oxy_pattern::snap::{SnapKind, Snapped};
use oxy_pattern::{EdgeId, Hit, Pattern, Seam, VertexId};

use crate::app::OxyApp;
use crate::canvas_tools::{Drag, SewMode, ToolKind, View, fmt_mm, parse_length_mm};
use crate::theme;

/// The edge a click on a corner means: the one it splits a seam side at,
/// where a notch is useful, or else the first.
fn edge_at_corner(p: &Pattern, v: VertexId) -> Option<(EdgeId, f64)> {
    let ends: Vec<(EdgeId, f64)> = p
        .edges()
        .flat_map(|(id, e)| [(id, e.a, 0.0), (id, e.b, 1.0)])
        .filter(|x| x.1 == v)
        .map(|(id, _, u)| (id, u))
        .collect();
    let inside = ends.iter().find(|&&(e, u)| p.sewn_to(e, u).is_some());
    inside.or(ends.first()).copied()
}

/// Seam-side positions to join with guides, as metres along each stored
/// side, and whether they are notches. `extra` are fractions of the first
/// side to show as well.
pub(crate) fn guides(p: &Pattern, seam: &Seam, extra: &[f64]) -> Vec<([f64; 2], bool)> {
    let m = p.seam_match(seam);
    let [a, b] = m.pairs[m.pairs.len() - 1];
    let inner = 1..m.pairs.len() - 1;
    let mut out: Vec<([f64; 2], bool)> = m
        .pairs
        .iter()
        .enumerate()
        .map(|(i, &q)| (q, inner.contains(&i)))
        .chain(extra.iter().map(|&s| ([s * a, m.across(0, s * a)], false)))
        .collect();
    if seam.reversed {
        for ([_, y], _) in &mut out {
            *y = b - *y;
        }
    }
    out
}

impl OxyApp {
    fn notch_point(&self, edge: EdgeId, u: f64) -> Option<DVec2> {
        let p = self.doc.pattern();
        let t = p.piece(p.edge(edge)?.piece)?.transform;
        Some(t.apply_point(p.point_on_edge(edge, u)?))
    }

    fn notch_at(&self, view: &View, cursor: DVec2) -> Option<(EdgeId, usize)> {
        let p = self.doc.pattern();
        p.edges()
            .flat_map(|(id, e)| e.notches.iter().enumerate().map(move |(i, n)| (id, i, n.u)))
            .filter_map(|(e, i, u)| Some((self.notch_point(e, u)?.distance(cursor), e, i)))
            .filter(|x| x.0 <= view.world_len(8.0))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, e, i)| (e, i))
    }

    /// The selected notch, if it still exists.
    pub(crate) fn selected_notch(&self) -> Option<(EdgeId, usize, f64)> {
        let (e, i) = self.tools.notch?;
        let n = self.doc.pattern().edge(e)?.notches.get(i)?;
        Some((e, i, n.u))
    }

    fn notch_target(&self, view: &View, hover: Snapped, cursor: DVec2) -> Option<(EdgeId, f64)> {
        let p = self.doc.pattern();
        match hover.kind {
            SnapKind::OnEdge(e, u) => Some((e, u)),
            SnapKind::Midpoint(e) => Some((e, 0.5)),
            SnapKind::Vertex(v) => edge_at_corner(p, v),
            _ => match p.hit_test(cursor, view.world_len(8.0))? {
                Hit::Edge(e, u) => Some((e, u)),
                Hit::Vertex(v) => edge_at_corner(p, v),
                _ => None,
            },
        }
    }

    fn add_notch(&mut self, edge: EdgeId, u: f64, both: bool) {
        let mut list = vec![(edge, u)];
        if both {
            let Some(partner) = self.doc.pattern().sewn_to(edge, u) else {
                self.status = "Nothing is sewn there, so there is no edge to match".into();
                return;
            };
            list.push(partner);
        }
        match self.doc.execute(&PatternCommand::AddNotches(list)) {
            Ok(_) => {
                let p = self.doc.pattern();
                let len = p.edge_length(edge).unwrap_or(0.0);
                self.tools.notch = p.edge(edge).and_then(|e| {
                    let nearest = |a: &f64, b: &f64| (a - u).abs().total_cmp(&(b - u).abs());
                    let at = e.notches.iter().map(|n| n.u).enumerate();
                    at.min_by(|a, b| nearest(&a.1, &b.1)).map(|n| (edge, n.0))
                });
                self.status = if both {
                    "Notches added on both sides · drag one to move it".into()
                } else {
                    if u * len < 1e-3 || (1.0 - u) * len < 1e-3 {
                        "Notch added at the corner".into()
                    } else {
                        format!("Notch added {} along the edge", fmt_mm(u * len))
                    }
                };
            }
            Err(e) => self.status = format!("Could not add the notch: {e}"),
        }
    }

    pub(crate) fn notch_tool(
        &mut self,
        response: &egui::Response,
        view: &View,
        hover: Snapped,
        [cursor, origin]: [DVec2; 2],
        shift: bool,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            self.tools.notch = self.notch_at(view, origin);
            self.tools.drag = self.tools.notch.map(|(edge, index)| Drag::Notch {
                edge,
                index,
                grab: self.selected_notch().map_or(DVec2::ZERO, |(e, _, u)| {
                    self.notch_point(e, u).map_or(DVec2::ZERO, |q| q - origin)
                }),
            });
        } else if response.clicked() {
            if let Some(hit) = self.notch_at(view, cursor) {
                self.tools.notch = Some(hit);
            } else if let Some((e, u)) = self.notch_target(view, hover, cursor) {
                self.add_notch(e, u, shift);
            } else {
                self.tools.notch = None;
                self.status = "Click on an edge to add a notch".into();
            }
        }
        if let Some(Drag::Notch { edge, index, grab }) = self.tools.drag
            && response.dragged_by(egui::PointerButton::Primary)
        {
            let p = self.doc.pattern();
            let (Some(curve), Some(t)) = (
                p.edge_curve(edge),
                p.edge(edge)
                    .and_then(|e| p.piece(e.piece))
                    .map(|x| x.transform),
            ) else {
                return;
            };
            let (at, _) = curve.nearest(t.inverse().apply_point(cursor + grab));
            let u = (curve.length_to(at) / curve.length().max(1e-9)).clamp(0.0, 1.0);
            if self.selected_notch().is_some_and(|n| n.2 != u) {
                self.status.clear();
                self.run(PatternCommand::MoveNotch(edge, index, u));
            }
        }
    }

    /// A typed distance places a notch that far from the nearer end of the
    /// edge under the cursor.
    pub(crate) fn notch_typed(&mut self, typed: &str) {
        if typed.is_empty() {
            return;
        }
        let edge = match self.tools.hover.map(|h| h.kind) {
            Some(SnapKind::OnEdge(e, u)) => Some((e, u)),
            Some(SnapKind::Midpoint(e)) => Some((e, 0.5)),
            _ => None,
        };
        let (Some(d), Some((e, u))) = (parse_length_mm(typed), edge) else {
            self.status = "Point at an edge, near the end to measure from, and type mm".into();
            return;
        };
        let len = self.doc.pattern().edge_length(e).unwrap_or(0.0);
        if d >= len {
            self.status = format!("That edge is only {} long", fmt_mm(len));
            return;
        }
        let at = if u <= 0.5 { d / len } else { 1.0 - d / len };
        self.add_notch(e, at, false);
    }

    pub(crate) fn delete_selected_notch(&mut self) {
        if let Some((e, i, _)) = self.selected_notch() {
            self.status = "Notch deleted".into();
            self.run(PatternCommand::DeleteNotch(e, i));
        }
        self.tools.notch = None;
    }

    /// Where a click would put a notch and what it would meet.
    pub(crate) fn notch_preview(&self, painter: &egui::Painter, view: &View) -> Option<String> {
        let p = self.doc.pattern();
        let selected = self.selected_notch();
        if let Some((e, _, u)) = selected {
            let at = view.to_screen(self.notch_point(e, u)?);
            painter.circle(at, 5.0, theme::ACCENT, Stroke::new(1.5, theme::CANVAS));
        }
        let (e, u) = if let Some(Drag::Notch { .. }) = self.tools.drag {
            let (e, _, u) = selected?;
            (e, u)
        } else if let Some((e, i)) = self.notch_at(view, self.tools.cursor_world) {
            let u = p.edge(e)?.notches.get(i)?.u;
            let at = view.to_screen(self.notch_point(e, u)?);
            painter.circle_stroke(at, 7.0, Stroke::new(1.5, theme::ACCENT));
            (e, u)
        } else {
            let (e, u) = self.notch_target(view, self.tools.hover?, self.tools.cursor_world)?;
            let at = view.to_screen(self.notch_point(e, u)?);
            painter.circle_stroke(at, 4.0, Stroke::new(1.5, theme::ACCENT));
            if let Some(q) = p.sewn_to(e, u).and_then(|(e, u)| self.notch_point(e, u)) {
                let q = view.to_screen(q);
                painter.circle_stroke(q, 4.0, Stroke::new(1.5, theme::GOOD));
                painter.extend(egui::Shape::dashed_line(
                    &[at, q],
                    Stroke::new(1.0, theme::GOOD),
                    5.0,
                    4.0,
                ));
            }
            (e, u)
        };
        let len = p.edge_length(e)?;
        Some(format!("{} | {}", fmt_mm(u * len), fmt_mm((1.0 - u) * len)))
    }

    /// Position fields for the selected notch, shown while the tool is active.
    pub(crate) fn notch_properties(&mut self, ui: &mut egui::Ui) {
        if self.tools.kind != ToolKind::Notch || self.tools.sew_mode != SewMode::Whole {
            return;
        }
        let Some((edge, index, u)) = self.selected_notch() else {
            theme::caption(
                ui,
                "Click an edge to add a notch, or Shift-click a sewn edge to mark both sides.",
            );
            theme::hairline(ui);
            return;
        };
        let p = self.doc.pattern();
        let len = p.edge_length(edge).unwrap_or(0.0);
        let piece = p.edge(edge).and_then(|e| p.piece(e.piece));
        let name = piece.map_or_else(String::new, |x| x.name.clone());
        ui.label(RichText::new(format!("Notch on {name}")).strong());
        let mut moved = None;
        egui::Grid::new("notch-props")
            .num_columns(2)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for (label, from_end) in [("From start", false), ("From end", true)] {
                    ui.label(RichText::new(label).color(theme::TEXT_DIM));
                    let mut mm = if from_end { 1.0 - u } else { u } * len * 1000.0;
                    let r = ui.add(
                        egui::DragValue::new(&mut mm)
                            .range(0.0..=len * 1000.0)
                            .suffix(" mm")
                            .max_decimals(1)
                            .speed(0.5),
                    );
                    if r.changed() && len > 0.0 {
                        let f = (mm / (len * 1000.0)).clamp(0.0, 1.0);
                        moved = Some(if from_end { 1.0 - f } else { f });
                    }
                    if r.drag_stopped() || r.lost_focus() {
                        self.doc.end_interaction();
                    }
                    ui.end_row();
                }
            });
        if let Some(u) = moved {
            self.run(PatternCommand::MoveNotch(edge, index, u));
        }
        if ui.button("Delete notch").clicked() {
            self.delete_selected_notch();
        }
        theme::hairline(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_doc::sample;

    #[test]
    fn a_corner_click_marks_the_edge_whose_seam_passes_it() {
        let doc = sample::t_shirt();
        let p = doc.pattern();
        let (_, seam) = p.seams().find(|(_, s)| s.side_a.len() == 2).unwrap();
        let g = seam.side_a[0];
        let e = p.edge(g.edge).unwrap();
        let v = if g.u1 == 1.0 { e.b } else { e.a };
        let (edge, u) = edge_at_corner(p, v).unwrap();
        assert!(p.sewn_to(edge, u).is_some());
        assert!(
            seam.side_a
                .iter()
                .any(|s| s.edge == edge && [s.u0, s.u1].contains(&u))
        );
    }

    #[test]
    fn guides_follow_notches_and_reversal() {
        let mut doc = sample::t_shirt();
        let (id, s) = doc.pattern().seams().next().unwrap();
        let (a, b) = (s.side_a[0], s.side_b[0]);
        let on = |g: oxy_pattern::SeamSegment, f: f64| (g.edge, g.u0 + (g.u1 - g.u0) * f);
        doc.execute(&PatternCommand::AddNotches(vec![on(a, 0.5), on(b, 0.4)]))
            .unwrap();
        for reversed in [false, true] {
            let p = doc.pattern();
            let s = p.seam(id).unwrap();
            let g = guides(p, s, &[]);
            assert_eq!(g.len(), 3);
            assert!(g[1].1 && !g[0].1 && !g[2].1);
            let lb = p.seam_side_length(&s.side_b);
            assert!((g[1].0[1] - 0.4 * lb).abs() < 1e-9, "{reversed}");
            assert_eq!(g[0].0[1], if reversed { lb } else { 0.0 });
            doc.execute(&PatternCommand::ReverseSeam(id)).unwrap();
        }
    }
}
