#![allow(clippy::unwrap_used)] // test helpers may unwrap

use oxy_doc::{Command, DocEvent, Document, PatternCommand as C, SelItem};
use oxy_math::{Curve2, DVec2, Transform2};
use oxy_pattern::{Dart, LineKind, Pattern, PieceId, SeamSegment};
use proptest::prelude::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn rect(name: &str, at: DVec2) -> C {
    C::CreateRectangle {
        name: name.into(),
        size: v(0.5, 0.4),
        transform: Transform2::from_translation(at),
    }
}

#[test]
fn undo_redo_and_labels() {
    let mut doc = Document::default();
    doc.execute(&rect("front", v(0.0, 0.0))).unwrap();
    let p = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::RenamePiece(p, "back".into())).unwrap();
    assert_eq!(doc.history().undo_label(), Some("Rename piece"));

    doc.undo().unwrap();
    assert_eq!(doc.pattern().piece(p).unwrap().name, "front");
    assert_eq!(doc.history().redo_label(), Some("Rename piece"));
    doc.redo().unwrap();
    assert_eq!(doc.pattern().piece(p).unwrap().name, "back");

    doc.undo();
    doc.undo();
    assert_eq!(doc.pattern().piece_count(), 0);
    assert!(doc.undo().is_none());
    doc.redo();
    assert_eq!(doc.pattern().piece_count(), 1);
    // The redone piece keeps its original ID.
    assert!(doc.pattern().piece(p).is_some());
}

#[test]
fn new_command_discards_redo_branch() {
    let mut doc = Document::default();
    doc.execute(&rect("a", v(0.0, 0.0))).unwrap();
    doc.undo();
    doc.execute(&rect("b", v(1.0, 0.0))).unwrap();
    assert!(!doc.history().can_redo());
    assert_eq!(doc.history().labels().0.len(), 1);
}

#[test]
fn drag_steps_merge_until_interaction_ends() {
    let mut doc = Document::default();
    doc.execute(&rect("a", v(0.0, 0.0))).unwrap();
    let p = doc.pattern().pieces().next().unwrap().0;
    for _ in 0..10 {
        doc.execute(&C::TranslatePieces(vec![p], v(0.01, 0.0)))
            .unwrap();
    }
    doc.end_interaction();
    doc.execute(&C::TranslatePieces(vec![p], v(0.0, 0.5)))
        .unwrap();
    assert_eq!(doc.history().labels().0.len(), 3);

    doc.undo(); // the separate second drag
    let t = doc.pattern().piece(p).unwrap().transform.translation;
    assert!((t - v(0.1, 0.0)).length() < 1e-12, "{t}");
    doc.undo(); // all ten merged steps at once
    assert_eq!(
        doc.pattern().piece(p).unwrap().transform.translation,
        DVec2::ZERO
    );
}

#[test]
fn failed_and_empty_commands_are_not_recorded() {
    let mut doc = Document::default();
    doc.execute(&rect("a", v(0.0, 0.0))).unwrap();
    let p = doc.pattern().pieces().next().unwrap().0;
    let before = doc.pattern().clone();
    let bad = C::CreatePolygon {
        name: "x".into(),
        points: vec![v(0.0, 0.0)],
        transform: Transform2::IDENTITY,
    };
    assert!(doc.execute(&bad).is_err());
    assert!(doc.execute(&C::SetParticleDistance(p, -1.0)).is_err());
    let unchanged = doc.execute(&C::RenamePiece(p, "a".into())).unwrap();
    assert!(unchanged.is_empty());
    assert_eq!(doc.pattern(), &before);
    assert_eq!(doc.history().labels().0.len(), 1);
}

#[test]
fn selection_is_pruned_after_undo_and_events_are_emitted() {
    let mut doc = Document::default();
    doc.execute(&rect("a", v(0.0, 0.0))).unwrap();
    let p = doc.pattern().pieces().next().unwrap().0;
    doc.select([SelItem::Piece(p)]);
    doc.drain_events();
    doc.undo();
    assert!(doc.selection.is_empty());
    let events = doc.drain_events();
    assert!(matches!(&events[0], DocEvent::PatternChanged(c) if c.pieces.contains(&p)));
    assert_eq!(events[1], DocEvent::SelectionChanged);
}

// ---- Property test: arbitrary edit sequences undo and redo exactly. ----

/// An edit described by indices, resolved against the document at run time
/// so that generated sequences always refer to existing entities.
#[derive(Clone, Debug)]
enum Op {
    Rect(f64, f64, f64, f64),
    Ellipse(f64, f64),
    Delete(usize),
    Translate(usize, f64, f64),
    MoveVertex(usize, f64, f64),
    Split(usize, f64),
    Notch(usize, f64),
    MoveNotch(usize, usize, f64),
    DeleteNotch(usize, usize),
    Ease(usize, f64),
    Grain(usize, f64),
    Line(usize),
    MoveLine(usize, f64, f64),
    Fold(usize, f64),
    DeleteLine(usize),
    Dart(usize, f64, f64, f64, f64),
    Sew(usize, usize),
    Mirror(usize),
    Unlink(usize),
    Undo,
    Redo,
    EndInteraction,
}

fn op() -> impl Strategy<Value = Op> {
    let c = -1.0..1.0f64;
    prop_oneof![
        (0.05..1.0f64, 0.05..1.0f64, c.clone(), c.clone())
            .prop_map(|(w, h, x, y)| Op::Rect(w, h, x, y)),
        (0.05..0.5f64, 0.05..0.5f64).prop_map(|(a, b)| Op::Ellipse(a, b)),
        any::<usize>().prop_map(Op::Delete),
        (any::<usize>(), c.clone(), c.clone()).prop_map(|(i, x, y)| Op::Translate(i, x, y)),
        (any::<usize>(), -0.05..0.05f64, -0.05..0.05f64)
            .prop_map(|(i, x, y)| Op::MoveVertex(i, x, y)),
        (any::<usize>(), 0.05..0.95f64).prop_map(|(i, u)| Op::Split(i, u)),
        (any::<usize>(), 0.0..1.0f64).prop_map(|(i, u)| Op::Notch(i, u)),
        (any::<usize>(), 0usize..2, 0.0..1.0f64).prop_map(|(i, k, u)| Op::MoveNotch(i, k, u)),
        (any::<usize>(), 0usize..2).prop_map(|(i, k)| Op::DeleteNotch(i, k)),
        (any::<usize>(), c.clone()).prop_map(|(i, e)| Op::Ease(i, e)),
        (any::<usize>(), c.clone()).prop_map(|(i, a)| Op::Grain(i, a)),
        any::<usize>().prop_map(Op::Line),
        (any::<usize>(), c.clone(), c.clone()).prop_map(|(i, x, y)| Op::MoveLine(i, x, y)),
        (any::<usize>(), -2.9..2.9f64).prop_map(|(i, a)| Op::Fold(i, a)),
        any::<usize>().prop_map(Op::DeleteLine),
        (
            any::<usize>(),
            0.1..0.9f64,
            0.005..0.05f64,
            0.0..1.0f64,
            0.0..1.0f64
        )
            .prop_map(|(i, u, w, x, y)| Op::Dart(i, u, w, x, y)),
        (any::<usize>(), any::<usize>()).prop_map(|(a, b)| Op::Sew(a, b)),
        any::<usize>().prop_map(Op::Mirror),
        any::<usize>().prop_map(Op::Mirror),
        any::<usize>().prop_map(Op::Unlink),
        Just(Op::Undo),
        Just(Op::Redo),
        Just(Op::EndInteraction),
    ]
}

fn pick<T: Copy>(items: &[T], i: usize) -> Option<T> {
    (!items.is_empty()).then(|| items[i % items.len()])
}

fn resolve(p: &Pattern, op: &Op) -> Option<C> {
    let pieces: Vec<_> = p.pieces().map(|(id, _)| id).collect();
    let edges: Vec<_> = p.edges().map(|(id, _)| id).collect();
    let verts: Vec<_> = p.vertices().map(|(id, _)| id).collect();
    let lines: Vec<_> = p.lines().map(|(id, _)| id).collect();
    let seams: Vec<_> = p.seams().map(|(id, _)| id).collect();
    let notched: Vec<_> = p
        .edges()
        .filter(|(_, e)| !e.notches.is_empty())
        .map(|(id, _)| id)
        .collect();
    Some(match *op {
        Op::Rect(w, h, x, y) => C::CreateRectangle {
            name: "r".into(),
            size: v(w, h),
            transform: Transform2::from_translation(v(x, y)),
        },
        Op::Ellipse(a, b) => C::CreateEllipse {
            name: "e".into(),
            radii: v(a, b),
            transform: Transform2::IDENTITY,
        },
        Op::Delete(i) => C::DeletePieces(vec![pick(&pieces, i)?]),
        Op::Translate(i, x, y) => C::TranslatePieces(vec![pick(&pieces, i)?], v(x, y)),
        Op::MoveVertex(i, x, y) => C::MoveVertices(vec![pick(&verts, i)?], v(x, y)),
        Op::Split(i, u) => C::SplitEdge(pick(&edges, i)?, u),
        Op::MoveNotch(i, k, u) => C::MoveNotch(pick(&notched, i)?, k, u),
        Op::DeleteNotch(i, k) => C::DeleteNotch(pick(&notched, i)?, k),
        Op::Ease(i, e) => C::SetSeamEase(pick(&seams, i)?, e),
        Op::Notch(i, u) => C::AddNotches(vec![(pick(&edges, i)?, u)]),
        Op::Grain(i, a) => C::SetGrainAngle(pick(&pieces, i)?, a),
        Op::Line(i) => C::AddInternalLine(
            pick(&pieces, i)?,
            Curve2::line(v(0.0, 0.0), v(0.01, 0.01)),
            LineKind::Fold,
        ),
        Op::MoveLine(i, x, y) => C::SetLineCurve(
            pick(&lines, i)?,
            Curve2::quad(v(0.0, 0.0), v(x, y), v(0.1, y)),
        ),
        Op::Fold(i, a) => C::SetLineFold(pick(&lines, i)?, LineKind::Fold, a),
        Op::DeleteLine(i) => C::DeleteInternalLines(vec![pick(&lines, i)?]),
        Op::Dart(i, u, width, x, y) => {
            let edge = pick(&edges, i)?;
            let polygon = p.outline_polygon_local(p.edge(edge)?.piece, 1e-3);
            let bounds = oxy_math::Aabb2::from_points(polygon);
            C::CreateDart(Dart {
                edge,
                u,
                width,
                apex: bounds.min + bounds.size() * v(x, y),
            })
        }
        Op::Sew(a, b) => C::AddSeam {
            side_a: vec![SeamSegment::whole(pick(&edges, a)?)],
            side_b: vec![SeamSegment::whole(pick(&edges, b)?)],
            reversed: false,
        },
        Op::Mirror(i) => C::MirrorPieces(vec![pick(&pieces, i)?]),
        Op::Unlink(i) => C::UnlinkPieces(vec![pick(&pieces, i)?]),
        Op::Undo | Op::Redo | Op::EndInteraction => return None,
    })
}

/// Everything a linked pair shares, in comparable form.
fn shared(p: &Pattern, id: PieceId) -> impl PartialEq + std::fmt::Debug + use<> {
    let piece = p.piece(id).unwrap();
    let vertices: Vec<_> = p
        .piece_vertices(id)
        .into_iter()
        .map(|v| p.vertex(v).map(|v| (v.pos, v.kind)))
        .collect();
    let edges: Vec<_> = piece
        .outline
        .iter()
        .map(|o| {
            let e = p.edge(o.edge).unwrap();
            (o.reversed, e.shape, e.seam_allowance, e.notches.clone())
        })
        .collect();
    let lines: Vec<_> = p
        .piece_lines(id)
        .into_iter()
        .map(|l| p.line(l).map(|l| (l.curve, l.kind, l.fold_angle)))
        .collect();
    let sizes = (piece.grain_angle, piece.particle_distance);
    (vertices, edges, lines, sizes)
}

fn mirrors_match(p: &Pattern) -> Result<(), String> {
    for (id, piece) in p.pieces() {
        let Some(twin) = piece.linked else { continue };
        if p.twin_piece(twin) != Some(id) || shared(p, id) != shared(p, twin) {
            return Err(format!("{:?} != {:?}", shared(p, id), shared(p, twin)));
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// Model check: the document after any mix of edits, undos and redos
    /// matches a simple stack of snapshots, and undoing everything returns
    /// to the empty pattern.
    #[test]
    fn undo_redo_matches_snapshot_model(ops in prop::collection::vec(op(), 1..40)) {
        let mut doc = Document::default();
        // snapshots[k] = pattern after k applied history entries.
        let mut snapshots = vec![doc.pattern().clone()];
        let mut cursor = 0usize;
        let mut mergeable: Option<String> = None;

        for op in &ops {
            match op {
                Op::Undo => {
                    if doc.undo().is_some() { cursor -= 1; }
                    mergeable = None;
                }
                Op::Redo => {
                    if doc.redo().is_some() { cursor += 1; }
                    mergeable = None;
                }
                Op::EndInteraction => {
                    doc.end_interaction();
                    mergeable = None;
                }
                _ => {
                    let Some(cmd) = resolve(doc.pattern(), op) else { continue };
                    let Ok(changes) = doc.execute(&cmd) else { continue };
                    if changes.is_empty() { continue; }
                    snapshots.truncate(cursor + 1);
                    let key = cmd.merge_key();
                    if key.is_some() && key == mergeable && cursor > 0 {
                        *snapshots.last_mut().unwrap() = doc.pattern().clone();
                    } else {
                        snapshots.push(doc.pattern().clone());
                        cursor += 1;
                    }
                    mergeable = key;
                }
            }
            prop_assert_eq!(doc.pattern(), &snapshots[cursor]);
            prop_assert_eq!(mirrors_match(doc.pattern()), Ok(()));
            prop_assert_eq!(oxy_pattern::lint::validate_structure(doc.pattern()), Ok(()));
            prop_assert!(oxy_pattern::lint::lint(doc.pattern()).iter().all(|i| matches!(
                i,
                oxy_pattern::lint::Issue::SeamLengthMismatch { .. }
                    | oxy_pattern::lint::Issue::NotchMismatch { .. }
                    | oxy_pattern::lint::Issue::SelfIntersecting(_)
                    | oxy_pattern::lint::Issue::ZeroLengthEdge(_)
                    | oxy_pattern::lint::Issue::FoldOutsidePiece(_)
            )), "structural issue: {:?}", oxy_pattern::lint::lint(doc.pattern()));
        }

        while doc.undo().is_some() {}
        prop_assert_eq!(doc.pattern(), &snapshots[0]);
        while doc.redo().is_some() {}
        prop_assert_eq!(doc.pattern(), snapshots.last().unwrap());
    }
}

#[test]
fn clicks_share_selection_without_changing_the_pattern() {
    let mut doc = oxy_doc::sample::t_shirt();
    let dirty = doc.is_dirty();
    let ids: Vec<_> = doc
        .pattern()
        .pieces()
        .map(|(id, _)| SelItem::Piece(id))
        .collect();
    let (left, right) = (ids[2], ids[3]);
    doc.drain_events();
    doc.select_click(Some(left), false);
    doc.select_click(Some(right), true);
    assert!(doc.selection.contains(left) && doc.selection.contains(right));
    doc.select_click(Some(left), true);
    assert_eq!(doc.selection.iter().collect::<Vec<_>>(), [right]);
    doc.select_click(None, true);
    assert!(doc.selection.contains(right));
    doc.select_click(None, false);
    assert!(doc.selection.is_empty());
    assert_eq!(doc.drain_events(), vec![DocEvent::SelectionChanged; 4]);
    assert_eq!(dirty, doc.is_dirty());
}

#[test]
fn a_dart_is_one_undo_step_and_a_refused_one_changes_nothing() {
    let mut doc = oxy_doc::sample::tank_top();
    let before = doc.pattern().clone();
    let (piece, _) = before.pieces().next().unwrap();
    let dart = Dart {
        edge: before.piece_edges(piece)[0],
        u: 0.5,
        width: 0.03,
        apex: v(0.0, 0.1),
    };
    let steps = doc.history().labels().0.len();
    let centre = before.point_on_edge(dart.edge, 0.5).unwrap();
    let dart = Dart {
        apex: centre + v(0.0, 0.1),
        ..dart
    };
    doc.execute(&C::CreateDart(dart)).unwrap();
    assert_eq!(doc.history().labels().0.len(), steps + 1);
    assert_eq!(doc.pattern().seams().count(), before.seams().count() + 1);
    let cut = doc.pattern().clone();
    let far = Dart {
        apex: centre - v(0.0, 0.1),
        ..dart
    };
    assert!(doc.execute(&C::CreateDart(far)).is_err());
    assert_eq!(doc.pattern(), &cut);
    doc.undo();
    assert_eq!(doc.pattern(), &before);
}
