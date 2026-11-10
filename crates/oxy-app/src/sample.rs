//! A starter pattern so the canvas is not empty on launch: simple original
//! block shapes (front and back bodice, sleeve), in metres. It is built with
//! ordinary document commands, so it can be edited and its edits undone.

use oxy_doc::{Document, PatternCommand};
use oxy_math::{DVec2, Transform2};
use oxy_pattern::EdgeShape;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn sample_document() -> Document {
    let mut doc = Document::default();
    let line = EdgeShape::Line;

    // Front: scooped neckline as one cubic edge from (0.08, 0.68) to (-0.08, 0.68).
    let front_pts = [
        p(-0.26, 0.0),
        p(0.26, 0.0),
        p(0.26, 0.50),
        p(0.20, 0.66),
        p(0.08, 0.68),
        p(-0.08, 0.68),
        p(-0.20, 0.66),
        p(-0.26, 0.50),
    ];
    let mut front_shapes = vec![line; front_pts.len()];
    front_shapes[4] = EdgeShape::Cubic {
        c1: p(0.07, 0.60),
        c2: p(-0.07, 0.60),
    };

    // Back: shallow neckline.
    let back_pts = [
        p(-0.26, 0.0),
        p(0.26, 0.0),
        p(0.26, 0.50),
        p(0.20, 0.66),
        p(0.08, 0.68),
        p(-0.08, 0.68),
        p(-0.20, 0.66),
        p(-0.26, 0.50),
    ];
    let mut back_shapes = vec![line; back_pts.len()];
    back_shapes[4] = EdgeShape::Quad { c: p(0.0, 0.655) };

    // Sleeve: curved cap from the right underarm to the left underarm.
    let sleeve_pts = [p(-0.20, 0.0), p(0.20, 0.0), p(0.22, 0.17), p(-0.22, 0.17)];
    let mut sleeve_shapes = vec![line; sleeve_pts.len()];
    sleeve_shapes[2] = EdgeShape::Cubic {
        c1: p(0.12, 0.33),
        c2: p(-0.12, 0.33),
    };

    for (name, points, shapes, at) in [
        ("Front", &front_pts[..], front_shapes, p(-0.60, -0.34)),
        ("Back", &back_pts[..], back_shapes, p(0.0, -0.34)),
        ("Sleeve", &sleeve_pts[..], sleeve_shapes, p(0.55, -0.15)),
    ] {
        doc.execute(&PatternCommand::CreatePiece {
            name: name.into(),
            points: points.to_vec(),
            shapes,
            transform: Transform2::from_translation(at),
        })
        .expect("sample piece is valid");
    }
    doc.clear_history();
    doc.drain_events();
    doc
}

#[cfg(test)]
mod tests {
    #[test]
    fn sample_is_lint_clean() {
        let doc = super::sample_document();
        assert_eq!(doc.pattern().piece_count(), 3);
        assert!(oxy_pattern::lint::lint(doc.pattern()).is_empty());
        assert!(!doc.history().can_undo());
    }
}
