//! Endpoint drags in both panes use the stored edge's normalised arc length.
mod creation;
pub(crate) use creation::PartialDraft;

use crate::{
    app::OxyApp,
    canvas_tools::{ToolState, View},
};
use eframe::egui::{self, Pos2};
use oxy_doc::PatternCommand;
use oxy_pattern::{EdgeId, Seam, SeamId, SeamSegment};

/// Touching endpoints are legal. Only shared lengths count as overlap.
pub(crate) fn overlaps(pattern: &oxy_pattern::Pattern, id: Option<SeamId>, seam: &Seam) -> bool {
    let ranges = seam.side_a.iter().chain(&seam.side_b);
    ranges.clone().enumerate().any(|(index, a)| {
        let others = pattern
            .seams()
            .filter(|(other, _)| Some(*other) != id)
            .flat_map(|(_, s)| s.side_a.iter().chain(&s.side_b));
        ranges.clone().skip(index + 1).chain(others).any(|b| {
            a.edge == b.edge
                && a.u0.min(a.u1).max(b.u0.min(b.u1)) < a.u0.max(a.u1).min(b.u0.max(b.u1))
        })
    })
}

#[derive(Debug)]
pub(crate) struct RangeDrag {
    id: SeamId,
    revision: u64,
    in_3d: bool,
    side_b: bool,
    index: usize,
    end: bool,
    preview: Seam,
}

impl ToolState {
    pub(crate) fn preview<'a>(&'a self, id: SeamId, seam: &'a Seam) -> &'a Seam {
        self.range_drag
            .as_ref()
            .filter(|d| d.id == id)
            .map_or(seam, |d| &d.preview)
    }
}

// Samples are sorted by material coordinate, including on reversed sides.
pub(crate) fn point(path: &[(f64, Pos2)], u: f64) -> Option<Pos2> {
    let pair = path.windows(2).find(|w| w[0].0 <= u && u <= w[1].0)?;
    let [(a, p), (b, q)] = [pair[0], pair[1]];
    Some(p.lerp(q, ((u - a) / (b - a)) as f32))
}

pub(crate) fn clip(path: &[(f64, Pos2)], seg: SeamSegment) -> Vec<Pos2> {
    let (lo, hi) = (seg.u0.min(seg.u1), seg.u0.max(seg.u1));
    let (Some(a), Some(b)) = (point(path, lo), point(path, hi)) else {
        return vec![];
    };
    let mut line = vec![a];
    line.extend(
        path.iter()
            .filter(|(u, _)| lo < *u && *u < hi)
            .map(|(_, p)| *p),
    );
    line.push(b);
    if seg.u1 < seg.u0 {
        line.reverse();
    }
    line
}

fn nearest(path: &[(f64, Pos2)], pos: Pos2) -> Option<(f64, f32)> {
    path.windows(2)
        .map(|w| {
            let [(a, p), (b, q)] = [w[0], w[1]];
            let v = q - p;
            let t = ((pos - p).dot(v) / v.length_sq().max(1e-8)).clamp(0., 1.);
            (a + (b - a) * f64::from(t), pos.distance(p + t * v))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

impl RangeDrag {
    fn segment(&mut self) -> &mut SeamSegment {
        if self.side_b {
            &mut self.preview.side_b[self.index]
        } else {
            &mut self.preview.side_a[self.index]
        }
    }

    fn update(&mut self, u: f64) {
        let end = self.end;
        let s = self.segment();
        let (moving, fixed) = if end {
            (&mut s.u1, s.u0)
        } else {
            (&mut s.u0, s.u1)
        };
        // Crossing the other handle would silently reverse this part.
        if (u - fixed).signum() == (*moving - fixed).signum() && (u - fixed).abs() > 1e-5 {
            *moving = u;
        }
    }
}

impl OxyApp {
    // Return the handle and the nearest material coordinate on its full
    // edge so trimmed ranges can be extended again.
    fn project_range(
        &self,
        edge: EdgeId,
        u: f64,
        view: Option<View>,
        rect: egui::Rect,
        pos: Pos2,
    ) -> Option<(Pos2, f64, f32)> {
        let p = self.doc.pattern();
        if let Some(view) = view {
            let transform = p.piece(p.edge(edge)?.piece)?.transform;
            let curve = p.edge_curve(edge)?;
            let len = curve.length();
            if len <= 0. {
                return None;
            }
            let at = |t| view.to_screen(transform.apply_point(curve.eval(t)));
            let (t, _) = curve.nearest(transform.inverse().apply_point(view.to_world(pos)));
            Some((
                at(curve.t_at_length(u * len)),
                (curve.length_to(t) / len).clamp(0., 1.),
                pos.distance(at(t)),
            ))
        } else {
            let path = self.garment.edge_path(
                p,
                self.camera3d.view_projection(rect.aspect_ratio()),
                rect,
                edge,
            );
            let (target, distance) = nearest(&path, pos)?;
            Some((point(&path, u)?, target, distance))
        }
    }

    /// Own only primary drags that began on a selected seam handle.
    pub(crate) fn range_input(&mut self, response: &egui::Response, view: Option<View>) -> bool {
        let three = view.is_none();
        let Some(id) = self.tools.selected_seam else {
            return false;
        };
        let Some(seam) = self.doc.pattern().seam(id) else {
            return false;
        };
        let (origin, pos, escape) = response.ctx.input(|i| {
            (
                i.pointer.press_origin(),
                i.pointer.interact_pos(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if response.drag_started_by(egui::PointerButton::Primary)
            && let (Some(origin), Some(pos)) = (origin, pos)
            && (!three || self.garment.can_select())
        {
            let mut best = f32::INFINITY;
            for (side_b, side) in [(false, &seam.side_a), (true, &seam.side_b)] {
                for (index, s) in side.iter().enumerate() {
                    for (end, u) in [(false, s.u0), (true, s.u1)] {
                        let Some((handle, _, offset)) =
                            self.project_range(s.edge, u, view, response.rect, pos)
                        else {
                            continue;
                        };
                        let distance = origin.distance(handle);
                        if distance > 9. {
                            continue;
                        }
                        // At shared corners prefer the edge the user dragged along.
                        let score = distance + offset;
                        if score < best {
                            best = score;
                            self.tools.range_drag = Some(RangeDrag {
                                id,
                                revision: self.doc.revision(),
                                in_3d: three,
                                side_b,
                                index,
                                end,
                                preview: seam.clone(),
                            });
                        }
                    }
                }
            }
        }
        if !self
            .tools
            .range_drag
            .as_ref()
            .is_some_and(|d| d.in_3d == three)
        {
            return false;
        }
        let mut drag = self.tools.range_drag.take().expect("active range");
        if escape
            || drag.id != id
            || drag.revision != self.doc.revision()
            || (three && !self.garment.can_select())
        {
            return true;
        }
        let edge = drag.segment().edge;
        let Some((_, u, _)) =
            pos.and_then(|p| self.project_range(edge, 0., view, response.rect, p))
        else {
            return true;
        };
        drag.update(u);
        if response.drag_stopped_by(egui::PointerButton::Primary) {
            if drag.preview != *seam {
                self.run(PatternCommand::SetSeamRange {
                    seam: id,
                    side_b: drag.side_b,
                    index: drag.index,
                    range: *drag.segment(),
                });
            }
        } else if response.dragged() {
            self.tools.range_drag = Some(drag);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn projected_edits_interpolate_nonuniform_samples_and_reverse() {
        let path = [
            (0., pos2(0., 0.)),
            (0.25, pos2(10., 0.)),
            (1., pos2(10., 30.)),
        ];
        let (u, _) = nearest(&path, pos2(12., 15.)).unwrap();
        assert_eq!(u, 0.625);
        let seg = SeamSegment {
            edge: EdgeId(1),
            u0: u,
            u1: 0.125,
        };
        assert_eq!(
            clip(&path, seg),
            [pos2(10., 15.), pos2(10., 0.), pos2(5., 0.)]
        );
        let mut drag = RangeDrag {
            id: SeamId(1),
            revision: 0,
            in_3d: true,
            side_b: true,
            index: 0,
            end: false,
            preview: Seam {
                side_a: vec![SeamSegment::whole(EdgeId(2))],
                side_b: vec![seg],
                reversed: true,
                ease: 0.,
            },
        };
        drag.update(0.);
        assert_eq!(*drag.segment(), seg);
        drag.update(1.);
        assert_eq!(drag.segment().u0, 1.);
        let mut second = SeamSegment::whole(seg.edge);
        second.u1 = seg.u1;
        drag.preview.side_a.push(second);
        let p = oxy_pattern::Pattern::new();
        assert!(!overlaps(&p, Some(drag.id), &drag.preview));
        drag.preview.side_a[1].u1 += 0.01;
        assert!(overlaps(&p, Some(drag.id), &drag.preview));
    }
}
