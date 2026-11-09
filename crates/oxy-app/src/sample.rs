//! Placeholder pattern shapes for the 2D canvas until the pattern editor
//! (Phase 1) exists. Simple original block shapes, in metres.

use oxy_math::{Curve2, DVec2};
use oxy_render::Shape2d;

fn piece(points: &[(f64, f64)], offset: DVec2, fill: [f32; 4]) -> Shape2d {
    Shape2d {
        outline: points
            .iter()
            .map(|&(x, y)| DVec2::new(x, y) + offset)
            .collect(),
        fill,
        stroke: [0.85, 0.87, 0.9, 1.0],
        stroke_px: 1.5,
    }
}

/// A basic bodice block (front and back) and a sleeve, laid out side by side.
pub fn sample_pattern() -> Vec<Shape2d> {
    // Half-width 0.26 m, length 0.68 m, with a scooped neckline from a cubic curve.
    let neck = Curve2::cubic(
        DVec2::new(-0.08, 0.68),
        DVec2::new(-0.07, 0.60),
        DVec2::new(0.07, 0.60),
        DVec2::new(0.08, 0.68),
    );
    let mut body: Vec<(f64, f64)> = vec![(-0.26, 0.0), (0.26, 0.0), (0.26, 0.50), (0.20, 0.66)];
    body.extend(neck.reversed().flatten(0.001).iter().map(|p| (p.x, p.y)));
    body.push((-0.20, 0.66));
    body.push((-0.26, 0.50));

    let back: Vec<(f64, f64)> = vec![
        (-0.26, 0.0),
        (0.26, 0.0),
        (0.26, 0.50),
        (0.20, 0.66),
        (0.08, 0.68),
        (0.0, 0.665),
        (-0.08, 0.68),
        (-0.20, 0.66),
        (-0.26, 0.50),
    ];
    let sleeve = [
        (-0.22, 0.0),
        (0.22, 0.0),
        (0.19, 0.20),
        (0.0, 0.30),
        (-0.19, 0.20),
    ];

    vec![
        piece(&body, DVec2::new(-0.60, -0.34), [0.20, 0.36, 0.58, 0.85]),
        piece(&back, DVec2::new(0.0, -0.34), [0.22, 0.45, 0.40, 0.85]),
        piece(&sleeve, DVec2::new(0.55, -0.15), [0.55, 0.38, 0.22, 0.85]),
    ]
}
