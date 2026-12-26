//! Both panes pick the same directed ranges that they draw. The inspection
//! overlay is deliberately see-through so both sides remain visible.
use super::*;
use crate::canvas_tools::{SEAM_COLORS, SewMode};
use egui::{Color32, Painter, Pos2, Rect, Stroke};
use oxy_pattern::{Seam, SeamId, SeamSegment};

/// Edge interval in normalised rest arc length, oriented for sewing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SeamHit {
    pub seam: SeamId,
    pub segment: SeamSegment,
}

pub(crate) fn directed(seam: &Seam) -> impl Iterator<Item = SeamSegment> + '_ {
    let b = &seam.side_b;
    seam.side_a.iter().copied().chain((0..b.len()).map(|i| {
        if seam.reversed {
            let s = b[b.len() - 1 - i];
            SeamSegment {
                edge: s.edge,
                u0: s.u1,
                u1: s.u0,
            }
        } else {
            b[i]
        }
    }))
}

pub(crate) fn pick(
    pattern: &Pattern,
    pos: Pos2,
    line: impl Fn(SeamSegment) -> Vec<Pos2>,
) -> Option<SeamHit> {
    let mut best = 7.0;
    let mut hit = None;
    for (seam, s) in pattern.seams() {
        for segment in directed(s) {
            for pair in line(segment).windows(2) {
                let d = pair[1] - pair[0];
                let t = ((pos - pair[0]).dot(d) / d.length_sq().max(1e-8)).clamp(0., 1.);
                let distance = pos.distance(pair[0] + t * d);
                if distance < best {
                    hit = Some(SeamHit { seam, segment });
                    best = distance;
                }
            }
        }
    }
    hit
}

pub(crate) fn paint_segment(
    p: &Painter,
    pts: Vec<Pos2>,
    color: Color32,
    selected: bool,
    editing: bool,
) {
    let Some(&start) = pts.first() else { return };
    if !selected {
        p.circle_filled(start, 3., color);
        p.add(egui::Shape::line(pts, Stroke::new(2., color)));
        return;
    }
    p.add(egui::Shape::line(
        pts.clone(),
        Stroke::new(7., theme::CANVAS),
    ));
    p.add(egui::Shape::line(pts.clone(), Stroke::new(4., color)));
    if editing {
        for pos in [start, pts[pts.len() - 1]] {
            p.circle(pos, 6., theme::CANVAS, Stroke::new(2., color));
        }
        p.circle_filled(start, 2.5, Color32::WHITE);
    } else {
        p.circle(start, 4., color, Stroke::new(1.5, theme::CANVAS));
    }
    // Halfway along the projected line, independent of mesh density.
    let mut along = pts.windows(2).map(|w| w[0].distance(w[1])).sum::<f32>() * 0.5;
    if along < 3. {
        return;
    }
    let size = along.min(10.);
    for w in pts.windows(2) {
        let delta = w[1] - w[0];
        if along <= delta.length() && delta.length_sq() > 0. {
            let dir = delta.normalized();
            let tip = w[0] + dir * (along + size * 0.5);
            let base = tip - dir * size;
            let wing = dir.rot90() * size * 0.7;
            p.add(egui::Shape::convex_polygon(
                vec![base + wing, tip, base - wing],
                Color32::WHITE,
                Stroke::new(1.5, theme::CANVAS),
            ));
            break;
        }
        along -= delta.length();
    }
}

impl Garment {
    pub(crate) fn edge_path(
        &self,
        pattern: &Pattern,
        vp: Mat4,
        rect: Rect,
        edge: oxy_pattern::EdgeId,
    ) -> Vec<(f64, Pos2)> {
        if !self.can_select() {
            return vec![];
        }
        let Some(frame) = &self.frame else {
            return vec![];
        };
        if !pattern.edge(edge).is_some_and(|e| self.shown(e.piece)) {
            return vec![];
        }
        let Some(samples) = frame.boundaries.get(&edge) else {
            return vec![];
        };
        samples
            .iter()
            .map(|&(u, i)| project(vp, rect, frame.positions[i as usize]).map(|p| (u, p)))
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
    }

    fn seam_line(&self, pattern: &Pattern, vp: Mat4, rect: Rect, seg: SeamSegment) -> Vec<Pos2> {
        crate::sewing::clip(&self.edge_path(pattern, vp, rect, seg.edge), seg)
    }

    /// Dots on a sewn range, so that matched notches can be seen to meet.
    fn paint_notches(
        &self,
        painter: &Painter,
        pattern: &Pattern,
        vp: Mat4,
        rect: Rect,
        seg: SeamSegment,
    ) {
        let Some(edge) = pattern.edge(seg.edge).filter(|e| !e.notches.is_empty()) else {
            return;
        };
        let path = self.edge_path(pattern, vp, rect, seg.edge);
        let range = seg.u0.min(seg.u1)..=seg.u0.max(seg.u1);
        for n in edge.notches.iter().filter(|n| range.contains(&n.u)) {
            if let Some(at) = crate::sewing::point(&path, n.u) {
                painter.circle(at, 3.5, theme::TEXT, Stroke::new(1.5, theme::CANVAS));
            }
        }
    }

    pub fn seam_at(
        &self,
        pattern: &Pattern,
        camera: &OrbitCamera,
        rect: Rect,
        pos: Pos2,
    ) -> Option<SeamHit> {
        if !self.can_select() {
            return None;
        }
        let vp = camera.view_projection(rect.aspect_ratio());
        pick(pattern, pos, |seg| self.seam_line(pattern, vp, rect, seg))
    }

    pub fn paint_seams(
        &self,
        painter: &Painter,
        camera: &OrbitCamera,
        rect: Rect,
        pattern: &Pattern,
        tools: &crate::canvas_tools::ToolState,
    ) {
        if !self.can_select() {
            return;
        }
        let vp = camera.view_projection(rect.aspect_ratio());
        if tools.sew_mode == SewMode::Partial {
            // Show unsewn boundaries too, including openings in existing seams.
            for (edge, _) in pattern.edges() {
                let line = self.seam_line(pattern, vp, rect, SeamSegment::whole(edge));
                if line.len() >= 2 {
                    painter.add(egui::Shape::line(line, Stroke::new(1.5, theme::TEXT_FAINT)));
                }
            }
        }
        for active in [false, true] {
            for (i, (id, s)) in pattern.seams().enumerate() {
                if (tools.selected_seam == Some(id)) != active
                    || (!active && tools.sew_mode == SewMode::Whole)
                {
                    continue;
                }
                for seg in directed(tools.preview(id, s)) {
                    let line = self.seam_line(pattern, vp, rect, seg);
                    paint_segment(
                        painter,
                        line,
                        SEAM_COLORS[i % SEAM_COLORS.len()],
                        active,
                        tools.sew_mode == SewMode::Inspect,
                    );
                    self.paint_notches(painter, pattern, vp, rect, seg);
                }
            }
        }
        if tools.sew_mode == SewMode::Partial {
            tools.paint_partial(painter, |s| self.seam_line(pattern, vp, rect, s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_doc::{PatternCommand, sample};

    #[test]
    fn reversing_a_many_to_many_seam_reverses_only_the_second_side() {
        let mut doc = sample::tank_top();
        let sides: Vec<_> = doc
            .pattern()
            .pieces()
            .map(|(id, _)| {
                let edges = doc.pattern().piece_edges(id);
                vec![
                    SeamSegment {
                        edge: edges[0],
                        u0: 0.1,
                        u1: 0.5,
                    },
                    SeamSegment {
                        edge: edges[4],
                        u0: 0.5,
                        u1: 0.9,
                    },
                ]
            })
            .collect();
        let (a, b) = (&sides[0], &sides[1]);
        doc.execute(&PatternCommand::AddSeam {
            side_a: a.clone(),
            side_b: b.clone(),
            reversed: true,
        })
        .expect("partial ranges");
        let p = doc.pattern();
        let (id, seam) = p.seams().last().expect("added seam");
        let segments: Vec<_> = directed(seam).collect();
        assert_eq!(&segments[..2], a);
        assert_eq!(
            segments[2],
            SeamSegment {
                edge: b[1].edge,
                u0: 0.9,
                u1: 0.5
            }
        );
        assert_eq!(
            segments[3],
            SeamSegment {
                edge: b[0].edge,
                u0: 0.5,
                u1: 0.1
            }
        );
        let result = simulate(&mut None, baseline::build(p, None));
        let g = Garment {
            frame: Some(result.frame),
            frame_revision: Some(0),
            ..Default::default()
        };
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200., 900.));
        let camera = OrbitCamera {
            yaw: 0.,
            pitch: 0.,
            ..Default::default()
        };
        let line = |seg| g.seam_line(p, camera.view_projection(rect.aspect_ratio()), rect, seg);
        let hem = line(SeamSegment::whole(a[0].edge));
        assert!(pick(p, hem[hem.len() * 3 / 4], line).is_none());
        for segment in segments {
            let points = line(segment);
            let hit = pick(p, points[points.len() / 2], line);
            assert_eq!(hit, Some(SeamHit { seam: id, segment }));
        }
    }
}
