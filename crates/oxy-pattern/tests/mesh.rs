#![allow(clippy::unwrap_used)] // test helpers may unwrap

use oxy_math::{Curve2, DVec2, Transform2, polygon};
use oxy_pattern::mesh::{PieceMesh, mesh_piece};
use oxy_pattern::*;
use proptest::prelude::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn with<R>(p: &mut Pattern, f: impl FnOnce(&mut Recorder<'_>) -> R) -> R {
    let mut rec = Recorder::new(p);
    let r = f(&mut rec);
    rec.finish();
    r
}

/// Structural checks every mesh must pass.
fn check_valid(p: &Pattern, piece: PieceId, m: &PieceMesh) {
    // All triangles counter-clockwise with positive area.
    for t in &m.triangles {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        assert!(
            (b - a).perp_dot(c - a) > 0.0,
            "inverted or degenerate triangle"
        );
    }
    // Watertight, no overlaps: triangle areas add up to the sampled outline's area.
    let boundary: Vec<DVec2> = m
        .boundary
        .iter()
        .map(|b| m.positions[b.vertex as usize])
        .collect();
    let outline_area = polygon::signed_area(&boundary);
    assert!(
        (m.area() - outline_area).abs() <= 1e-9 * outline_area.max(1.0),
        "area {} vs {}",
        m.area(),
        outline_area
    );
    // Boundary vertices really lie on their edge at the reported u (within 0.5 mm).
    for b in &m.boundary {
        let on_edge = p.point_on_edge(b.edge, b.u).unwrap();
        assert!(
            on_edge.distance(m.positions[b.vertex as usize]) < 5e-4,
            "boundary mapping off"
        );
    }
    // Every outline corner is an exact mesh vertex.
    for vid in p.piece_vertices(piece) {
        let c = p.vertex(vid).unwrap().pos;
        assert!(
            m.positions.iter().any(|q| q.distance(c) < 1e-12),
            "corner missing"
        );
    }
    // Resolution follows the particle distance: the mean edge length is
    // within ±30 % of it and no edge is longer than twice it. (The area
    // limit alone does not bound single edges: a 25°-minimum triangle can
    // be long and flat.)
    let d = p.piece(piece).unwrap().particle_distance;
    let lens: Vec<f64> = m
        .triangles
        .iter()
        .flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3])))
        .map(|(a, b)| m.positions[a as usize].distance(m.positions[b as usize]))
        .collect();
    let mean = lens.iter().sum::<f64>() / lens.len() as f64;
    assert!(
        (0.7 * d..=1.3 * d).contains(&mean),
        "mean edge {mean} for d = {d}"
    );
    let longest = lens.iter().copied().fold(0.0, f64::max);
    assert!(longest <= 2.0 * d, "edge {longest} too long for d = {d}");
}

#[test]
fn rectangle_mesh_is_valid_and_high_quality() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(0.5, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    assert!(m.refinement_complete);
    assert!(m.min_angle_deg() >= 25.0, "min angle {}", m.min_angle_deg());
    assert!((m.area() - 0.15).abs() < 1e-12);
    // ~0.15 m² at 20 mm → a few hundred triangles.
    assert!(
        (200..2000).contains(&m.triangles.len()),
        "{}",
        m.triangles.len()
    );
    // Boundary walks counter-clockwise around the outline.
    let b: Vec<DVec2> = m
        .boundary
        .iter()
        .map(|b| m.positions[b.vertex as usize])
        .collect();
    assert!(polygon::signed_area(&b) > 0.0);
}

#[test]
fn curved_pieces_follow_their_curves() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_ellipse(r, "e", v(0.2, 0.12), Transform2::IDENTITY)
    })
    .unwrap();
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    let exact = std::f64::consts::PI * 0.2 * 0.12;
    assert!(
        (m.area() - exact).abs() / exact < 0.005,
        "area {} vs {exact}",
        m.area()
    );
    assert!(m.min_angle_deg() >= 25.0, "min angle {}", m.min_angle_deg());
}

#[test]
fn notches_and_seam_ends_become_vertices() {
    let mut p = Pattern::new();
    let a = with(&mut p, |r| {
        ops::create_rectangle(r, "a", v(0.4, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let b = with(&mut p, |r| {
        ops::create_rectangle(
            r,
            "b",
            v(0.4, 0.3),
            Transform2::from_translation(v(1.0, 0.0)),
        )
    })
    .unwrap();
    let ea = p.piece_edges(a)[0];
    let eb = p.piece_edges(b)[2];
    with(&mut p, |r| {
        ops::add_notch(r, ea, 0.37).unwrap();
        ops::add_seam(
            r,
            vec![SeamSegment {
                edge: ea,
                u0: 0.13,
                u1: 0.91,
            }],
            vec![SeamSegment::whole(eb)],
            false,
        )
        .unwrap();
    });
    let m = mesh_piece(&p, a).unwrap();
    check_valid(&p, a, &m);
    for u in [0.37, 0.13, 0.91] {
        assert!(
            m.boundary
                .iter()
                .any(|bv| bv.edge == ea && (bv.u - u).abs() < 1e-9),
            "no vertex at u = {u}"
        );
    }
}

#[test]
fn internal_lines_become_edges_and_outside_lines_are_skipped() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(0.4, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let inside = with(&mut p, |r| {
        ops::add_internal_line(
            r,
            id,
            Curve2::line(v(0.1, 0.1), v(0.3, 0.2)),
            LineKind::Fold,
        )
    })
    .unwrap();
    let crossing = with(&mut p, |r| {
        ops::add_internal_line(
            r,
            id,
            Curve2::line(v(0.2, 0.1), v(0.6, 0.1)),
            LineKind::Fold,
        )
    })
    .unwrap();
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    assert_eq!(m.skipped_lines, vec![crossing]);
    let (line, verts) = &m.lines[0];
    assert_eq!(*line, inside);
    let has_edge = |a: u32, b: u32| {
        m.triangles.iter().any(|t| {
            (0..3).any(|k| (t[k], t[(k + 1) % 3]) == (a, b) || (t[k], t[(k + 1) % 3]) == (b, a))
        })
    };
    assert!(verts.len() >= 11, "line sampled at ~20 mm: {}", verts.len());
    assert!(
        verts.windows(2).all(|w| has_edge(w[0], w[1])),
        "line is not made of mesh edges"
    );
}

#[test]
fn finer_particle_distance_gives_more_triangles() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(0.3, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let coarse = mesh_piece(&p, id).unwrap().triangles.len();
    with(&mut p, |r| ops::set_particle_distance(r, id, 0.01)).unwrap();
    let fine = mesh_piece(&p, id).unwrap().triangles.len();
    assert!(fine > 3 * coarse, "{coarse} -> {fine}");
}

/// Performance target from the plan: a 1 m² piece at 10 mm in under 30 ms
/// (release build). Run with `cargo test --release -p oxy-pattern -- --ignored`.
#[test]
#[ignore = "timing; run in release"]
fn one_square_metre_at_10mm_is_fast() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(1.0, 1.0), Transform2::IDENTITY)
    })
    .unwrap();
    with(&mut p, |r| ops::set_particle_distance(r, id, 0.01)).unwrap();
    let start = std::time::Instant::now();
    let m = mesh_piece(&p, id).unwrap();
    let ms = start.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "1 m² at 10 mm: {} vertices, {} triangles in {ms:.1} ms",
        m.positions.len(),
        m.triangles.len()
    );
    assert!(ms < 30.0, "{ms:.1} ms");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(60))]

    /// Random star-shaped pieces (sorted angles, random radii, some edges
    /// curved) mesh validly at random particle distances.
    #[test]
    fn random_pieces_mesh_validly(
        radii in prop::collection::vec(0.08..0.3f64, 4..10),
        jitter in prop::collection::vec(0.0..0.6f64, 10),
        curved in prop::collection::vec(any::<bool>(), 10),
        d in 0.01..0.04f64,
    ) {
        let n = radii.len();
        let pts: Vec<DVec2> = (0..n)
            .map(|i| {
                let a = (i as f64 + jitter[i]) / n as f64 * std::f64::consts::TAU;
                v(a.cos(), a.sin()) * radii[i]
            })
            .collect();
        let shapes: Vec<EdgeShape> = (0..n)
            .map(|i| {
                if curved[i] {
                    // Gentle outward bulge so the outline stays simple.
                    let (a, b) = (pts[i], pts[(i + 1) % n]);
                    EdgeShape::Quad { c: (a + b) * 0.5 * 1.1 }
                } else {
                    EdgeShape::Line
                }
            })
            .collect();
        let mut p = Pattern::new();
        let Ok(id) = with(&mut p, |r| ops::create_piece(r, "s", &pts, &shapes, Transform2::IDENTITY)) else {
            return Ok(()); // self-intersecting input is rejected upstream
        };
        with(&mut p, |r| ops::set_particle_distance(r, id, d)).unwrap();
        let m = mesh_piece(&p, id).unwrap();
        check_valid(&p, id, &m);
        prop_assert!(m.refinement_complete);
    }
}

/// Smallest angle among triangles outside the refinement's documented
/// exceptions near corners. spade does not refine a triangle that
/// (a) touches an outline corner, or (b) has its shortest edge joining the
/// two outline edges that meet at a corner. Rule (b) is meant for sharp
/// input angles, but spade applies it at every corner.
fn min_angle_outside_corner_exceptions(p: &Pattern, piece: PieceId, m: &PieceMesh) -> f64 {
    let corners: Vec<DVec2> = p
        .piece_vertices(piece)
        .iter()
        .map(|v| p.vertex(*v).unwrap().pos)
        .collect();
    let is_corner = |i: u32| {
        corners
            .iter()
            .any(|c| c.distance(m.positions[i as usize]) < 1e-12)
    };
    let outline = p.piece_edges(piece);
    let pos_in_outline = |e: EdgeId| outline.iter().position(|x| *x == e);
    let edge_of: std::collections::HashMap<u32, usize> = m
        .boundary
        .iter()
        .filter_map(|b| Some((b.vertex, pos_in_outline(b.edge)?)))
        .collect();
    let n = outline.len();
    let spans_corner = |a: u32, b: u32| match (edge_of.get(&a), edge_of.get(&b)) {
        (Some(&i), Some(&j)) => (i + 1) % n == j || (j + 1) % n == i,
        _ => false,
    };
    m.triangles
        .iter()
        .filter(|t| !t.iter().any(|&i| is_corner(i)))
        .filter(|t| {
            let q = t.map(|i| m.positions[i as usize]);
            let k = (0..3)
                .min_by(|&x, &y| {
                    q[x].distance(q[(x + 1) % 3])
                        .total_cmp(&q[y].distance(q[(y + 1) % 3]))
                })
                .unwrap();
            !spans_corner(t[k], t[(k + 1) % 3])
        })
        .map(|t| oxy_mesh::region::triangle_min_angle(t.map(|i| m.positions[i as usize])))
        .fold(180.0, f64::min)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(60))]

    /// Acceptance criterion (P1.6): minimum angle ≥ 25° outside the
    /// refinement's corner exceptions (see `min_angle_outside_corner_exceptions`).
    #[test]
    fn quality_away_from_corners(
        radii in prop::collection::vec(0.08..0.3f64, 4..10),
        jitter in prop::collection::vec(0.0..0.6f64, 10),
        d in 0.01..0.04f64,
    ) {
        let n = radii.len();
        let pts: Vec<DVec2> = (0..n)
            .map(|i| {
                let a = (i as f64 + jitter[i]) / n as f64 * std::f64::consts::TAU;
                v(a.cos(), a.sin()) * radii[i]
            })
            .collect();
        let mut p = Pattern::new();
        let Ok(id) = with(&mut p, |r| ops::create_polygon_piece(r, "s", &pts, Transform2::IDENTITY)) else {
            return Ok(());
        };
        with(&mut p, |r| ops::set_particle_distance(r, id, d)).unwrap();
        let m = mesh_piece(&p, id).unwrap();
        let a = min_angle_outside_corner_exceptions(&p, id, &m);
        prop_assert!(a >= 25.0 - 1e-6, "min angle {a}");
    }
}

/// Mesh a star-shaped polygon (the property tests' construction) and check
/// validity and the 25° criterion.
fn check_star(radii: &[f64], jitter: &[f64], d: f64) {
    let n = radii.len();
    let pts: Vec<DVec2> = (0..n)
        .map(|i| {
            let a = (i as f64 + jitter[i]) / n as f64 * std::f64::consts::TAU;
            v(a.cos(), a.sin()) * radii[i]
        })
        .collect();
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_polygon_piece(r, "s", &pts, Transform2::IDENTITY)
    })
    .unwrap();
    with(&mut p, |r| ops::set_particle_distance(r, id, d)).unwrap();
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    let a = min_angle_outside_corner_exceptions(&p, id, &m);
    assert!(a >= 25.0 - 1e-6, "min angle {a}");
}

/// Found on CI (24.68°): pre-split straight edges triggered spade's
/// corner rule at 180° sample points.
#[test]
fn regression_presplit_boundary_case() {
    check_star(
        &[
            0.22900961949286971,
            0.28988078334291284,
            0.13727416542973844,
            0.25303032371282097,
            0.19385964817004384,
            0.10829458832760563,
        ],
        &[
            0.5630777044680193,
            0.3135729079814211,
            0.3360314506506883,
            0.15091491684664474,
            0.5195462565838502,
            0.046207581764140714,
        ],
        0.03427559314654714,
    );
}

/// Found while fixing the case above (24.86°): smoothing scored by
/// `area / Σ edge²` pulled one triangle below the angle limit.
#[test]
fn regression_smoothing_case() {
    check_star(
        &[
            0.17983567846646634,
            0.11074957204194802,
            0.23252287314045988,
            0.1539384088397997,
        ],
        &[
            0.0401988613253494,
            0.121633733945685,
            0.23047240384414655,
            0.46389360659981255,
        ],
        0.03828336942202257,
    );
}

#[test]
fn moving_a_cuff_carries_its_pin_and_undo_restores_it() {
    let mut p = Pattern::new();
    let piece = with(&mut p, |r| {
        ops::create_rectangle(r, "cuff", v(0.4, 0.2), Transform2::IDENTITY)
    })
    .unwrap();
    let end = p.edge(p.piece_edges(piece)[0]).unwrap().b;
    let pin = Pin {
        piece,
        local: v(0.2, 0.),
        target: oxy_math::Vec3::Y,
    };
    with(&mut p, |r| r.scene_mut().pins.push(pin));
    let mut rec = Recorder::new(&mut p);
    ops::move_vertices(&mut rec, &[end], v(0.02, 0.)).unwrap();
    let patch = rec.finish();
    assert!(p.scene().pins[0].local.distance(v(0.21, 0.)) < 1e-9);
    assert_eq!(p.scene().pins[0].target, pin.target);
    patch.revert(&mut p);
    assert_eq!(p.scene().pins, [pin]);
}

fn add_line(p: &mut Pattern, id: PieceId, a: DVec2, b: DVec2, kind: LineKind) -> LineId {
    with(p, |r| {
        let l = ops::add_internal_line(r, id, Curve2::line(a, b), kind)?;
        ops::set_line_fold(r, l, kind, 1.0)?;
        Ok::<_, EditError>(l)
    })
    .unwrap()
}

#[test]
fn folds_run_edge_to_edge_and_guides_leave_the_mesh_alone() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(0.4, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let plain = mesh_piece(&p, id).unwrap();
    add_line(&mut p, id, v(0.1, 0.1), v(0.3, 0.2), LineKind::Guide);
    assert_eq!(mesh_piece(&p, id).unwrap().positions, plain.positions);

    // A hem crease drawn a few millimetres short of one side, one crossing
    // diagonally between corners, and one running along the edge (skipped).
    let hem = add_line(&mut p, id, v(0.0, 0.04), v(0.397, 0.04), LineKind::Fold);
    let along = add_line(&mut p, id, v(0.0, 0.299), v(0.4, 0.299), LineKind::Fold);
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    assert_eq!(m.skipped_lines, vec![along]);
    assert!(m.min_angle_deg() > 10.0, "{}", m.min_angle_deg());
    let (line, verts) = &m.lines[0];
    assert_eq!(*line, hem);
    let on_boundary = |i: u32| m.boundary.iter().any(|b| b.vertex == i);
    assert!(on_boundary(verts[0]) && on_boundary(*verts.last().unwrap()));
    assert!(m.positions[*verts.last().unwrap() as usize].distance(v(0.4, 0.04)) < 1e-9);
    let edges: std::collections::BTreeSet<(u32, u32)> = m
        .triangles
        .iter()
        .flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3])))
        .collect();
    assert!(
        verts
            .windows(2)
            .all(|w| edges.contains(&(w[0], w[1])) && edges.contains(&(w[1], w[0]))),
        "every part of the crease has cloth on both sides"
    );
    assert_eq!(
        lint::lint(&p),
        vec![lint::Issue::FoldOutsidePiece(along)],
        "the unusable crease is reported"
    );
}

#[test]
fn darted_pieces_mesh_cleanly_up_to_the_tip() {
    let mut p = Pattern::new();
    let id = with(&mut p, |r| {
        ops::create_rectangle(r, "r", v(0.4, 0.3), Transform2::IDENTITY)
    })
    .unwrap();
    let edge = p.piece_edges(id)[0];
    let apex = v(0.2, 0.12);
    with(&mut p, |r| {
        ops::create_dart(
            r,
            Dart {
                edge,
                u: 0.5,
                width: 0.03,
                apex,
            },
        )
    })
    .unwrap();
    let m = mesh_piece(&p, id).unwrap();
    check_valid(&p, id, &m);
    assert!(m.refinement_complete);
    // No triangle covers the cut-out.
    assert!(m.triangles.iter().all(|t| {
        let c = t.iter().map(|i| m.positions[*i as usize]).sum::<DVec2>() / 3.0;
        let half = 0.015 * (1.0 - c.y / apex.y);
        c.y >= apex.y || (c.x - 0.2).abs() >= half
    }));
}
