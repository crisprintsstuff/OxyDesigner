//! Starter garments built with ordinary document commands, so they can be
//! edited and every edit undone. Original block shapes, in metres.

use oxy_math::{DVec2, Transform2};
use oxy_pattern::{Arrangement, EdgeShape, PieceId, SeamSegment};

use crate::{Document, PatternCommand};

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// Bodice outline shared by front and back: hem, right side, right armhole,
/// right shoulder, neckline, left shoulder, left armhole, left side
/// (edge `i` runs from point `i` to point `i + 1`).
fn bodice(neck: EdgeShape) -> (Vec<DVec2>, Vec<EdgeShape>) {
    let pts = vec![
        p(-0.28, 0.0),
        p(0.28, 0.0),
        p(0.28, 0.46),
        p(0.20, 0.66),
        p(0.08, 0.68),
        p(-0.08, 0.68),
        p(-0.20, 0.66),
        p(-0.28, 0.46),
    ];
    let mut shapes = vec![EdgeShape::Line; pts.len()];
    // Armholes curve inwards.
    shapes[2] = EdgeShape::Quad { c: p(0.21, 0.52) };
    shapes[6] = EdgeShape::Quad { c: p(-0.21, 0.52) };
    shapes[4] = neck;
    (pts, shapes)
}

/// A sleeveless top: front and back sewn at the sides and shoulders,
/// arranged in front of and behind the avatar, in cotton jersey.
pub fn tank_top() -> Document {
    let mut doc = Document::default();
    let front_neck = EdgeShape::Cubic {
        c1: p(0.07, 0.58),
        c2: p(-0.07, 0.58),
    };
    let back_neck = EdgeShape::Quad { c: p(0.0, 0.65) };
    let mut ids: Vec<PieceId> = Vec::new();
    for (name, neck, at, angle) in [
        ("Front", front_neck, p(-0.35, -0.34), 0.0),
        ("Back", back_neck, p(0.35, -0.34), std::f64::consts::PI),
    ] {
        let (points, shapes) = bodice(neck);
        let changes = doc
            .execute(&PatternCommand::CreatePiece {
                name: name.into(),
                points,
                shapes,
                transform: Transform2::from_translation(at),
            })
            .expect("sample piece is valid");
        let id = *changes.pieces.first().expect("one piece created");
        doc.execute(&PatternCommand::SetArrangement(
            id,
            Arrangement {
                angle,
                height: 1.17,
                radius: 0.24,
                ..Arrangement::default()
            },
        ))
        .expect("valid arrangement");
        ids.push(id);
    }
    let edge =
        |piece: PieceId, i: usize| doc.pattern().piece(piece).expect("piece").outline[i].edge;
    let seg = |e, u0, u1| SeamSegment { edge: e, u0, u1 };
    let (front, back) = (ids[0], ids[1]);
    // Seen from outside, the back is mirrored: its left edges meet the
    // front's right edges. Each pair runs hem→armhole or neck→shoulder tip.
    let seams = [
        (seg(edge(front, 1), 0.0, 1.0), seg(edge(back, 7), 1.0, 0.0)),
        (seg(edge(front, 7), 1.0, 0.0), seg(edge(back, 1), 0.0, 1.0)),
        (seg(edge(front, 3), 1.0, 0.0), seg(edge(back, 5), 0.0, 1.0)),
        (seg(edge(front, 5), 0.0, 1.0), seg(edge(back, 3), 1.0, 0.0)),
    ];
    for (a, b) in seams {
        doc.execute(&PatternCommand::AddSeam {
            side_a: vec![a],
            side_b: vec![b],
            reversed: false,
        })
        .expect("valid seam");
    }
    doc.execute(&PatternCommand::SetFabric(
        ids.clone(),
        oxy_material::DEFAULT_FABRIC.into(),
    ))
    .expect("pieces exist");
    doc.clear_history();
    doc.drain_events();
    doc
}

#[cfg(test)]
mod tests {
    #[test]
    fn tank_top_is_lint_clean() {
        let doc = super::tank_top();
        assert_eq!(doc.pattern().piece_count(), 2);
        assert_eq!(doc.pattern().seams().count(), 4);
        let issues = oxy_pattern::lint::lint(doc.pattern());
        assert!(issues.is_empty(), "{issues:?}");
        assert!(!doc.history().can_undo());
    }
}
