#![allow(clippy::unwrap_used)]

use oxy_doc::{PatternCommand as C, drape, project, sample, snapshot::Snapshot};
use oxy_pattern::{Pattern, SeamSegment};
use std::io::Cursor;

fn build(p: &Pattern) -> drape::Drape {
    drape::build(p, drape::settings(p), None, &Default::default())
}

#[test]
fn curved_opening_survives_reverse_split_undo_and_reopen() {
    let mut doc = sample::t_shirt();
    let (id, seam) = doc
        .pattern()
        .seams()
        .find(|(_, s)| s.side_a.len() == 2)
        .unwrap();
    let original = seam.clone();
    let cap = seam.side_b[0];
    let initial = build(doc.pattern());
    let piece = doc.pattern().edge(cap.edge).unwrap().piece;
    let cuff = doc.pattern().piece_edges(piece)[0];
    let (_, particle) = initial.boundaries[&cuff][0];
    let pin = oxy_pattern::Pin {
        piece,
        local: doc.pattern().point_on_edge(cuff, 0.).unwrap(),
        target: initial.world.positions()[particle as usize],
    };
    doc.execute(&C::SetPins(vec![pin])).unwrap();
    let old = build(doc.pattern());
    let stale = Snapshot::capture(doc.pattern(), &old).unwrap();
    let range = SeamSegment { u1: 2. / 3., ..cap };
    let change = doc
        .execute(&C::SetSeamRange {
            seam: id,
            side_b: true,
            index: 0,
            range,
        })
        .unwrap();
    assert!(change.seams_changed);
    assert_eq!(doc.pattern().seam(id).unwrap().side_a, original.side_a);
    doc.undo().unwrap();
    assert_eq!(doc.pattern().seam(id).unwrap(), &original);
    doc.redo().unwrap();
    doc.execute(&C::ReverseSeam(id)).unwrap();
    let edited = doc.pattern().seam(id).unwrap().clone();
    assert_ne!(edited.reversed, original.reversed);
    assert_eq!(edited.side_b, [range]);
    doc.execute(&C::SplitEdge(cap.edge, 0.8)).unwrap();
    assert_eq!(doc.pattern().seam(id).unwrap().side_b.len(), 2);
    doc.undo().unwrap();
    assert_eq!(doc.pattern().seam(id).unwrap(), &edited);

    // A second run leaves the middle third of the cap open.
    let mut other = original.side_a[1];
    other.u0 = 0.5;
    doc.execute(&C::SetSeamRange {
        seam: id,
        side_b: false,
        index: 1,
        range: SeamSegment {
            u1: 0.5,
            ..original.side_a[1]
        },
    })
    .unwrap();
    doc.execute(&C::AddSeam {
        side_a: vec![other],
        side_b: vec![SeamSegment {
            edge: cap.edge,
            u0: 1. / 3.,
            u1: 0.,
        }],
        reversed: false,
    })
    .unwrap();
    let p = doc.pattern();
    let dirty = p.pieces().map(|(id, _)| id).collect();
    let mut d = drape::rebuild(p, drape::settings(p), None, &old, &dirty);
    assert_eq!(d.skipped_seams, 0);
    let samples = &d.boundaries[&cap.edge];
    for end in [1. / 3., 2. / 3.] {
        let (_, i) = samples
            .iter()
            .find(|(u, _)| (u - end).abs() < 1e-8)
            .unwrap();
        assert!(d.world.seam_state().any(|(l, _)| l.a == *i));
    }
    for &(u, i) in samples {
        if u > 1. / 3. + 1e-6 && u < 2. / 3. - 1e-6 {
            assert!(
                d.world
                    .seam_state()
                    .all(|(l, _)| ![l.a, l.b, l.c].contains(&i))
            );
        }
    }
    assert!(!d.world.step(1. / 60.).rolled_back);
    let snap = Snapshot::capture(p, &d).unwrap();
    let mut bytes = Cursor::new(Vec::new());
    project::write_fitting(p, Some(&snap), &mut bytes).unwrap();
    bytes.set_position(0);
    let (loaded, cache) = project::read_fitting(bytes).unwrap();
    assert_eq!(&loaded, p);
    let mut fresh = build(&loaded);
    assert!(!stale.restore(&loaded, &mut fresh));
    assert!(cache.unwrap().restore(&loaded, &mut fresh));
    assert_eq!(d.world.positions(), fresh.world.positions());
    assert_eq!(loaded.scene().pins, [pin]);
    assert_eq!(fresh.world.pinned_count(), 1);
    assert_eq!(
        fresh.world.positions()[fresh.boundaries[&cuff][0].1 as usize],
        pin.target
    );
}
