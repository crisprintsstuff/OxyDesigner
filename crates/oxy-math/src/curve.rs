//! 2D curves used for pattern edges.
//!
//! [`Curve2`] wraps line, quadratic and cubic Bézier segments (via [`kurbo`])
//! and adds arc-length parameterisation, splitting, nearest-point queries and
//! adaptive flattening. Seams and notches refer to positions along edges by
//! normalised arc length, so these operations must be accurate and stable.

use glam::DVec2;
use kurbo::{
    CubicBez, Line, ParamCurve, ParamCurveArclen, ParamCurveDeriv, ParamCurveNearest, Point,
    QuadBez,
};

/// Default accuracy for arc-length computations, in metres (1 µm).
pub const DEFAULT_ACCURACY: f64 = 1e-6;

#[inline]
fn p(v: DVec2) -> Point {
    Point::new(v.x, v.y)
}

#[inline]
fn v(p: Point) -> DVec2 {
    DVec2::new(p.x, p.y)
}

/// A single 2D curve segment, parameterised over `t ∈ [0, 1]`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Curve2 {
    Line {
        a: DVec2,
        b: DVec2,
    },
    Quad {
        a: DVec2,
        c: DVec2,
        b: DVec2,
    },
    Cubic {
        a: DVec2,
        c1: DVec2,
        c2: DVec2,
        b: DVec2,
    },
}

impl Curve2 {
    pub fn line(a: DVec2, b: DVec2) -> Self {
        Self::Line { a, b }
    }

    pub fn quad(a: DVec2, c: DVec2, b: DVec2) -> Self {
        Self::Quad { a, c, b }
    }

    pub fn cubic(a: DVec2, c1: DVec2, c2: DVec2, b: DVec2) -> Self {
        Self::Cubic { a, c1, c2, b }
    }

    pub fn start(&self) -> DVec2 {
        match *self {
            Self::Line { a, .. } | Self::Quad { a, .. } | Self::Cubic { a, .. } => a,
        }
    }

    pub fn end(&self) -> DVec2 {
        match *self {
            Self::Line { b, .. } | Self::Quad { b, .. } | Self::Cubic { b, .. } => b,
        }
    }

    /// Control polygon including end points.
    pub fn control_points(&self) -> Vec<DVec2> {
        match *self {
            Self::Line { a, b } => vec![a, b],
            Self::Quad { a, c, b } => vec![a, c, b],
            Self::Cubic { a, c1, c2, b } => vec![a, c1, c2, b],
        }
    }

    /// Point at curve parameter `t ∈ [0, 1]` (not arc length).
    pub fn eval(&self, t: f64) -> DVec2 {
        match *self {
            Self::Line { a, b } => a.lerp(b, t),
            Self::Quad { a, c, b } => v(QuadBez::new(p(a), p(c), p(b)).eval(t)),
            Self::Cubic { a, c1, c2, b } => v(CubicBez::new(p(a), p(c1), p(c2), p(b)).eval(t)),
        }
    }

    /// Derivative `dP/dt` at parameter `t`.
    pub fn derivative(&self, t: f64) -> DVec2 {
        match *self {
            Self::Line { a, b } => b - a,
            Self::Quad { a, c, b } => v(QuadBez::new(p(a), p(c), p(b)).deriv().eval(t)),
            Self::Cubic { a, c1, c2, b } => {
                v(CubicBez::new(p(a), p(c1), p(c2), p(b)).deriv().eval(t))
            }
        }
    }

    /// Unit tangent at parameter `t`; falls back to the chord direction for
    /// degenerate derivatives (e.g. coincident control points).
    pub fn tangent(&self, t: f64) -> DVec2 {
        self.derivative(t)
            .try_normalize()
            .or_else(|| (self.end() - self.start()).try_normalize())
            .unwrap_or(DVec2::X)
    }

    /// Total arc length.
    pub fn length(&self) -> f64 {
        self.length_with(DEFAULT_ACCURACY)
    }

    pub fn length_with(&self, accuracy: f64) -> f64 {
        match *self {
            Self::Line { a, b } => a.distance(b),
            Self::Quad { a, c, b } => QuadBez::new(p(a), p(c), p(b)).arclen(accuracy),
            Self::Cubic { a, c1, c2, b } => {
                CubicBez::new(p(a), p(c1), p(c2), p(b)).arclen(accuracy)
            }
        }
    }

    /// Arc length from the start up to parameter `t`.
    pub fn length_to(&self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        if t == 0.0 {
            return 0.0;
        }
        self.subsegment(0.0, t).length()
    }

    /// Curve parameter `t` at which the arc length from the start equals `s`.
    /// `s` is clamped to `[0, length]`.
    pub fn t_at_length(&self, s: f64) -> f64 {
        if s <= 0.0 {
            return 0.0;
        }
        match *self {
            Self::Line { a, b } => {
                let len = a.distance(b);
                if len == 0.0 { 0.0 } else { (s / len).min(1.0) }
            }
            Self::Quad { a, c, b } => QuadBez::new(p(a), p(c), p(b))
                .inv_arclen(s, DEFAULT_ACCURACY * 0.1)
                .clamp(0.0, 1.0),
            Self::Cubic { a, c1, c2, b } => CubicBez::new(p(a), p(c1), p(c2), p(b))
                .inv_arclen(s, DEFAULT_ACCURACY * 0.1)
                .clamp(0.0, 1.0),
        }
    }

    /// Point at normalised arc length `u ∈ [0, 1]`.
    pub fn eval_normalized_length(&self, u: f64) -> DVec2 {
        self.eval(self.t_at_length(u.clamp(0.0, 1.0) * self.length()))
    }

    /// The part of the curve between parameters `t0` and `t1`.
    pub fn subsegment(&self, t0: f64, t1: f64) -> Self {
        let r = t0..t1;
        match *self {
            Self::Line { a, b } => Self::Line {
                a: a.lerp(b, t0),
                b: a.lerp(b, t1),
            },
            Self::Quad { a, c, b } => {
                let q = QuadBez::new(p(a), p(c), p(b)).subsegment(r);
                Self::Quad {
                    a: v(q.p0),
                    c: v(q.p1),
                    b: v(q.p2),
                }
            }
            Self::Cubic { a, c1, c2, b } => {
                let q = CubicBez::new(p(a), p(c1), p(c2), p(b)).subsegment(r);
                Self::Cubic {
                    a: v(q.p0),
                    c1: v(q.p1),
                    c2: v(q.p2),
                    b: v(q.p3),
                }
            }
        }
    }

    /// Split at parameter `t` into two curves of the same kind.
    pub fn split(&self, t: f64) -> (Self, Self) {
        (self.subsegment(0.0, t), self.subsegment(t, 1.0))
    }

    /// The same curve traversed in the opposite direction.
    #[must_use]
    pub fn reversed(&self) -> Self {
        match *self {
            Self::Line { a, b } => Self::Line { a: b, b: a },
            Self::Quad { a, c, b } => Self::Quad { a: b, c, b: a },
            Self::Cubic { a, c1, c2, b } => Self::Cubic {
                a: b,
                c1: c2,
                c2: c1,
                b: a,
            },
        }
    }

    /// Nearest point on the curve to `q`: returns `(t, distance)`.
    pub fn nearest(&self, q: DVec2) -> (f64, f64) {
        let n = match *self {
            Self::Line { a, b } => Line::new(p(a), p(b)).nearest(p(q), DEFAULT_ACCURACY),
            Self::Quad { a, c, b } => {
                QuadBez::new(p(a), p(c), p(b)).nearest(p(q), DEFAULT_ACCURACY)
            }
            Self::Cubic { a, c1, c2, b } => {
                CubicBez::new(p(a), p(c1), p(c2), p(b)).nearest(p(q), DEFAULT_ACCURACY)
            }
        };
        (n.t, n.distance_sq.sqrt())
    }

    /// Adaptive flattening into a polyline whose maximum deviation from the
    /// curve is at most `tolerance`. Includes both end points.
    pub fn flatten(&self, tolerance: f64) -> Vec<DVec2> {
        let mut out = vec![self.start()];
        self.flatten_into(tolerance.max(1e-12), 0, &mut out);
        out
    }

    fn flatten_into(&self, tol: f64, depth: u32, out: &mut Vec<DVec2>) {
        const MAX_DEPTH: u32 = 24;
        if depth >= MAX_DEPTH || self.control_polygon_deviation() <= tol {
            out.push(self.end());
            return;
        }
        let (l, r) = self.split(0.5);
        l.flatten_into(tol, depth + 1, out);
        r.flatten_into(tol, depth + 1, out);
    }

    /// Upper bound on the distance between the curve and its chord: the
    /// maximum distance of interior control points from the chord segment
    /// (convex-hull property of Bézier curves).
    fn control_polygon_deviation(&self) -> f64 {
        let (a, b) = (self.start(), self.end());
        let interior: &[DVec2] = match self {
            Self::Line { .. } => return 0.0,
            Self::Quad { c, .. } => std::slice::from_ref(c),
            Self::Cubic { c1, c2, .. } => &[*c1, *c2][..],
        };
        interior
            .iter()
            .map(|&c| point_segment_distance(c, a, b))
            .fold(0.0, f64::max)
    }
}

/// Distance from point `q` to the segment `[a, b]`.
pub fn point_segment_distance(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let len2 = ab.length_squared();
    if len2 == 0.0 {
        return q.distance(a);
    }
    let t = ((q - a).dot(ab) / len2).clamp(0.0, 1.0);
    q.distance(a + ab * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;
    use proptest::prelude::*;

    fn arb_point() -> impl Strategy<Value = DVec2> {
        (-1.0..1.0f64, -1.0..1.0f64).prop_map(|(x, y)| DVec2::new(x, y))
    }

    fn arb_curve() -> impl Strategy<Value = Curve2> {
        prop_oneof![
            (arb_point(), arb_point()).prop_map(|(a, b)| Curve2::line(a, b)),
            (arb_point(), arb_point(), arb_point()).prop_map(|(a, c, b)| Curve2::quad(a, c, b)),
            (arb_point(), arb_point(), arb_point(), arb_point())
                .prop_map(|(a, c1, c2, b)| Curve2::cubic(a, c1, c2, b)),
        ]
    }

    #[test]
    fn line_length_and_eval() {
        let c = Curve2::line(DVec2::ZERO, DVec2::new(3.0, 4.0));
        assert_relative_eq!(c.length(), 5.0);
        assert_eq!(c.eval_normalized_length(0.5), DVec2::new(1.5, 2.0));
    }

    #[test]
    fn quarter_circle_cubic_length() {
        // Standard cubic approximation of a unit quarter circle.
        let k = 0.552_284_749_830_793_6;
        let c = Curve2::cubic(DVec2::X, DVec2::new(1.0, k), DVec2::new(k, 1.0), DVec2::Y);
        assert_relative_eq!(c.length(), std::f64::consts::FRAC_PI_2, epsilon = 1e-3);
    }

    #[test]
    fn reversed_has_same_length_and_swapped_ends() {
        let c = Curve2::cubic(
            DVec2::ZERO,
            DVec2::new(0.2, 1.0),
            DVec2::new(0.8, -1.0),
            DVec2::X,
        );
        let r = c.reversed();
        assert_eq!(r.start(), c.end());
        assert_relative_eq!(r.length(), c.length(), epsilon = 1e-9);
    }

    proptest! {
        /// Arc-length inversion: length_to(t_at_length(s)) ≈ s.
        #[test]
        fn arc_length_inversion(c in arb_curve(), u in 0.0..1.0f64) {
            let len = c.length();
            prop_assume!(len > 1e-3);
            let s = u * len;
            let t = c.t_at_length(s);
            prop_assert!((c.length_to(t) - s).abs() < 1e-5, "s={s} got={}", c.length_to(t));
        }

        #[test]
        fn split_preserves_length(c in arb_curve(), t in 0.01..0.99f64) {
            let (l, r) = c.split(t);
            prop_assert!((l.length() + r.length() - c.length()).abs() < 1e-5);
            prop_assert!((l.end() - c.eval(t)).length() < 1e-12);
        }

        #[test]
        fn flatten_within_tolerance(c in arb_curve(), tol in 1e-4..1e-2f64) {
            let pts = c.flatten(tol);
            prop_assert_eq!(pts[0], c.start());
            prop_assert_eq!(*pts.last().unwrap(), c.end());
            // Every sampled curve point lies within tol of the polyline.
            for i in 0..=50 {
                let q = c.eval(i as f64 / 50.0);
                let d = pts.windows(2)
                    .map(|w| point_segment_distance(q, w[0], w[1]))
                    .fold(f64::INFINITY, f64::min);
                prop_assert!(d <= tol + 1e-9, "deviation {d} > {tol}");
            }
        }

        #[test]
        fn nearest_on_curve_is_zero(c in arb_curve(), t in 0.0..1.0f64) {
            let (_, d) = c.nearest(c.eval(t));
            prop_assert!(d < 1e-5);
        }
    }
}
