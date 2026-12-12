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

/// Placeholder arms (see `oxy_mesh::primitives::placeholder_figure`): they
/// hang from (±0.225, 1.41) at 40° from vertical in an A-pose.
const ARM_SHOULDER: [f64; 2] = [0.225, 1.41];
const ARM_TILT_DEG: f64 = 40.0;

/// Arrangement wrapping a sleeve around one of the placeholder's arms
/// (`side` +1: the avatar's left, +X; −1: its right), centred `down` metres
/// along the arm from the shoulder, its middle facing away from the body.
pub fn placeholder_arm(side: f64, down: f64) -> Arrangement {
    let tilt = ARM_TILT_DEG.to_radians();
    let (s, c) = tilt.sin_cos();
    Arrangement {
        angle: side * std::f64::consts::FRAC_PI_2,
        height: ARM_SHOULDER[1] - down * c,
        radius: 0.075,
        offset: 0.0,
        axis: DVec2::new(side * (ARM_SHOULDER[0] + down * s), 0.0),
        wrap: true,
        tilt: side * tilt,
        orientation: Default::default(),
    }
}

fn seg(edge: oxy_pattern::EdgeId, u0: f64, u1: f64) -> SeamSegment {
    SeamSegment { edge, u0, u1 }
}

fn edge_of(doc: &Document, piece: PieceId, i: usize) -> oxy_pattern::EdgeId {
    doc.pattern().piece(piece).expect("piece").outline[i].edge
}

fn create(
    doc: &mut Document,
    name: &str,
    points: Vec<DVec2>,
    shapes: Vec<EdgeShape>,
    at: DVec2,
) -> PieceId {
    let changes = doc
        .execute(&PatternCommand::CreatePiece {
            name: name.into(),
            points,
            shapes,
            transform: Transform2::from_translation(at),
        })
        .expect("sample piece is valid");
    *changes.pieces.first().expect("one piece created")
}

fn sew(doc: &mut Document, side_a: Vec<SeamSegment>, side_b: Vec<SeamSegment>) {
    doc.execute(&PatternCommand::AddSeam {
        side_a,
        side_b,
        reversed: false,
    })
    .expect("valid seam");
}

/// Front and back sewn at the sides and shoulders, arranged in front of and
/// behind the avatar. Returns (front, back).
fn bodice_pieces(doc: &mut Document) -> (PieceId, PieceId) {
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
        let id = create(doc, name, points, shapes, at);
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
    let (front, back) = (ids[0], ids[1]);
    let e = |doc: &Document, piece, i| edge_of(doc, piece, i);
    // Seen from outside, the back is mirrored: its left edges meet the
    // front's right edges. Each pair runs hem→armhole or neck→shoulder tip.
    let seams = [
        (
            seg(e(doc, front, 1), 0.0, 1.0),
            seg(e(doc, back, 7), 1.0, 0.0),
        ),
        (
            seg(e(doc, front, 7), 1.0, 0.0),
            seg(e(doc, back, 1), 0.0, 1.0),
        ),
        (
            seg(e(doc, front, 3), 1.0, 0.0),
            seg(e(doc, back, 5), 0.0, 1.0),
        ),
        (
            seg(e(doc, front, 5), 0.0, 1.0),
            seg(e(doc, back, 3), 1.0, 0.0),
        ),
    ];
    for (a, b) in seams {
        sew(doc, vec![a], vec![b]);
    }
    (front, back)
}

fn finish(mut doc: Document) -> Document {
    let all: Vec<PieceId> = doc.pattern().pieces().map(|(id, _)| id).collect();
    doc.execute(&PatternCommand::SetFabric(
        all,
        oxy_material::DEFAULT_FABRIC.into(),
    ))
    .expect("pieces exist");
    doc.clear_history();
    doc.drain_events();
    doc
}

/// Names accepted by [`by_name`].
pub const NAMES: [&str; 2] = ["tank-top", "t-shirt"];

/// A starter garment by name (see [`NAMES`]).
pub fn by_name(name: &str) -> Option<Document> {
    match name {
        "tank-top" => Some(tank_top()),
        "t-shirt" => Some(t_shirt()),
        _ => None,
    }
}

/// A sleeveless top: front and back sewn at the sides and shoulders,
/// arranged in front of and behind the avatar, in cotton jersey.
pub fn tank_top() -> Document {
    let mut doc = Document::default();
    bodice_pieces(&mut doc);
    finish(doc)
}

/// Short sleeve: hem, back side, cap (back underarm → crown → front
/// underarm, in the outline's walking order), front side. The cap is as long
/// as the front and back armholes together, so it sets in without easing.
fn sleeve() -> (Vec<DVec2>, Vec<EdgeShape>) {
    let pts = vec![p(-0.18, 0.0), p(0.18, 0.0), p(0.18, 0.10), p(-0.18, 0.10)];
    let mut shapes = vec![EdgeShape::Line; 4];
    shapes[2] = EdgeShape::Quad { c: p(0.0, 0.3302) };
    (pts, shapes)
}

/// A short-sleeved T-shirt: the tank top's bodice plus two sleeves wrapped
/// around the placeholder's A-pose arms, each sewn to the front and back
/// armholes (one seam with two segments on the bodice side) and closed under
/// the arm.
pub fn t_shirt() -> Document {
    let mut doc = Document::default();
    let (front, back) = bodice_pieces(&mut doc);
    for (name, side, at) in [
        ("Left sleeve", 1.0, p(0.95, 0.0)),
        ("Right sleeve", -1.0, p(0.95, -0.45)),
    ] {
        let (points, shapes) = sleeve();
        let id = create(&mut doc, name, points, shapes, at);
        // Centred 0.12 m down the arm; the sleeve's middle faces away from
        // the body, so its underarm seam closes on the side facing the torso.
        doc.execute(&PatternCommand::SetArrangement(
            id,
            placeholder_arm(side, 0.12),
        ))
        .expect("valid arrangement");
        let sl: Vec<oxy_pattern::EdgeId> = (0..4).map(|i| edge_of(&doc, id, i)).collect();
        // Underarm: back side (edge 1, hem→cap) to front side (edge 3, cap→hem).
        sew(
            &mut doc,
            vec![seg(sl[1], 0.0, 1.0)],
            vec![seg(sl[3], 1.0, 0.0)],
        );
        // Armhole loop from the front underarm over the shoulder to the back
        // underarm, against the cap from its front end to its back end.
        // Left (+X): front's right armhole (edge 2, up), back's left (edge 6, down).
        // Right (−X): front's left armhole (edge 6, reversed: up), back's right (edge 2, reversed: down).
        let armhole = if side > 0.0 {
            vec![
                seg(edge_of(&doc, front, 2), 0.0, 1.0),
                seg(edge_of(&doc, back, 6), 0.0, 1.0),
            ]
        } else {
            vec![
                seg(edge_of(&doc, front, 6), 1.0, 0.0),
                seg(edge_of(&doc, back, 2), 1.0, 0.0),
            ]
        };
        // The sleeve piece's +x side faces the back on the left arm and the
        // front on the right arm; the cap (edge 2) runs from +x to −x.
        let cap = if side > 0.0 {
            seg(sl[2], 1.0, 0.0)
        } else {
            seg(sl[2], 0.0, 1.0)
        };
        sew(&mut doc, armhole, vec![cap]);
    }
    finish(doc)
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

    #[test]
    fn t_shirt_is_lint_clean_and_its_armholes_match_the_caps() {
        let doc = super::t_shirt();
        let p = doc.pattern();
        assert_eq!(p.piece_count(), 4);
        assert_eq!(p.seams().count(), 8);
        let issues = oxy_pattern::lint::lint(p);
        assert!(issues.is_empty(), "{issues:?}");
        for (_, seam) in p.seams() {
            let (a, b) = (
                p.seam_side_length(&seam.side_a),
                p.seam_side_length(&seam.side_b),
            );
            assert!((a - b).abs() < 0.002, "{a} vs {b}");
        }
    }
}
