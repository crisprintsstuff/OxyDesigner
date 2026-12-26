//! Notches and ease from the document to the cloth.
#![allow(clippy::unwrap_used)]

use oxy_doc::{Document, PatternCommand as C, drape, sample};
use oxy_math::{DVec2, Transform2};
use oxy_pattern::lint::{Issue, lint};
use oxy_pattern::{EdgeId, Pattern, PieceId, SeamId, SeamSegment};
use oxy_sim::SeamLink;

fn build(p: &Pattern) -> drape::Drape {
    drape::build(p, drape::settings(p), None, &Default::default())
}

fn rect(doc: &mut Document, w: f64, x: f64) -> PieceId {
    doc.execute(&C::CreateRectangle {
        name: "r".into(),
        size: DVec2::new(w, 0.2),
        transform: Transform2::from_translation(DVec2::new(x, 0.0)),
    })
    .unwrap();
    doc.pattern().pieces().last().unwrap().0
}

fn sew(doc: &mut Document, a: EdgeId, b: EdgeId, reversed: bool) -> SeamId {
    doc.execute(&C::AddSeam {
        side_a: vec![SeamSegment::whole(a)],
        side_b: vec![SeamSegment::whole(b)],
        reversed,
    })
    .unwrap();
    let mut ids = doc.pattern().seams();
    ids.find(|(_, s)| s.side_a[0].edge == a).unwrap().0
}

/// Whether particles `a` and `b` are sewn directly to each other.
fn joined(links: &[SeamLink], a: u32, b: u32) -> bool {
    links.iter().any(|l| {
        l.a == a && ((l.b == b && l.t < 1e-4) || (l.c == b && l.t > 1.0 - 1e-4))
            || l.a == b && ((l.b == a && l.t < 1e-4) || (l.c == a && l.t > 1.0 - 1e-4))
    })
}

fn particle(d: &drape::Drape, e: EdgeId, u: f64) -> u32 {
    let hit = d.boundaries[&e].iter().find(|(v, _)| (v - u).abs() < 1e-8);
    hit.expect("a mesh vertex at the notch").1
}

#[test]
fn notches_meet_and_hold_the_fullness_between_them() {
    for reversed in [false, true] {
        let mut doc = Document::default();
        let (a, b) = (rect(&mut doc, 0.4, 0.0), rect(&mut doc, 0.6, 1.0));
        let (a, b) = (
            doc.pattern().piece_edges(a)[0],
            doc.pattern().piece_edges(b)[0],
        );
        sew(&mut doc, a, b, reversed);
        // All 200 mm of fullness goes between the notches: 100 mm of flat
        // cloth on either side, and 400 mm sewn to 200 mm in the middle.
        let on_a = [0.25, 0.75];
        let on_b = [1.0 / 6.0, 5.0 / 6.0];
        doc.execute(&C::AddNotches(vec![(a, on_a[0]), (b, on_b[0])]))
            .unwrap();
        doc.execute(&C::AddNotches(vec![(a, on_a[1]), (b, on_b[1])]))
            .unwrap();
        let d = build(doc.pattern());
        assert_eq!(d.skipped_seams, 0);
        let links: Vec<SeamLink> = d.world.seam_state().map(|(l, _)| *l).collect();
        for (k, &at) in on_a.iter().enumerate() {
            let other = if reversed { 1 - k } else { k };
            let (p, q) = (particle(&d, a, at), particle(&d, b, on_b[other]));
            assert!(joined(&links, p, q), "notch {k}, reversed {reversed}");
        }
        // Every link joins points that the pattern says are sewn together.
        let u_of = |e: EdgeId, i: u32| d.boundaries[&e].iter().find(|x| x.1 == i).map(|x| x.0);
        let mut checked = 0;
        for l in &links {
            let Some(u) = u_of(a, l.a) else { continue };
            let Some((_, want)) = doc.pattern().sewn_to(a, u) else {
                continue;
            };
            let (p, q) = (u_of(b, l.b).unwrap(), u_of(b, l.c).unwrap());
            let got = p + (q - p) * f64::from(l.t);
            assert!((got - want).abs() < 1e-4, "{got} {want}");
            checked += 1;
        }
        assert!(checked > 10, "{checked}");
    }
}

#[test]
fn a_cap_notch_meets_the_shoulder_and_can_be_unmatched() {
    let mut doc = sample::t_shirt();
    let (id, seam) = doc
        .pattern()
        .seams()
        .find(|(_, s)| s.side_a.len() == 2)
        .map(|(id, s)| (id, s.clone()))
        .unwrap();
    let (joint, cap) = (seam.side_a[0], seam.side_b[0]);
    let before: Vec<SeamLink> = build(doc.pattern())
        .world
        .seam_state()
        .map(|(l, _)| *l)
        .collect();

    // A sleeve pitched off centre, against the corner where the armhole
    // passes from one body piece to the other.
    doc.execute(&C::AddNotches(vec![
        (joint.edge, joint.u1),
        (cap.edge, 0.45),
    ]))
    .unwrap();
    assert!(
        doc.pattern()
            .seam_match(doc.pattern().seam(id).unwrap())
            .matched()
    );
    assert!(lint(doc.pattern()).is_empty(), "{:?}", lint(doc.pattern()));
    let d = build(doc.pattern());
    let links: Vec<SeamLink> = d.world.seam_state().map(|(l, _)| *l).collect();
    assert_eq!(d.skipped_seams, 0);
    let top = particle(&d, cap.edge, 0.45);
    assert!(joined(&links, particle(&d, joint.edge, joint.u1), top));

    // With one of the pair gone the seam is spread evenly and says so.
    doc.execute(&C::DeleteNotch(joint.edge, 0)).unwrap();
    assert!(matches!(
        lint(doc.pattern())[..],
        [Issue::NotchMismatch { .. }]
    ));
    doc.undo().unwrap();
    doc.undo().unwrap();
    let again: Vec<SeamLink> = build(doc.pattern())
        .world
        .seam_state()
        .map(|(l, _)| *l)
        .collect();
    assert_eq!(before, again);
}

#[test]
fn mirrors_follow_notches_and_ease() {
    let mut doc = Document::default();
    let (a, b) = (rect(&mut doc, 0.4, 0.0), rect(&mut doc, 0.42, 1.0));
    let edges = |p: &Pattern, id| p.piece_edges(id);
    let (ea, eb) = (edges(doc.pattern(), a), edges(doc.pattern(), b));
    let id = sew(&mut doc, ea[0], eb[0], false);
    doc.execute(&C::SetSeamEase(id, 0.02)).unwrap();
    doc.execute(&C::AddNotches(vec![(ea[0], 0.5), (eb[0], 0.4)]))
        .unwrap();
    // Mirroring copies both, so the copy has no warnings either.
    doc.execute(&C::MirrorPieces(vec![a, b])).unwrap();
    let twin = doc.pattern().twin_seam(id).unwrap();
    assert_eq!(doc.pattern().seam(twin).unwrap().ease, 0.02);
    assert!(lint(doc.pattern()).is_empty());

    // Edits on the mirror come back.
    let other = doc.pattern().twin_edge(eb[0]).unwrap();
    doc.execute(&C::MoveNotch(other, 0, 0.6)).unwrap();
    assert_eq!(doc.pattern().edge(eb[0]).unwrap().notches[0].u, 0.6);
    doc.execute(&C::SetSeamEase(twin, 0.03)).unwrap();
    assert_eq!(doc.pattern().seam(id).unwrap().ease, 0.03);
    assert_eq!(doc.pattern().twin_seam(id), Some(twin));
    doc.execute(&C::DeleteNotch(other, 0)).unwrap();
    assert!(doc.pattern().edge(eb[0]).unwrap().notches.is_empty());

    // Both halves of a centre seam are named, and each gets one notch.
    let mirror = doc.pattern().twin_edge(ea[1]).unwrap();
    sew(&mut doc, ea[1], mirror, false);
    let before = doc.pattern().clone();
    let partner = doc.pattern().sewn_to(ea[1], 0.3).unwrap();
    assert_eq!(partner.0, mirror);
    doc.execute(&C::AddNotches(vec![(ea[1], 0.3), partner]))
        .unwrap();
    for e in [ea[1], mirror] {
        assert_eq!(doc.pattern().edge(e).unwrap().notches.len(), 1);
    }
    doc.undo().unwrap();
    assert_eq!(doc.pattern(), &before);
}

#[test]
fn dragging_a_notch_or_the_ease_is_one_undo_step() {
    let mut doc = Document::default();
    let (a, b) = (rect(&mut doc, 0.4, 0.0), rect(&mut doc, 0.42, 1.0));
    let (a, b) = (
        doc.pattern().piece_edges(a)[0],
        doc.pattern().piece_edges(b)[0],
    );
    let id = sew(&mut doc, a, b, false);
    doc.execute(&C::AddNotches(vec![(a, 0.5)])).unwrap();
    let start = doc.pattern().clone();
    for u in [0.52, 0.55, 0.6] {
        doc.execute(&C::MoveNotch(a, 0, u)).unwrap();
    }
    doc.end_interaction();
    for e in [0.01, 0.02] {
        doc.execute(&C::SetSeamEase(id, e)).unwrap();
    }
    doc.end_interaction();
    doc.undo().unwrap();
    assert_eq!(doc.pattern().seam(id).unwrap().ease, 0.0);
    doc.undo().unwrap();
    assert_eq!(doc.pattern(), &start);
}
