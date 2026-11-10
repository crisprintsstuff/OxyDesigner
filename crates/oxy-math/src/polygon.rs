//! Polygon utilities for pattern outlines.

use glam::DVec2;

/// Orientation of an ordered point triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    CounterClockwise,
    Clockwise,
    Collinear,
}

/// Exact orientation test (Shewchuk's adaptive predicate via the `robust` crate).
pub fn orient2d(a: DVec2, b: DVec2, c: DVec2) -> Orientation {
    let det = robust::orient2d(
        robust::Coord { x: a.x, y: a.y },
        robust::Coord { x: b.x, y: b.y },
        robust::Coord { x: c.x, y: c.y },
    );
    if det > 0.0 {
        Orientation::CounterClockwise
    } else if det < 0.0 {
        Orientation::Clockwise
    } else {
        Orientation::Collinear
    }
}

/// Signed area of a closed polygon (positive when counter-clockwise).
/// The closing edge from the last point back to the first is implicit.
pub fn signed_area(points: &[DVec2]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let n = points.len();
    0.5 * (0..n)
        .map(|i| points[i].perp_dot(points[(i + 1) % n]))
        .sum::<f64>()
}

/// Even-odd point-in-polygon test. Points exactly on the boundary may be
/// classified either way.
pub fn point_in_polygon(q: DVec2, points: &[DVec2]) -> bool {
    let n = points.len();
    let mut inside = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (points[i], points[j]);
        if (a.y > q.y) != (b.y > q.y) {
            let x = a.x + (q.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if q.x < x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Whether two closed segments `[a, b]` and `[c, d]` intersect (exact).
pub fn segments_intersect(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    use Orientation::Collinear;
    let o1 = orient2d(a, b, c);
    let o2 = orient2d(a, b, d);
    let o3 = orient2d(c, d, a);
    let o4 = orient2d(c, d, b);
    if o1 != o2
        && o3 != o4
        && o1 != Collinear
        && o2 != Collinear
        && o3 != Collinear
        && o4 != Collinear
    {
        return true;
    }
    let on = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (o1 == Collinear && on(a, b, c))
        || (o2 == Collinear && on(a, b, d))
        || (o3 == Collinear && on(c, d, a))
        || (o4 == Collinear && on(c, d, b))
}

/// Whether a closed polygon has any non-adjacent edges that intersect.
///
/// O(n²); fine for pattern outlines (hundreds of points). A sweep-line version
/// can replace it if profiling demands.
pub fn polygon_self_intersects(points: &[DVec2]) -> bool {
    let n = points.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        for j in (i + 1)..n {
            // Skip adjacent edges (they share a vertex).
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (c, d) = (points[j], points[(j + 1) % n]);
            if segments_intersect(a, b, c, d) {
                return true;
            }
        }
    }
    false
}

/// Offset an open polyline sideways by `distance`. Positive offsets go to the
/// right of the walking direction, which is *outside* a counter-clockwise
/// outline. Interior corners use a miter join, limited to 4× the distance so
/// sharp corners do not spike.
pub fn offset_polyline(points: &[DVec2], distance: f64) -> Vec<DVec2> {
    let n = points.len();
    if n < 2 {
        return points.to_vec();
    }
    let right = |a: DVec2, b: DVec2| {
        let d = (b - a).normalize_or_zero();
        DVec2::new(d.y, -d.x)
    };
    (0..n)
        .map(|i| {
            let normal = match i {
                0 => right(points[0], points[1]),
                _ if i == n - 1 => right(points[n - 2], points[n - 1]),
                _ => {
                    let (n1, n2) = (
                        right(points[i - 1], points[i]),
                        right(points[i], points[i + 1]),
                    );
                    let bisector = (n1 + n2).normalize_or(n1);
                    // Miter length 1/cos(half angle), capped.
                    let cos_half = bisector.dot(n1).max(0.25);
                    return points[i] + bisector * (distance / cos_half);
                }
            };
            points[i] + normal * distance
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<DVec2> {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(0.0, 1.0),
        ]
    }

    #[test]
    fn area_and_orientation() {
        let s = square();
        assert_eq!(signed_area(&s), 1.0);
        let mut r = s.clone();
        r.reverse();
        assert_eq!(signed_area(&r), -1.0);
        assert_eq!(orient2d(s[0], s[1], s[2]), Orientation::CounterClockwise);
        assert_eq!(
            orient2d(s[0], s[1], DVec2::new(2.0, 0.0)),
            Orientation::Collinear
        );
    }

    #[test]
    fn inside_outside() {
        let s = square();
        assert!(point_in_polygon(DVec2::new(0.5, 0.5), &s));
        assert!(!point_in_polygon(DVec2::new(1.5, 0.5), &s));
    }

    #[test]
    fn offset_of_ccw_square_edges_goes_outside() {
        // Bottom then right edge of a CCW unit square, offset outward by 0.1.
        let pts = [
            DVec2::new(0.0, 0.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(1.0, 1.0),
        ];
        let off = offset_polyline(&pts, 0.1);
        assert!((off[0] - DVec2::new(0.0, -0.1)).length() < 1e-12);
        assert!(
            (off[1] - DVec2::new(1.1, -0.1)).length() < 1e-12,
            "miter corner {}",
            off[1]
        );
        assert!((off[2] - DVec2::new(1.1, 1.0)).length() < 1e-12);
    }

    #[test]
    fn self_intersection() {
        assert!(!polygon_self_intersects(&square()));
        let bowtie = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(0.0, 1.0),
        ];
        assert!(polygon_self_intersects(&bowtie));
    }
}
