//! Transfer between triangulations in a shared piece-local material frame.
use oxy_math::{Aabb2, DVec2, Vec3};

struct Node {
    bounds: Aabb2,
    children: Option<Box<[Node; 2]>>,
    start: usize,
    len: usize,
}

impl Node {
    fn build(points: &[DVec2], tris: &mut [[usize; 3]], start: usize) -> Self {
        let bounds = Aabb2::from_points(tris.iter().flatten().map(|&i| points[i]));
        let len = tris.len();
        let children = (len > 8).then(|| {
            let size = bounds.max - bounds.min;
            let axis = usize::from(size.y > size.x);
            let key = |t: &[usize; 3]| t.iter().map(|&i| points[i][axis]).sum::<f64>();
            tris.select_nth_unstable_by(len / 2, |a, b| key(a).total_cmp(&key(b)));
            let (l, r) = tris.split_at_mut(len / 2);
            Box::new([
                Self::build(points, l, start),
                Self::build(points, r, start + len / 2),
            ])
        });
        Self {
            bounds,
            children,
            start,
            len,
        }
    }

    fn distance(&self, p: DVec2) -> f64 {
        p.distance_squared(p.clamp(self.bounds.min, self.bounds.max))
    }

    fn visit(&self, p: DVec2, points: &[DVec2], tris: &[[usize; 3]], best: &mut Sample) {
        if self.distance(p) >= best.dist2 {
            return;
        }
        if let Some(children) = &self.children {
            let first = usize::from(children[1].distance(p) < children[0].distance(p));
            for i in [first, 1 - first] {
                children[i].visit(p, points, tris, best);
            }
            return;
        }
        for &ids in &tris[self.start..self.start + self.len] {
            let t = ids.map(|i| points[i]);
            let [a, b, c] = t;
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-18 {
                continue;
            }
            let weights =
                |q: DVec2| DVec2::new((q - a).perp_dot(c - a), (b - a).perp_dot(q - a)) / area;
            let uv = weights(p);
            if uv.min_element() >= 0. && uv.x + uv.y <= 1. {
                *best = Sample {
                    ids,
                    uv,
                    anchor: uv,
                    dist2: 0.,
                };
                return;
            }
            for i in 0..3 {
                let edge = t[(i + 1) % 3] - t[i];
                let q = t[i] + edge * ((p - t[i]).dot(edge) / edge.length_squared()).clamp(0., 1.);
                let dist2 = p.distance_squared(q);
                if dist2 < best.dist2 {
                    *best = Sample {
                        ids,
                        uv,
                        anchor: weights(q),
                        dist2,
                    };
                }
            }
        }
    }
}

#[derive(Default, Debug)]
struct Sample {
    ids: [usize; 3],
    uv: DVec2,
    anchor: DVec2,
    dist2: f64,
}

impl Sample {
    fn at(&self, field: &[Vec3], uv: DVec2) -> Vec3 {
        let [a, b, c] = self.ids.map(|i| field[i]);
        a + (b - a) * uv.x as f32 + (c - a) * uv.y as f32
    }
}

/// Correspondence from new rest vertices to old triangles (metres).
#[derive(Debug)]
pub struct BaryMap(Vec<Sample>);

impl BaryMap {
    /// Index the original triangles once. Invalid or degenerate inputs with
    /// no usable surface return None.
    pub fn new(old: &[DVec2], triangles: &[[u32; 3]], new: &[DVec2]) -> Option<Self> {
        let mut tris: Vec<_> = triangles.iter().map(|t| t.map(|i| i as usize)).collect();
        if tris.is_empty() || tris.iter().flatten().any(|&i| i >= old.len()) {
            return None;
        }
        let tree = Node::build(old, &mut tris, 0);
        let mut samples = Vec::with_capacity(new.len());
        for &p in new {
            let mut best = Sample {
                dist2: f64::INFINITY,
                ..Default::default()
            };
            tree.visit(p, old, &tris, &mut best);
            if !best.dist2.is_finite() {
                return None;
            }
            samples.push(best);
        }
        Some(Self(samples))
    }

    /// Interpolate positions (m) and velocities (m/s). Extend the surface
    /// tangent by at most the added material length. Outside the old panel
    /// take velocity at the nearest boundary to avoid injecting momentum.
    pub fn transfer(&self, positions: &[Vec3], velocities: &[Vec3]) -> (Vec<Vec3>, Vec<Vec3>) {
        self.0
            .iter()
            .map(|s| {
                let anchor = s.at(positions, s.anchor);
                let mut x = s.at(positions, s.uv);
                if s.dist2 > 0. {
                    x = anchor + (x - anchor).clamp_length_max(s.dist2.sqrt() as f32);
                }
                (x, s.at(velocities, s.anchor))
            })
            .unzip()
    }

    /// Relax rest lengths on newly added material only. Keep the overlapping
    /// portion of the old drape fixed, even at the join.
    pub fn relax(&self, rest: &[DVec2], triangles: &[[u32; 3]], x: &mut [Vec3]) {
        let added = |i: usize| self.0[i].dist2 > 1e-14;
        for _ in 0..4 {
            for t in triangles {
                for i in 0..3 {
                    let (a, b) = (t[i] as usize, t[(i + 1) % 3] as usize);
                    if !added(a) && !added(b) {
                        continue;
                    }
                    let delta = x[b] - x[a];
                    let correction = (delta
                        - delta.normalize_or_zero() * rest[a].distance(rest[b]) as f32)
                        * 0.25;
                    if added(a) {
                        x[a] += correction;
                    }
                    if added(b) {
                        x[b] -= correction;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn affine_fields_follow_material_even_for_equal_vertex_counts() {
        let rest = [DVec2::ZERO, DVec2::X, DVec2::Y];
        let tri = [[0, 1, 2]];
        let new = [DVec2::Y, DVec2::new(0.2, 0.3), DVec2::new(1.2, 0.)];
        let map = BaryMap::new(&rest, &tri, &new).expect("triangle");
        let x = [Vec3::Z, Vec3::Z + Vec3::X, Vec3::Z + Vec3::Y];
        let (mut moved, v) = map.transfer(&x, &[Vec3::ZERO, Vec3::X, Vec3::Y]);
        assert_eq!(moved[0], x[2]);
        assert!(moved[1].distance(Vec3::new(0.2, 0.3, 1.)) < 1e-6);
        assert!(v[1].distance(Vec3::new(0.2, 0.3, 0.)) < 1e-6);
        assert_eq!(v[2], Vec3::X);
        let before = moved.clone();
        moved[2] += Vec3::X;
        map.relax(&new, &tri, &mut moved);
        assert_eq!(moved[..2], before[..2]);
        assert!(moved[2].distance(before[2]) < 1.);
        assert!(BaryMap::new(&rest, &[[0, 0, 0]], &new).is_none());
    }
}
