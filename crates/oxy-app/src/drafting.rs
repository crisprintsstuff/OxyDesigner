//! Internal lines (folds and guides) and darts on the 2D canvas (P1.5).

use eframe::egui::{self, Pos2, RichText, Stroke};
use oxy_doc::{PatternCommand, SelItem};
use oxy_math::{Curve2, DVec2};
use oxy_pattern::snap::{SnapKind, Snapped};
use oxy_pattern::{Dart, EdgeId, Hit, LineId, LineKind, MAX_FOLD_ANGLE, PieceId};

use crate::app::OxyApp;
use crate::canvas_tools::{Drag, View, fmt_mm, parse_dims_mm, parse_length_mm};
use crate::theme;

/// The part of an internal line a drag moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LinePart {
    Whole,
    Start,
    End,
    /// Curve it so that its middle passes under the cursor.
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineDrag {
    pub line: LineId,
    pub part: LinePart,
    /// From the cursor to the dragged point (world) when the drag began.
    pub grab: DVec2,
}

impl LineDrag {
    pub fn bend(line: LineId) -> Self {
        Self {
            line,
            part: LinePart::Middle,
            grab: DVec2::ZERO,
        }
    }
}

/// `curve` with `part` moved to `to` (same space as the curve).
fn moved(curve: Curve2, part: LinePart, to: DVec2) -> Curve2 {
    let (a, b) = (curve.start(), curve.end());
    let (da, db) = match part {
        LinePart::Whole => (to - a, to - a),
        LinePart::Start => (to - a, DVec2::ZERO),
        LinePart::End => (DVec2::ZERO, to - b),
        LinePart::Middle => return Curve2::quad(a, to * 2.0 - (a + b) * 0.5, b),
    };
    match curve {
        Curve2::Line { .. } => Curve2::line(a + da, b + db),
        Curve2::Quad { c, .. } => Curve2::quad(a + da, c + (da + db) * 0.5, b + db),
        Curve2::Cubic { c1, c2, .. } => Curve2::cubic(a + da, c1 + da, c2 + db, b + db),
    }
}

impl OxyApp {
    // --------------------------------------------------------------- lines

    /// The piece a line between two world points belongs to: the one under
    /// its middle, so that both ends may lie on the outline.
    fn piece_of_line(&self, a: DVec2, b: DVec2) -> Option<PieceId> {
        let p = self.doc.pattern();
        match p.hit_test((a + b) * 0.5, 0.0)? {
            Hit::Piece(id) => Some(id),
            Hit::Edge(e, _) => p.edge(e).map(|e| e.piece),
            Hit::Vertex(v) => p.vertex(v).map(|v| v.piece),
            Hit::Line(l) => p.line(l).map(|l| l.piece),
        }
    }

    pub(crate) fn line_click(&mut self, at: DVec2) {
        let Some(start) = self.tools.line_start else {
            self.tools.line_start = Some(at);
            return;
        };
        let Some(piece) = self.piece_of_line(start, at) else {
            self.status = "An internal line must lie inside a piece".into();
            return;
        };
        let Some(t) = self.doc.pattern().piece(piece).map(|p| p.transform) else {
            return;
        };
        let inv = t.inverse();
        let curve = Curve2::line(inv.apply_point(start), inv.apply_point(at));
        let cmd = PatternCommand::AddInternalLine(piece, curve, LineKind::Fold);
        match self.doc.execute(&cmd) {
            Ok(_) => {
                self.tools.line_start = None;
                if let Some((id, _)) = self.doc.pattern().lines().last() {
                    self.doc.select([SelItem::Line(id)]);
                }
                self.status = "Set the fold angle in Properties".into();
            }
            Err(e) => self.status = format!("Could not add the line: {e}"),
        }
    }

    pub(crate) fn line_typed(&mut self, typed: &str, at: DVec2) {
        match (self.tools.line_start, parse_length_mm(typed)) {
            (Some(start), Some(len)) => {
                let dir = (at - start).try_normalize().unwrap_or(DVec2::X);
                self.line_click(start + dir * len);
            }
            (None, _) => self.status = "Click the start of the line, then type a length".into(),
            _ => self.status = format!("Could not read “{typed}” as a length in mm"),
        }
    }

    /// Ends of a selected line under the cursor.
    pub(crate) fn line_part_at(&self, view: &View, world: DVec2) -> Option<LineDrag> {
        let p = self.doc.pattern();
        self.doc
            .selection
            .lines()
            .into_iter()
            .filter_map(|id| Some((id, p.line(id)?)))
            .filter_map(|(id, l)| Some((id, l, p.piece(l.piece)?.transform)))
            .flat_map(|(line, l, t)| {
                [
                    (l.curve.start(), LinePart::Start),
                    (l.curve.end(), LinePart::End),
                ]
                .map(|(q, part)| LineDrag {
                    line,
                    part,
                    grab: t.apply_point(q) - world,
                })
            })
            .filter(|d| d.grab.length() <= view.world_len(7.0))
            .min_by(|a, b| a.grab.length().total_cmp(&b.grab.length()))
    }

    pub(crate) fn whole_line_drag(&self, line: LineId, world: DVec2) -> LineDrag {
        let p = self.doc.pattern();
        let start = p.line(line).and_then(|l| {
            let t = p.piece(l.piece)?.transform;
            Some(t.apply_point(l.curve.start()))
        });
        LineDrag {
            line,
            part: LinePart::Whole,
            grab: start.map_or(DVec2::ZERO, |s| s - world),
        }
    }

    pub(crate) fn drag_line(&mut self, d: LineDrag, target: DVec2) {
        let p = self.doc.pattern();
        let Some((l, t)) = p
            .line(d.line)
            .and_then(|l| Some((l, p.piece(l.piece)?.transform)))
        else {
            return;
        };
        let curve = moved(l.curve, d.part, t.inverse().apply_point(target));
        if curve != l.curve {
            // Refused only while the ends (nearly) meet; the next move fixes it.
            let _ = self
                .doc
                .execute(&PatternCommand::SetLineCurve(d.line, curve));
        }
    }

    pub(crate) fn draw_lines(&self, painter: &egui::Painter, view: &View) {
        let p = self.doc.pattern();
        for (id, l) in p.lines() {
            let Some(t) = p.piece(l.piece).map(|x| x.transform) else {
                continue;
            };
            let pts: Vec<Pos2> = l
                .curve
                .flatten(view.world_len(0.5).max(1e-5))
                .into_iter()
                .map(|q| view.to_screen(t.apply_point(q)))
                .collect();
            let selected = self.doc.selection.contains(SelItem::Line(id));
            let color = match (selected, l.kind) {
                (true, _) => theme::ACCENT,
                (_, LineKind::Fold) => theme::TEXT,
                (_, LineKind::Guide) => theme::TEXT_DIM,
            };
            let stroke = Stroke::new(if selected { 2.0 } else { 1.25 }, color);
            let (dash, gap) = match l.kind {
                LineKind::Fold => (9.0, 4.0),
                LineKind::Guide => (2.0, 4.0),
            };
            let ends = [pts[0], pts[pts.len() - 1]];
            painter.extend(egui::Shape::dashed_line(&pts, stroke, dash, gap));
            if selected {
                for q in ends {
                    painter.circle(q, 4.0, theme::CANVAS, Stroke::new(1.5, theme::ACCENT));
                }
            }
        }
    }

    pub(crate) fn line_preview(&self, painter: &egui::Painter, view: &View) -> Option<String> {
        let (start, to) = (self.tools.line_start?, self.tools.hover?.point);
        let pen = Stroke::new(1.5, theme::ACCENT);
        painter.line_segment([view.to_screen(start), view.to_screen(to)], pen);
        painter.circle_filled(view.to_screen(start), 3.0, theme::ACCENT);
        let d = to - start;
        Some(format!(
            "{}  {:.1}°",
            fmt_mm(d.length()),
            d.y.atan2(d.x).to_degrees()
        ))
    }

    /// Properties of the selected internal line.
    pub(crate) fn line_properties(&mut self, ui: &mut egui::Ui, id: LineId) {
        let Some(line) = self.doc.pattern().line(id).cloned() else {
            return;
        };
        let name = self
            .doc
            .pattern()
            .piece(line.piece)
            .map_or_else(String::new, |p| p.name.clone());
        theme::caption(
            ui,
            format!("Internal line in {name} · {}", fmt_mm(line.curve.length())),
        );
        ui.horizontal(|ui| {
            for (kind, label, tip) in [
                (LineKind::Fold, "Fold", "The cloth creases along this line"),
                (
                    LineKind::Guide,
                    "Guide",
                    "A drawing aid; it does not affect the cloth",
                ),
            ] {
                if theme::chip(ui, label, line.kind == kind, true)
                    .on_hover_text(tip)
                    .clicked()
                    && line.kind != kind
                {
                    self.run(PatternCommand::SetLineFold(id, kind, line.fold_angle));
                }
            }
        });
        ui.add_enabled_ui(line.kind == LineKind::Fold, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Fold angle").color(theme::TEXT_DIM));
                let mut deg = line.fold_angle.to_degrees();
                let max = MAX_FOLD_ANGLE.to_degrees();
                let r = ui.add(
                    egui::Slider::new(&mut deg, -max..=max)
                        .suffix("°")
                        .step_by(1.0),
                );
                if r.changed() {
                    let angle = deg.to_radians().clamp(-MAX_FOLD_ANGLE, MAX_FOLD_ANGLE);
                    self.run(PatternCommand::SetLineFold(id, line.kind, angle));
                }
                if r.drag_stopped() || r.lost_focus() {
                    self.doc.end_interaction();
                }
            });
            theme::caption(ui, "Positive folds outwards, negative inwards, 0 is flat.");
            theme::caption(
                ui,
                "For cuffs and hems, reset the drape after changing the angle: panels then start folded.",
            );
        });
        if ui.button("Delete line").clicked() {
            self.run(PatternCommand::DeleteInternalLines(vec![id]));
        }
    }

    // --------------------------------------------------------------- darts

    /// Dart from an edge position to a world-space tip. `square` puts the tip
    /// straight in from the middle of the opening.
    fn dart_to(&self, edge: EdgeId, u: f64, tip: DVec2, square: bool) -> Option<Dart> {
        let p = self.doc.pattern();
        let t = p.piece(p.edge(edge)?.piece)?.transform;
        let mut apex = t.inverse().apply_point(tip);
        if square {
            let base = p.point_on_edge(edge, u)?;
            let inward = self.inward(edge, u)?;
            apex = base + inward * (apex - base).dot(inward).max(0.0);
        }
        Some(Dart {
            edge,
            u,
            width: self.tools.dart_width,
            apex,
        })
    }

    /// Piece-local unit vector into the piece, square to an edge.
    fn inward(&self, edge: EdgeId, u: f64) -> Option<DVec2> {
        let p = self.doc.pattern();
        let curve = p.edge_curve(edge)?;
        let reversed = p
            .piece(p.edge(edge)?.piece)?
            .outline
            .iter()
            .find(|o| o.edge == edge)?
            .reversed;
        let n = curve
            .tangent(curve.t_at_length(u * curve.length()))
            .try_normalize()?
            .perp();
        Some(if reversed { -n } else { n })
    }

    fn edge_at(
        &self,
        view: &View,
        snapped: Option<Snapped>,
        world: DVec2,
    ) -> Option<(EdgeId, f64)> {
        match snapped.map(|s| s.kind) {
            Some(SnapKind::OnEdge(e, u)) => Some((e, u)),
            Some(SnapKind::Midpoint(e)) => Some((e, 0.5)),
            _ => match self.doc.pattern().hit_test(world, view.world_len(8.0)) {
                Some(Hit::Edge(e, u)) => Some((e, u)),
                _ => None,
            },
        }
    }

    pub(crate) fn dart_tool(
        &mut self,
        response: &egui::Response,
        view: &View,
        hover: Snapped,
        origin: DVec2,
        square: bool,
    ) {
        self.tools.dart_square = square;
        if response.drag_started_by(egui::PointerButton::Primary) {
            let at = self.snap_plain(view, origin);
            match self.edge_at(view, Some(at), origin) {
                Some((edge, u)) => self.tools.drag = Some(Drag::Dart { edge, u }),
                None => self.status = "Start the dart on a piece's edge".into(),
            }
        } else if response.clicked() {
            self.status = "Drag from an edge to the dart tip".into();
        }
        if response.drag_stopped()
            && let Some(Drag::Dart { edge, u }) = self.tools.drag.take()
            && let Some(dart) = self.dart_to(edge, u, hover.point, square)
        {
            self.create_dart(dart);
        }
    }

    fn create_dart(&mut self, dart: Dart) {
        let piece = self.doc.pattern().edge(dart.edge).map(|e| e.piece);
        match self.doc.execute(&PatternCommand::CreateDart(dart)) {
            Ok(_) => {
                self.doc.select(piece.map(SelItem::Piece));
                self.status = "Dart added and sewn · drag its points to adjust it".into();
            }
            Err(e) => self.status = format!("Could not add the dart: {e}"),
        }
    }

    /// "20" sets the width of new darts; "20x90" cuts one at the edge under
    /// the cursor, square to it.
    pub(crate) fn dart_typed(&mut self, typed: &str) {
        if typed.is_empty() {
            return;
        }
        if let Some(width) = parse_length_mm(typed) {
            self.tools.dart_width = width;
            self.status = format!("New darts are {} wide", fmt_mm(width));
            return;
        }
        let Some(size) = parse_dims_mm(typed) else {
            self.status = format!("Could not read “{typed}” as a width or width x depth in mm");
            return;
        };
        let at = match self.tools.hover.map(|s| s.kind) {
            Some(SnapKind::OnEdge(e, u)) => Some((e, u)),
            Some(SnapKind::Midpoint(e)) => Some((e, 0.5)),
            _ => None,
        };
        let dart = at.and_then(|(edge, u)| {
            let base = self.doc.pattern().point_on_edge(edge, u)?;
            Some(Dart {
                edge,
                u,
                width: size.x,
                apex: base + self.inward(edge, u)? * size.y,
            })
        });
        match dart {
            Some(d) => {
                self.tools.dart_width = size.x;
                self.create_dart(d);
            }
            None => self.status = "Point at an edge to place a dart of that size".into(),
        }
    }

    pub(crate) fn dart_preview(&self, painter: &egui::Painter, view: &View) -> Option<String> {
        let hover = self.tools.hover?;
        let Some(Drag::Dart { edge, u }) = self.tools.drag else {
            return Some(format!("{} wide", fmt_mm(self.tools.dart_width)));
        };
        let dart = self.dart_to(edge, u, hover.point, self.tools.dart_square)?;
        let p = self.doc.pattern();
        let t = p.piece(p.edge(edge)?.piece)?.transform;
        let base = p.point_on_edge(edge, u)?;
        let depth = base.distance(dart.apex);
        let Ok((u0, u1)) = dart.opening(p) else {
            return Some("The opening does not fit here".into());
        };
        let at = |q: DVec2| view.to_screen(t.apply_point(q));
        let ends = [p.point_on_edge(edge, u0)?, p.point_on_edge(edge, u1)?];
        let pen = Stroke::new(1.5, theme::ACCENT);
        painter.add(egui::Shape::line(
            vec![at(ends[0]), at(dart.apex), at(ends[1])],
            pen,
        ));
        painter.extend(egui::Shape::dashed_line(
            &[at(base), at(dart.apex)],
            Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.7)),
            5.0,
            4.0,
        ));
        Some(format!("{} × {}", fmt_mm(dart.width), fmt_mm(depth)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_parts_move_independently() {
        let v = DVec2::new;
        let line = Curve2::line(v(0.0, 0.0), v(1.0, 0.0));
        assert_eq!(
            moved(line, LinePart::Whole, v(0.0, 2.0)),
            Curve2::line(v(0.0, 2.0), v(1.0, 2.0))
        );
        assert_eq!(
            moved(line, LinePart::End, v(1.0, 1.0)),
            Curve2::line(v(0.0, 0.0), v(1.0, 1.0))
        );
        let bent = moved(line, LinePart::Middle, v(0.5, 0.25));
        assert!(bent.eval(0.5).distance(v(0.5, 0.25)) < 1e-12);
        // Moving a curve whole keeps its shape.
        let up = moved(bent, LinePart::Whole, v(0.0, 1.0));
        assert!(up.eval(0.3).distance(bent.eval(0.3) + v(0.0, 1.0)) < 1e-12);
    }
}
