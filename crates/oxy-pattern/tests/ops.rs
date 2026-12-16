#![allow(clippy::unwrap_used)] // test helpers may unwrap

use approx::assert_relative_eq;
use oxy_math::{Curve2, DVec2, Transform2};
use oxy_pattern::lint::{Issue, lint};
use oxy_pattern::ops::{self, EditError};
use oxy_pattern::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// Run an edit, returning its result and patch.
fn edit<R>(p: &mut Pattern, f: impl FnOnce(&mut Recorder<'_>) -> R) -> (R, Patch) {
    let mut rec = Recorder::new(p);
    let r = f(&mut rec);
    (r, rec.finish())
}

fn rect(p: &mut Pattern, w: f64, h: f64, at: DVec2) -> PieceId {
    edit(p, |r| {
        ops::create_rectangle(r, "rect", v(w, h), Transform2::from_translation(at))
    })
    .0
    .unwrap()
}

#[test]
fn rectangle_has_four_ccw_edges_and_correct_area() {
    let mut p = Pattern::new();
    let id = rect(&mut p, 0.5, 0.3, v(1.0, 2.0));
    assert_eq!(p.piece_edges(id).len(), 4);
    assert_relative_eq!(p.piece_area(id), 0.15, epsilon = 1e-12);
    let b = p.piece_bounds(id);
    assert_relative_eq!(b.min.x, 1.0, epsilon = 1e-9);
    assert_relative_eq!(b.max.y, 2.3, epsilon = 1e-9);
    assert!(lint(&p).is_empty());
}

#[test]
fn clockwise_input_is_reversed() {
    let mut p = Pattern::new();
    let pts = [v(0.0, 0.0), v(0.0, 1.0), v(1.0, 1.0), v(1.0, 0.0)];
    let (id, _) = edit(&mut p, |r| {
        ops::create_polygon_piece(r, "cw", &pts, Transform2::IDENTITY)
    });
    assert_relative_eq!(p.piece_area(id.unwrap()), 1.0, epsilon = 1e-12);
}

#[test]
fn invalid_outlines_are_rejected_without_changes() {
    let mut p = Pattern::new();
    let bowtie = [v(0.0, 0.0), v(1.0, 1.0), v(1.0, 0.0), v(0.0, 1.0)];
    let (r, patch) = edit(&mut p, |r| {
        ops::create_polygon_piece(r, "x", &bowtie, Transform2::IDENTITY)
    });
    assert_eq!(r, Err(EditError::SelfIntersecting));
    assert!(patch.is_empty());
    let (r, _) = edit(&mut p, |r| {
        ops::create_polygon_piece(r, "x", &bowtie[..2], Transform2::IDENTITY)
    });
    assert_eq!(r, Err(EditError::TooFewPoints(2)));
    assert_eq!(p.piece_count(), 0);
}

#[test]
fn ellipse_area_matches_analytic() {
    let mut p = Pattern::new();
    let (id, _) = edit(&mut p, |r| {
        ops::create_ellipse(r, "e", v(0.3, 0.2), Transform2::IDENTITY)
    });
    let exact = std::f64::consts::PI * 0.3 * 0.2;
    assert_relative_eq!(p.piece_area(id.unwrap()), exact, max_relative = 1e-3);
}

#[test]
fn split_edge_keeps_shape_and_remaps_notches_and_seams() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 0.5, v(0.0, 0.0));
    let b = rect(&mut p, 1.0, 0.5, v(2.0, 0.0));
    let ea = p.piece_edges(a)[0]; // bottom edge of a, 1 m long
    let eb = p.piece_edges(b)[0];
    let ((), _) = edit(&mut p, |r| {
        ops::add_notch(r, ea, 0.25).unwrap();
        ops::add_notch(r, ea, 0.75).unwrap();
        ops::add_seam(
            r,
            vec![SeamSegment {
                edge: ea,
                u0: 0.2,
                u1: 0.8,
            }],
            vec![SeamSegment {
                edge: eb,
                u0: 0.8,
                u1: 0.2,
            }],
            false,
        )
        .unwrap();
    });
    let area_before = p.piece_area(a);
    let (vtx, _) = edit(&mut p, |r| ops::split_edge(r, ea, 0.5));
    let vtx = vtx.unwrap();

    assert_eq!(p.piece_edges(a).len(), 5);
    assert_relative_eq!(p.piece_area(a), area_before, epsilon = 1e-12);
    assert_relative_eq!(p.vertex_world(vtx).unwrap().x, 0.5, epsilon = 1e-9);
    assert!(lint(&p).is_empty(), "{:?}", lint(&p));

    // Notches moved onto the two halves at their same absolute position.
    let edges = p.piece_edges(a);
    let (left, right) = (edges[0], edges[1]);
    assert_eq!(p.edge(left).unwrap().notches, vec![Notch { u: 0.5 }]);
    assert_eq!(p.edge(right).unwrap().notches, vec![Notch { u: 0.5 }]);

    // The seam side on a now spans two segments with the same total length.
    let (_, seam) = p.seams().next().unwrap();
    assert_eq!(seam.side_a.len(), 2);
    assert_relative_eq!(p.seam_side_length(&seam.side_a), 0.6, epsilon = 1e-9);
    assert_eq!(seam.side_a[0].edge, left);
    assert_relative_eq!(seam.side_a[0].u0, 0.4, epsilon = 1e-12);

    // Splitting the descending side keeps its direction.
    let (_, _) = edit(&mut p, |r| ops::split_edge(r, eb, 0.5));
    let (_, seam) = p.seams().next().unwrap();
    assert_eq!(seam.side_b.len(), 2);
    assert!(seam.side_b.iter().all(|g| g.u0 > g.u1));
    assert_ne!(
        seam.side_b[0].edge, eb,
        "descending side starts on the far half"
    );
}

#[test]
fn moving_a_vertex_moves_adjacent_control_points() {
    let mut p = Pattern::new();
    let (id, _) = edit(&mut p, |r| {
        ops::create_ellipse(r, "e", v(0.2, 0.2), Transform2::from_rotation(1.0))
    });
    let id = id.unwrap();
    let vtx = p.piece_vertices(id)[0];
    let before = p.vertex_world(vtx).unwrap();
    let edge0 = p.piece_edges(id)[0];
    let EdgeShape::Cubic { c1, .. } = p.edge(edge0).unwrap().shape else {
        panic!()
    };
    edit(&mut p, |r| ops::move_vertices(r, &[vtx], v(0.05, 0.0)))
        .0
        .unwrap();
    // World delta is honoured despite the piece rotation.
    assert_relative_eq!(
        (p.vertex_world(vtx).unwrap() - before).x,
        0.05,
        epsilon = 1e-12
    );
    let EdgeShape::Cubic { c1: c1_after, .. } = p.edge(edge0).unwrap().shape else {
        panic!()
    };
    assert_relative_eq!((c1_after - c1).length(), 0.05, epsilon = 1e-12);
}

#[test]
fn delete_piece_removes_its_seams_and_lines() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 1.0, v(0.0, 0.0));
    let b = rect(&mut p, 1.0, 1.0, v(2.0, 0.0));
    let (ea, eb) = (p.piece_edges(a)[1], p.piece_edges(b)[3]);
    edit(&mut p, |r| {
        ops::add_seam(
            r,
            vec![SeamSegment::whole(ea)],
            vec![SeamSegment::whole(eb)],
            true,
        )
        .unwrap();
        ops::add_internal_line(r, a, Curve2::line(v(0.1, 0.1), v(0.9, 0.9)), LineKind::Fold)
            .unwrap();
    });
    edit(&mut p, |r| ops::delete_piece(r, a)).0.unwrap();
    assert_eq!(p.piece_count(), 1);
    assert_eq!(p.seams().count(), 0);
    assert_eq!(p.lines().count(), 0);
    assert_eq!(p.vertices().count(), 4);
    assert!(lint(&p).is_empty());
}

#[test]
fn patch_reverts_and_reapplies_exactly() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 1.0, v(0.0, 0.0));
    let start = p.clone();
    let e = p.piece_edges(a)[2];
    let ((), patch) = edit(&mut p, |r| {
        ops::split_edge(r, e, 0.3).unwrap();
        ops::translate_pieces(r, &[a], v(0.1, 0.2)).unwrap();
    });
    let end = p.clone();
    assert_eq!(
        patch.affected_pieces().into_iter().collect::<Vec<_>>(),
        vec![a]
    );
    patch.revert(&mut p);
    assert_eq!(p, start);
    patch.apply(&mut p);
    assert_eq!(p, end);
}

#[test]
fn abort_restores_the_pattern() {
    let mut p = Pattern::new();
    rect(&mut p, 1.0, 1.0, v(0.0, 0.0));
    let start = p.clone();
    let mut rec = Recorder::new(&mut p);
    ops::create_rectangle(&mut rec, "tmp", v(0.2, 0.2), Transform2::IDENTITY).unwrap();
    rec.abort();
    assert_eq!(p, start);
}

#[test]
fn hit_test_prefers_vertices_then_edges_then_pieces() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 1.0, v(0.0, 0.0));
    let tol = 0.01;
    assert!(matches!(
        p.hit_test(v(1.005, 1.0), tol),
        Some(Hit::Vertex(_))
    ));
    match p.hit_test(v(0.5, -0.004), tol) {
        Some(Hit::Edge(e, u)) => {
            assert_eq!(e, p.piece_edges(a)[0]);
            assert_relative_eq!(u, 0.5, epsilon = 1e-6);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(p.hit_test(v(0.5, 0.5), tol), Some(Hit::Piece(a)));
    assert_eq!(p.hit_test(v(3.0, 3.0), tol), None);
}

#[test]
fn lint_reports_seam_length_mismatch() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 0.5, v(0.0, 0.0));
    let (ea, eb) = (p.piece_edges(a)[0], p.piece_edges(a)[1]);
    edit(&mut p, |r| {
        ops::add_seam(
            r,
            vec![SeamSegment::whole(ea)],
            vec![SeamSegment::whole(eb)],
            false,
        )
    })
    .0
    .unwrap();
    assert!(matches!(lint(&p)[..], [Issue::SeamLengthMismatch { .. }]));
}

#[test]
fn json_roundtrip_preserves_everything() {
    let mut p = Pattern::new();
    let a = rect(&mut p, 1.0, 0.5, v(0.0, 0.0));
    edit(&mut p, |r| {
        ops::create_ellipse(r, "e", v(0.1, 0.2), Transform2::from_rotation(0.3))
    })
    .0
    .unwrap();
    let e = p.piece_edges(a)[0];
    edit(&mut p, |r| ops::add_notch(r, e, 0.5)).0.unwrap();
    let json = serde_json::to_string_pretty(&p).unwrap();
    let back: Pattern = serde_json::from_str(&json).unwrap();
    assert_eq!(back, p);
}

#[test]
fn quad_through_passes_through_point() {
    let (a, b, m) = (v(0.0, 0.0), v(1.0, 0.0), v(0.4, 0.3));
    let EdgeShape::Quad { c } = ops::quad_through(a, b, m) else {
        panic!()
    };
    let mid = Curve2::quad(a, c, b).eval(0.5);
    assert!((mid - m).length() < 1e-12);
}

#[test]
fn sewing_range_rejects_invalid_coordinates_or_a_stale_edge() {
    let mut p = Pattern::new();
    let piece = rect(&mut p, 0.4, 0.3, DVec2::ZERO);
    let edges = p.piece_edges(piece);
    let a = SeamSegment::whole(edges[0]);
    let b = SeamSegment::whole(edges[2]);
    let id = edit(&mut p, |r| ops::add_seam(r, vec![a], vec![b], true))
        .0
        .unwrap();
    let original = p.clone();
    for range in [
        SeamSegment { u0: f64::NAN, ..a },
        SeamSegment { u1: 1.1, ..a },
        SeamSegment { u0: 1., ..a },
        b,
    ] {
        assert!(
            edit(&mut p, |r| ops::set_seam_range(r, id, false, 0, range))
                .0
                .is_err()
        );
        assert_eq!(p, original);
    }
    assert!(
        edit(&mut p, |r| ops::set_seam_range(r, id, false, 1, a))
            .0
            .is_err()
    );
    assert_eq!(p, original);
}
