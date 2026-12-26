//! Linked mirrors: one edit changes both sides (IMPLEMENTATION_PLAN P1.5).
#![allow(clippy::unwrap_used)]

use oxy_doc::{Document, PatternCommand as C, drape};
use oxy_math::{Curve2, DVec2, Transform2};
use oxy_pattern::{
    Arrangement, Dart, EdgeId, EdgeShape, LineKind, Pattern, PieceId, SeamSegment, lint,
};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn edge(doc: &Document, piece: PieceId, i: usize) -> EdgeId {
    doc.pattern().piece_edges(piece)[i]
}

/// Half a bodice: hem, centre, neck, shoulder, armhole, side. The outline
/// runs counter-clockwise from the side hem; `flip` draws the back half,
/// which has its centre on the other side.
fn half(doc: &mut Document, name: &str, at: DVec2, angle: f64, flip: bool) -> PieceId {
    let points = vec![
        v(0.0, 0.0),
        v(0.28, 0.0),
        v(0.28, 0.6),
        v(0.20, 0.68),
        v(0.08, 0.66),
        v(0.0, 0.46),
    ];
    let mut shapes = vec![EdgeShape::Line; 6];
    shapes[2] = EdgeShape::Quad { c: v(0.21, 0.60) };
    shapes[4] = EdgeShape::Quad { c: v(0.07, 0.52) };
    let mut transform = Transform2::from_translation(at);
    transform.mirrored = flip;
    let made = doc
        .execute(&C::CreatePiece {
            name: name.into(),
            points,
            shapes,
            transform,
        })
        .unwrap();
    let id = *made.pieces.first().unwrap();
    let arrangement = Arrangement {
        angle,
        height: 1.17,
        radius: 0.24,
        // Left half of the front from the wearer's view of the canvas.
        offset: if flip { 0.15 } else { -0.15 },
        ..Arrangement::default()
    };
    doc.execute(&C::SetArrangement(id, arrangement)).unwrap();
    id
}

fn sew(doc: &mut Document, a: EdgeId, b: EdgeId) {
    doc.execute(&C::AddSeam {
        side_a: vec![SeamSegment::whole(a)],
        side_b: vec![SeamSegment::whole(b)],
        reversed: false,
    })
    .unwrap();
}

/// Side and shoulder sewn on one half, mirrored, then sewn down the centres.
fn bodice() -> (Document, PieceId, PieceId) {
    let mut doc = Document::default();
    let front = half(&mut doc, "Left front", v(-0.4, 0.0), 0.0, false);
    let back = half(
        &mut doc,
        "Left back",
        v(1.6, 0.0),
        std::f64::consts::PI,
        true,
    );
    for i in [3, 5] {
        let (a, b) = (edge(&doc, front, i), edge(&doc, back, i));
        sew(&mut doc, a, b);
    }
    doc.execute(&C::MirrorPieces(vec![front, back])).unwrap();
    for piece in [front, back] {
        let a = edge(&doc, piece, 1);
        let b = doc.pattern().twin_edge(a).unwrap();
        sew(&mut doc, a, b);
    }
    (doc, front, back)
}

fn twin(p: &Pattern, id: PieceId) -> PieceId {
    p.twin_piece(id).unwrap()
}

#[test]
fn mirroring_copies_seams_sides_and_placement() {
    let (doc, front, back) = bodice();
    let p = doc.pattern();
    assert_eq!(p.piece_count(), 4);
    // Two side and two shoulder seams, and one centre seam front and back.
    assert_eq!(p.seams().count(), 6);
    assert_eq!(
        p.seams()
            .filter(|&(id, _)| p.twin_seam(id).is_some())
            .count(),
        4
    );
    let other = p.piece(twin(p, front)).unwrap();
    assert_eq!(other.name, "Right front");
    assert_eq!(other.arrangement.offset, 0.15);
    assert_ne!(
        other.transform.mirrored,
        p.piece(front).unwrap().transform.mirrored
    );
    // The new pieces lie clear of every other piece on the canvas.
    let boxes: Vec<_> = p.pieces().map(|(id, _)| p.piece_bounds(id)).collect();
    for (i, a) in boxes.iter().enumerate() {
        for b in &boxes[..i] {
            let apart = (a.min.x - b.max.x).max(b.min.x - a.max.x);
            assert!(apart > 0.0, "{a:?} overlaps {b:?}");
        }
    }
    assert_eq!(lint::lint(p), []);
    // Mirroring again would leave a link one-sided.
    let mut doc = doc;
    assert!(doc.execute(&C::MirrorPieces(vec![back])).is_err());
}

#[test]
fn editing_either_side_updates_the_other_in_one_undo_step() {
    let (mut doc, front, _) = bodice();
    let right = twin(doc.pattern(), front);
    let start = doc.pattern().clone();
    let steps = doc.history().labels().0.len();

    // Drag a hem corner of the mirror outwards on the canvas.
    let corner = doc.pattern().piece_vertices(right)[0];
    let follower = doc.pattern().twin_vertex(corner).unwrap();
    let before = doc.pattern().vertex_world(follower).unwrap();
    doc.execute(&C::MoveVertices(vec![corner], v(0.03, 0.01)))
        .unwrap();
    let moved = doc.pattern().vertex_world(follower).unwrap() - before;
    assert!(moved.distance(v(-0.03, 0.01)) < 1e-12, "{moved}");
    assert_eq!(doc.history().labels().0.len(), steps + 1);
    doc.undo();
    assert_eq!(doc.pattern(), &start);

    // Both twins selected: the first one leads, neither moves twice.
    doc.execute(&C::MoveVertices(vec![corner, follower], v(0.03, 0.01)))
        .unwrap();
    let again = doc.pattern().vertex_world(follower).unwrap() - before;
    assert!(again.distance(v(-0.03, 0.01)) < 1e-12, "{again}");
    doc.undo();

    // Dart, crease and notch from either side.
    let hem = edge(&doc, right, 0);
    doc.execute(&C::CreateDart(Dart {
        edge: hem,
        u: 0.5,
        width: 0.03,
        apex: v(0.14, 0.2),
    }))
    .unwrap();
    assert_eq!(doc.pattern().seams().count(), 8);
    let across = Curve2::line(v(0.01, 0.3), v(0.27, 0.3));
    doc.execute(&C::AddInternalLine(front, across, LineKind::Fold))
        .unwrap();
    let line = doc.pattern().piece_lines(right)[0];
    doc.execute(&C::SetLineFold(line, LineKind::Fold, 1.0))
        .unwrap();
    let p = doc.pattern();
    assert_eq!(
        p.outline_polygon_local(front, 1e-4),
        p.outline_polygon_local(right, 1e-4)
    );
    assert_eq!(p.line(p.piece_lines(front)[0]).unwrap().fold_angle, 1.0);
    assert_eq!(lint::lint(p), []);
    doc.execute(&C::DeleteInternalLines(vec![line])).unwrap();
    assert_eq!(doc.pattern().lines().count(), 0);
}

#[test]
fn sewing_edits_follow_and_centre_seams_stand_alone() {
    let (mut doc, front, _) = bodice();
    let side = doc
        .pattern()
        .seams()
        .find(|(_, s)| s.side_a[0].edge == edge(&doc, front, 5))
        .unwrap()
        .0;
    let other = doc.pattern().twin_seam(side).unwrap();
    let range = SeamSegment {
        edge: edge(&doc, front, 5),
        u0: 0.0,
        u1: 0.5,
    };
    doc.execute(&C::SetSeamRange {
        seam: side,
        side_b: false,
        index: 0,
        range,
    })
    .unwrap();
    assert_eq!(doc.pattern().seam(other).unwrap().side_a[0].u1, 0.5);
    doc.execute(&C::ReverseSeam(other)).unwrap();
    assert!(doc.pattern().seam(side).unwrap().reversed);
    doc.execute(&C::DeleteSeam(side)).unwrap();
    assert_eq!(doc.pattern().seams().count(), 4);

    let centre = doc.pattern().seams().last().unwrap().0;
    assert_eq!(doc.pattern().twin_seam(centre), None);
    doc.execute(&C::DeleteSeam(centre)).unwrap();
    assert_eq!(doc.pattern().seams().count(), 3);
}

#[test]
fn a_mirrored_sleeve_is_sewn_to_the_mirrored_bodice() {
    let (mut doc, front, _) = bodice();
    let made = doc
        .execute(&C::CreateRectangle {
            name: "Left sleeve".into(),
            size: v(0.25, 0.2),
            transform: Transform2::from_translation(v(0.0, -1.0)),
        })
        .unwrap();
    let sleeve = *made.pieces.first().unwrap();
    let (a, b) = (edge(&doc, front, 4), edge(&doc, sleeve, 2));
    sew(&mut doc, a, b);
    let seams = doc.pattern().seams().count();
    doc.execute(&C::MirrorPieces(vec![sleeve])).unwrap();
    let p = doc.pattern();
    assert_eq!(p.seams().count(), seams + 1);
    let (_, seam) = p.seams().last().unwrap();
    assert_eq!(p.edge(seam.side_a[0].edge).unwrap().piece, twin(p, front));
    assert_eq!(p.edge(seam.side_b[0].edge).unwrap().piece, twin(p, sleeve));
}

#[test]
fn unlinking_or_deleting_a_side_frees_the_other() {
    let (mut doc, front, back) = bodice();
    let right = twin(doc.pattern(), front);
    doc.execute(&C::UnlinkPieces(vec![right])).unwrap();
    let corner = doc.pattern().piece_vertices(front)[0];
    let still = doc.pattern().outline_polygon(right, 1e-4);
    doc.execute(&C::MoveVertices(vec![corner], v(-0.05, 0.0)))
        .unwrap();
    assert_eq!(doc.pattern().outline_polygon(right, 1e-4), still);
    doc.undo();
    doc.undo();
    assert_eq!(doc.pattern().twin_piece(front), Some(right));

    let other = twin(doc.pattern(), back);
    doc.execute(&C::DeletePieces(vec![back])).unwrap();
    assert_eq!(doc.pattern().twin_piece(other), None);
    lint::validate_structure(doc.pattern()).unwrap();
    doc.undo();
    assert_eq!(doc.pattern().twin_piece(other), Some(back));
}

/// The acceptance garment: a darted half bodice, mirrored, drapes closed and
/// hangs evenly.
#[test]
fn a_mirrored_darted_bodice_drapes_evenly() {
    let (mut doc, front, _) = bodice();
    let hem = edge(&doc, front, 0);
    doc.execute(&C::CreateDart(Dart {
        edge: hem,
        u: 0.5,
        width: 0.03,
        apex: v(0.14, 0.2),
    }))
    .unwrap();
    let body = oxy_mesh::primitives::placeholder_figure();
    let bvh = oxy_collision::TriangleBvh::new(&body.positions, &body.triangles);
    let p = doc.pattern();
    let mut d = drape::build(p, drape::settings(p), Some(bvh), &Default::default());
    let mut last = d.world.step(1.0 / 60.0);
    for _ in 0..180 {
        last = d.world.step(1.0 / 60.0);
    }
    println!("{last:?}");
    assert!(last.max_seam_gap < 0.002, "{last:?}");
    let (mut left, mut right) = (f32::MAX, f32::MIN);
    for q in d.world.positions() {
        left = left.min(q.x);
        right = right.max(q.x);
    }
    println!("x {left} .. {right}");
    assert!((left + right).abs() < 0.03, "{left} {right}");
}

#[test]
fn links_are_saved_in_format_1_7_and_broken_ones_are_refused() {
    let mut doc = Document::default();
    doc.execute(&C::CreateRectangle {
        name: "Left pocket".into(),
        size: v(0.12, 0.14),
        transform: Transform2::IDENTITY,
    })
    .unwrap();
    // An unlinked piece is written exactly as format 1.6 wrote it.
    assert!(
        !serde_json::to_string(doc.pattern())
            .unwrap()
            .contains("linked")
    );
    let id = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::MirrorPieces(vec![id])).unwrap();
    let output = serde_json::to_string_pretty(doc.pattern()).unwrap();
    let golden =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/linked_v1_7.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pocket.oxy");
    doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().pattern(), doc.pattern());

    // A link must be mutual and name another piece that exists.
    let value: serde_json::Value = serde_json::from_str(&output).unwrap();
    let other = doc.pattern().twin_piece(id).unwrap();
    for bad in [
        serde_json::Value::Null,
        serde_json::to_value(other).unwrap(),
        serde_json::json!(99),
    ] {
        let mut v = value.clone();
        let key = serde_json::to_value(other).unwrap().to_string();
        *v.pointer_mut(&format!("/pieces/items/{key}/linked"))
            .unwrap() = bad;
        let p: Pattern = serde_json::from_value(v).unwrap();
        assert!(lint::validate_structure(&p).is_err());
    }
}
