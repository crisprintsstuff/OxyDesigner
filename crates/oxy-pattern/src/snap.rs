//! Snapping for drawing and editing tools (`docs/PATTERN_SYSTEM.md` §5).
//!
//! All inputs and outputs are canvas (world) coordinates in metres. Tools
//! convert the snap radius from screen pixels using the current zoom.

use oxy_math::DVec2;

use crate::{EdgeId, LineId, Pattern, PieceId, VertexId};

/// Which snap targets are active.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapSettings {
    /// Capture radius in metres.
    pub radius: f64,
    pub vertices: bool,
    /// Ends of internal lines.
    pub line_ends: bool,
    pub midpoints: bool,
    /// Nearest point on any edge.
    pub edges: bool,
    /// Grid spacing in metres; `None` disables grid snapping.
    pub grid: Option<f64>,
}

impl Default for SnapSettings {
    fn default() -> Self {
        Self {
            radius: 0.005,
            vertices: true,
            line_ends: true,
            midpoints: true,
            edges: true,
            grid: None,
        }
    }
}

/// What a point snapped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SnapKind {
    Vertex(VertexId),
    LineEnd(LineId),
    Midpoint(EdgeId),
    /// A point on an edge at normalised arc length `u`.
    OnEdge(EdgeId, f64),
    Grid,
    /// Nothing within range; the point is the cursor.
    Free,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snapped {
    pub point: DVec2,
    pub kind: SnapKind,
}

/// Snap a cursor position. Priority: vertex, line end, midpoint, edge, grid. Pieces in
/// `ignore` (e.g. the piece being dragged) are skipped.
pub fn snap(
    pattern: &Pattern,
    cursor: DVec2,
    settings: &SnapSettings,
    ignore: &[PieceId],
) -> Snapped {
    let r = settings.radius;
    let live = |piece: PieceId| !ignore.contains(&piece);

    if settings.vertices {
        let best = pattern
            .vertices()
            .filter(|(_, v)| live(v.piece))
            .filter_map(|(id, _)| Some((id, pattern.vertex_world(id)?)))
            .map(|(id, p)| (p.distance(cursor), id, p))
            .filter(|(d, ..)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id, point)) = best {
            return Snapped {
                point,
                kind: SnapKind::Vertex(id),
            };
        }
    }

    if settings.line_ends {
        let best = pattern
            .lines()
            .filter(|(_, l)| live(l.piece))
            .filter_map(|(id, l)| Some((id, l, pattern.piece(l.piece)?.transform)))
            .flat_map(|(id, l, t)| [l.curve.start(), l.curve.end()].map(|q| (id, t.apply_point(q))))
            .map(|(id, p)| (p.distance(cursor), id, p))
            .filter(|(d, ..)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id, point)) = best {
            return Snapped {
                point,
                kind: SnapKind::LineEnd(id),
            };
        }
    }

    let edges: Vec<_> = pattern
        .edges()
        .filter(|(_, e)| live(e.piece))
        .filter_map(|(id, e)| {
            Some((
                id,
                pattern.piece(e.piece)?.transform,
                pattern.edge_curve(id)?,
            ))
        })
        .collect();

    if settings.midpoints {
        let best = edges
            .iter()
            .map(|(id, t, c)| (*id, t.apply_point(c.eval_normalized_length(0.5))))
            .map(|(id, p)| (p.distance(cursor), id, p))
            .filter(|(d, ..)| *d <= r)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id, point)) = best {
            return Snapped {
                point,
                kind: SnapKind::Midpoint(id),
            };
        }
    }

    if settings.edges {
        let best = edges
            .iter()
            .filter_map(|(id, t, c)| {
                let (param, d) = c.nearest(t.inverse().apply_point(cursor));
                (d <= r).then(|| {
                    let len = c.length();
                    let u = if len > 0.0 {
                        c.length_to(param) / len
                    } else {
                        0.0
                    };
                    (d, *id, u, t.apply_point(c.eval(param)))
                })
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, id, u, point)) = best {
            return Snapped {
                point,
                kind: SnapKind::OnEdge(id, u),
            };
        }
    }

    if let Some(g) = settings.grid.filter(|g| *g > 0.0) {
        let point = (cursor / g).round() * g;
        if point.distance(cursor) <= r {
            return Snapped {
                point,
                kind: SnapKind::Grid,
            };
        }
    }

    Snapped {
        point: cursor,
        kind: SnapKind::Free,
    }
}

/// Constrain `p` so the direction from `anchor` is a multiple of `step`
/// radians, keeping the projected length (Shift while drawing).
pub fn constrain_angle(anchor: DVec2, p: DVec2, step: f64) -> DVec2 {
    let d = p - anchor;
    let len = d.length();
    if len == 0.0 || step <= 0.0 {
        return p;
    }
    let angle = (d.y.atan2(d.x) / step).round() * step;
    let dir = DVec2::new(angle.cos(), angle.sin());
    anchor + dir * d.dot(dir).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Recorder, ops};
    use oxy_math::Transform2;

    fn square() -> (Pattern, PieceId) {
        let mut p = Pattern::new();
        let mut rec = Recorder::new(&mut p);
        let id = ops::create_rectangle(&mut rec, "sq", DVec2::new(1.0, 1.0), Transform2::IDENTITY)
            .unwrap();
        rec.finish();
        (p, id)
    }

    fn s(radius: f64) -> SnapSettings {
        SnapSettings {
            radius,
            grid: Some(0.1),
            ..Default::default()
        }
    }

    #[test]
    fn priority_vertex_midpoint_edge_grid_free() {
        let (p, _) = square();
        assert!(matches!(
            snap(&p, DVec2::new(1.004, 0.003), &s(0.01), &[]).kind,
            SnapKind::Vertex(_)
        ));
        let m = snap(&p, DVec2::new(0.503, 0.004), &s(0.01), &[]);
        assert!(matches!(m.kind, SnapKind::Midpoint(_)));
        assert!((m.point - DVec2::new(0.5, 0.0)).length() < 1e-9);
        let e = snap(&p, DVec2::new(0.25, -0.006), &s(0.01), &[]);
        match e.kind {
            SnapKind::OnEdge(_, u) => assert!((u - 0.25).abs() < 1e-6),
            k => panic!("{k:?}"),
        }
        assert!((e.point - DVec2::new(0.25, 0.0)).length() < 1e-9);
        let g = snap(&p, DVec2::new(2.304, 2.097), &s(0.01), &[]);
        assert_eq!(g.kind, SnapKind::Grid);
        assert!((g.point - DVec2::new(2.3, 2.1)).length() < 1e-9);
        assert_eq!(
            snap(&p, DVec2::new(2.35, 2.05), &s(0.01), &[]).kind,
            SnapKind::Free
        );
    }

    #[test]
    fn internal_line_ends_snap() {
        let (mut p, id) = square();
        let mut rec = Recorder::new(&mut p);
        let (a, b) = (DVec2::new(0.23, 0.31), DVec2::new(0.6, 0.31));
        let line = ops::add_internal_line(
            &mut rec,
            id,
            oxy_math::Curve2::line(a, b),
            crate::LineKind::Guide,
        )
        .unwrap();
        rec.finish();
        let near = DVec2::new(0.232, 0.308);
        let hit = snap(&p, near, &s(0.01), &[]);
        assert_eq!((hit.kind, hit.point), (SnapKind::LineEnd(line), a));
        let off = SnapSettings {
            line_ends: false,
            ..s(0.01)
        };
        assert_ne!(snap(&p, near, &off, &[]).point, a);
    }

    #[test]
    fn ignored_pieces_are_skipped() {
        let (p, id) = square();
        assert_eq!(
            snap(&p, DVec2::new(1.0, 1.0), &s(0.01), &[id]).kind,
            SnapKind::Grid
        );
    }

    #[test]
    fn angle_constraint() {
        let step = std::f64::consts::FRAC_PI_4;
        let q = constrain_angle(DVec2::ZERO, DVec2::new(1.0, 0.1), step);
        assert!((q - DVec2::new(1.0, 0.0)).length() < 1e-12);
        let q = constrain_angle(DVec2::ZERO, DVec2::new(1.0, 0.9), step);
        assert!((q.x - q.y).abs() < 1e-12);
    }
}
