//! Notches and how they line up the sides of a seam.
#![allow(clippy::unwrap_used)] // test helpers may unwrap

use approx::assert_relative_eq;
use oxy_math::{DVec2, Transform2};
use oxy_pattern::lint::{Issue, lint};
use oxy_pattern::*;

fn edit<R>(p: &mut Pattern, f: impl FnOnce(&mut Recorder<'_>) -> Result<R, EditError>) -> R {
    let mut rec = Recorder::new(p);
    f(&mut rec).unwrap()
}

/// Two rectangles, 1.0 and 1.2 m wide, with their bottom edges sewn.
fn sewn(reversed: bool) -> (Pattern, [EdgeId; 2], SeamId) {
    let mut p = Pattern::new();
    let edges = [1.0, 1.2].map(|w| {
        let size = DVec2::new(w, 0.5);
        let at = Transform2::from_translation(DVec2::new(w * 3.0, 0.0));
        let id = edit(&mut p, |r| ops::create_rectangle(r, "r", size, at));
        p.piece_edges(id)[0]
    });
    let [a, b] = edges.map(|e| vec![SeamSegment::whole(e)]);
    let seam = edit(&mut p, |r| ops::add_seam(r, a, b, reversed));
    (p, edges, seam)
}

fn notch(p: &mut Pattern, e: EdgeId, u: f64) {
    edit(p, |r| ops::add_notch(r, e, u));
}

#[test]
fn equal_notches_pair_in_sewing_order() {
    for reversed in [false, true] {
        let (mut p, [a, b], id) = sewn(reversed);
        let m = |p: &Pattern| p.seam_match(p.seam(id).unwrap());
        assert_relative_eq!(m(&p).across(0, 0.5), 0.6, epsilon = 1e-12);

        // The first notch waits for its partner.
        notch(&mut p, a, 0.25);
        assert!(!m(&p).matched());
        assert_relative_eq!(m(&p).across(0, 0.5), 0.6, epsilon = 1e-12);

        // 250 mm along the first side meets 480 mm along the second.
        notch(&mut p, b, if reversed { 0.6 } else { 0.4 });
        let m = m(&p);
        assert!(m.matched());
        assert_eq!(m.pairs.len(), 3);
        assert_relative_eq!(m.across(0, 0.25), 0.48, epsilon = 1e-12);
        assert_relative_eq!(m.across(0, 0.125), 0.24, epsilon = 1e-12);
        assert_relative_eq!(m.across(1, 0.84), 0.625, epsilon = 1e-12);
        for (from, end) in [(0, 1.0), (1, 1.2)] {
            assert_eq!(m.across(from, 0.0), 0.0);
            assert_relative_eq!(m.across(from, end), 2.2 - end, epsilon = 1e-12);
        }

        // The same from edge positions.
        let (e, u) = p.sewn_to(a, 0.25).unwrap();
        assert_eq!(e, b);
        assert_relative_eq!(u, if reversed { 0.6 } else { 0.4 }, epsilon = 1e-12);
        let (e, back) = p.sewn_to(b, u).unwrap();
        assert_eq!(e, a);
        assert_relative_eq!(back, 0.25, epsilon = 1e-12);
        assert_eq!(p.sewn_to(a, 0.0), None);
        assert_eq!(p.sewn_to(a, 1.0), None);
    }
}

#[test]
fn a_notch_at_a_corner_counts_once_inside_a_side_and_never_at_its_ends() {
    let mut p = Pattern::new();
    let size = DVec2::new(1.0, 0.5);
    let id = edit(&mut p, |r| {
        ops::create_rectangle(r, "r", size, Transform2::IDENTITY)
    });
    let [e0, e1, e2, _] = p.piece_edges(id)[..] else {
        panic!("four edges")
    };
    for (e, u) in [(e0, 0.0), (e0, 1.0), (e1, 0.0), (e1, 0.5), (e1, 1.0)] {
        notch(&mut p, e, u);
    }
    let side = [e0, e1].map(SeamSegment::whole);
    let at: Vec<f64> = p.side_notches(&side).iter().map(|n| n.at).collect();
    assert_eq!(at, [1.0, 1.25]);

    // Backwards over a partial range.
    let back = [
        SeamSegment {
            edge: e1,
            u0: 0.8,
            u1: 0.0,
        },
        SeamSegment {
            edge: e0,
            u0: 1.0,
            u1: 0.0,
        },
    ];
    let at: Vec<f64> = p.side_notches(&back).iter().map(|n| n.at).collect();
    assert_eq!(at.len(), 2);
    assert_relative_eq!(at[0], 0.15, epsilon = 1e-12);
    assert_relative_eq!(at[1], 0.4, epsilon = 1e-12);
    assert!(p.side_notches(&[SeamSegment::whole(e2)]).is_empty());
}

#[test]
fn notches_keep_their_distance_and_order() {
    let (mut p, [a, _], _) = sewn(false);
    let us = |p: &Pattern| -> Vec<f64> {
        let e = p.edge(a).unwrap();
        e.notches.iter().map(|n| n.u).collect()
    };
    // Next to a corner means at the corner.
    for u in [0.6, 0.3, 0.0004, 0.9996] {
        notch(&mut p, a, u);
    }
    assert_eq!(us(&p), [0.0, 0.3, 0.6, 1.0]);
    let mut rec = Recorder::new(&mut p);
    for (u, why) in [(0.6005, "a second one"), (1.1, "off the edge")] {
        assert!(ops::add_notch(&mut rec, a, u).is_err(), "{why}");
    }
    assert!(ops::move_notch(&mut rec, a, 4, 0.5).is_err());
    assert!(ops::delete_notch(&mut rec, a, 4).is_err());
    // Dragged past its neighbours it stops beside them.
    ops::move_notch(&mut rec, a, 1, 0.8).unwrap();
    rec.finish();
    assert_relative_eq!(us(&p)[1], 0.599, epsilon = 1e-9);
    edit(&mut p, |r| ops::move_notch(r, a, 2, 0.1));
    assert_relative_eq!(us(&p)[2], 0.6, epsilon = 1e-9);
    edit(&mut p, |r| ops::delete_notch(r, a, 1));
    assert_eq!(us(&p).len(), 3);
}

#[test]
fn only_unmeant_differences_are_reported() {
    let (mut p, [a, b], id) = sewn(false);
    let mismatch = |p: &Pattern| matches!(lint(p)[..], [Issue::SeamLengthMismatch { .. }]);
    assert!(mismatch(&p));
    edit(&mut p, |r| ops::set_seam_ease(r, id, 0.2));
    assert_eq!(lint(&p), []);
    // Ease has a direction, and editing the pattern brings the warning back.
    edit(&mut p, |r| ops::set_seam_ease(r, id, -0.2));
    assert!(mismatch(&p));
    edit(&mut p, |r| ops::set_seam_ease(r, id, 0.2));
    let v = p.edge(b).unwrap().b;
    edit(&mut p, |r| {
        ops::move_vertices(r, &[v], DVec2::new(0.05, 0.0))
    });
    assert!(mismatch(&p));
    let mut rec = Recorder::new(&mut p);
    assert!(ops::set_seam_ease(&mut rec, id, f64::NAN).is_err());
    ops::move_vertices(&mut rec, &[v], DVec2::new(-0.05, 0.0)).unwrap();
    rec.finish();

    notch(&mut p, a, 0.5);
    assert_eq!(
        lint(&p),
        [Issue::NotchMismatch {
            seam: id,
            side_a: 1,
            side_b: 0
        }]
    );
    notch(&mut p, b, 0.7);
    assert_eq!(lint(&p), []);
}
