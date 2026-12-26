//! How the two sides of a seam line up (`docs/PATTERN_SYSTEM.md` §3).
//!
//! The ends of the sides always meet. Between them, notches pair up in
//! sewing order when both sides have equally many, and the cloth is spread
//! evenly from one pair to the next. Otherwise the whole length is spread
//! evenly.

use crate::ops::NOTCH_GAP;
use crate::{EdgeId, Pattern, Seam, SeamSegment};

/// A notch between the ends of a seam side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SideNotch {
    /// Index of the segment it lies on.
    pub segment: usize,
    /// Its position on that segment's edge.
    pub u: f64,
    /// Metres from the start of the side.
    pub at: f64,
}

/// Points that meet when a seam is closed, as metres from the start of each
/// side in sewing direction (so a reversed second side counts from its end).
#[derive(Clone, Debug, PartialEq)]
pub struct SeamMatch {
    /// Start, matched notches and end, in order: `[first side, second side]`.
    pub pairs: Vec<[f64; 2]>,
    /// Notches found on each side.
    pub notches: [usize; 2],
}

impl SeamMatch {
    /// Both sides have equally many notches (maybe none).
    pub fn matched(&self) -> bool {
        self.notches[0] == self.notches[1]
    }

    /// The point on side `1 - from` that meets `at` metres along side `from`.
    pub fn across(&self, from: usize, at: f64) -> f64 {
        let to = 1 - from;
        let k = self
            .pairs
            .partition_point(|p| p[from] <= at)
            .clamp(1, self.pairs.len() - 1);
        let (p, q) = (self.pairs[k - 1], self.pairs[k]);
        let span = q[from] - p[from];
        let f = if span > 0.0 {
            ((at - p[from]) / span).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p[to] + (q[to] - p[to]) * f
    }
}

impl Pattern {
    /// Notches strictly inside a seam side, in its stored order. A notch at
    /// the corner between two segments counts; one at the ends does not,
    /// because the ends meet anyway.
    pub fn side_notches(&self, side: &[SeamSegment]) -> Vec<SideNotch> {
        let total = self.seam_side_length(side);
        let mut out: Vec<SideNotch> = Vec::new();
        let mut start = 0.0;
        for (segment, g) in side.iter().enumerate() {
            let (Some(edge), Some(len)) = (self.edge(g.edge), self.edge_length(g.edge)) else {
                continue;
            };
            let (lo, hi) = (g.u0.min(g.u1), g.u0.max(g.u1));
            let mut here: Vec<SideNotch> = edge
                .notches
                .iter()
                .filter(|n| (lo..=hi).contains(&n.u))
                .map(|n| SideNotch {
                    segment,
                    u: n.u,
                    at: start + (n.u - g.u0).abs() * len,
                })
                .collect();
            here.sort_by(|a, b| a.at.total_cmp(&b.at));
            for n in here {
                let near = |x: f64| (n.at - x).abs() < NOTCH_GAP * 0.5;
                // Both edges at a corner may carry a notch there.
                if !near(0.0) && !near(total) && !out.last().is_some_and(|l| near(l.at)) {
                    out.push(n);
                }
            }
            start += (hi - lo) * len;
        }
        out
    }

    pub fn seam_match(&self, seam: &Seam) -> SeamMatch {
        let len = [&seam.side_a, &seam.side_b].map(|s| self.seam_side_length(s));
        let a: Vec<f64> = self
            .side_notches(&seam.side_a)
            .iter()
            .map(|n| n.at)
            .collect();
        let mut b: Vec<f64> = self
            .side_notches(&seam.side_b)
            .iter()
            .map(|n| n.at)
            .collect();
        if seam.reversed {
            b = b.into_iter().rev().map(|x| len[1] - x).collect();
        }
        let notches = [a.len(), b.len()];
        let mut pairs = vec![[0.0; 2]];
        if a.len() == b.len() {
            pairs.extend(a.into_iter().zip(b).map(|(a, b)| [a, b]));
        }
        pairs.push(len);
        SeamMatch { pairs, notches }
    }

    /// Edge position `at` metres from the start of a seam side.
    pub fn point_on_side(&self, side: &[SeamSegment], at: f64) -> Option<(EdgeId, f64)> {
        let mut left = at.max(0.0);
        for (k, g) in side.iter().enumerate() {
            let len = self.edge_length(g.edge)? * (g.u1 - g.u0).abs();
            if left <= len || k + 1 == side.len() {
                let f = if len > 0.0 {
                    (left / len).min(1.0)
                } else {
                    0.0
                };
                return Some((g.edge, g.u0 + (g.u1 - g.u0) * f));
            }
            left -= len;
        }
        None
    }

    /// The edge position sewn to `u` on `edge`. `None` where the edge is not
    /// sewn and at the ends of a seam.
    pub fn sewn_to(&self, edge: EdgeId, u: f64) -> Option<(EdgeId, f64)> {
        for (_, seam) in self.seams() {
            for (from, side) in [&seam.side_a, &seam.side_b].into_iter().enumerate() {
                let mut start = 0.0;
                for g in side {
                    let len = self.edge_length(g.edge)?;
                    let (lo, hi) = (g.u0.min(g.u1), g.u0.max(g.u1));
                    if g.edge != edge || !(lo..=hi).contains(&u) {
                        start += (hi - lo) * len;
                        continue;
                    }
                    let total = [&seam.side_a, &seam.side_b].map(|s| self.seam_side_length(s));
                    let mut at = start + (u - g.u0).abs() * len;
                    if at < NOTCH_GAP * 0.5 || at > total[from] - NOTCH_GAP * 0.5 {
                        break;
                    }
                    // The second side counts from its other end when reversed.
                    let flip = |x: f64, side: usize| {
                        if side == 1 && seam.reversed {
                            total[1] - x
                        } else {
                            x
                        }
                    };
                    at = flip(at, from);
                    let there = flip(self.seam_match(seam).across(from, at), 1 - from);
                    let other = if from == 0 {
                        &seam.side_b
                    } else {
                        &seam.side_a
                    };
                    return self.point_on_side(other, there);
                }
            }
        }
        None
    }
}
