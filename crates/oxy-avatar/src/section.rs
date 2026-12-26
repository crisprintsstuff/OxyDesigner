//! Plane sections through a triangle mesh.

use std::collections::HashMap;

use oxy_math::{Vec2, Vec3};
use oxy_mesh::TriMesh;

/// Mesh with vertices at equal positions merged, so sections do not break at
/// UV seams.
#[derive(Clone, Debug)]
pub(crate) struct Welded {
    pub positions: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

/// One connected outline of a plane section.
#[derive(Clone, Debug)]
pub(crate) struct Section {
    pub points: Vec<Vec3>,
    /// Centre of the outline, weighted by length.
    pub centre: Vec3,
    /// Total outline length, metres.
    pub length: f32,
}

impl Welded {
    pub fn new(mesh: &TriMesh) -> Self {
        let mut ids = HashMap::new();
        let mut positions = Vec::new();
        let map: Vec<u32> = mesh
            .positions
            .iter()
            .map(|p| {
                let key = (*p * 1e5).round().as_ivec3();
                *ids.entry(key).or_insert_with(|| {
                    positions.push(*p);
                    positions.len() as u32 - 1
                })
            })
            .collect();
        let triangles = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| map[i as usize]))
            .filter(|[a, b, c]| a != b && b != c && a != c)
            .collect();
        Self {
            positions,
            triangles,
        }
    }

    /// Outlines where the plane through `origin` with `normal` cuts the mesh.
    pub fn sections(&self, origin: Vec3, normal: Vec3) -> Vec<Section> {
        let side: Vec<f32> = self
            .positions
            .iter()
            .map(|p| (*p - origin).dot(normal))
            .collect();
        let mut points: Vec<Vec3> = Vec::new();
        let mut parent: Vec<usize> = Vec::new();
        let mut on_edge: HashMap<(u32, u32), usize> = HashMap::new();
        let mut segments = Vec::new();
        for t in &self.triangles {
            let above = t.map(|i| side[i as usize] >= 0.0);
            if above[0] == above[1] && above[1] == above[2] {
                continue;
            }
            let mut ends = [0usize; 2];
            let mut n = 0;
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if above[k] == above[(k + 1) % 3] {
                    continue;
                }
                ends[n] = *on_edge.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (da, db) = (side[a as usize], side[b as usize]);
                    let (pa, pb) = (self.positions[a as usize], self.positions[b as usize]);
                    points.push(pa.lerp(pb, da / (da - db)));
                    parent.push(parent.len());
                    points.len() - 1
                });
                n += 1;
            }
            segments.push(ends);
            let (a, b) = (root(&mut parent, ends[0]), root(&mut parent, ends[1]));
            parent[a] = b;
        }
        let mut groups: HashMap<usize, Section> = HashMap::new();
        for (i, p) in points.iter().enumerate() {
            groups
                .entry(root(&mut parent, i))
                .or_insert_with(|| Section {
                    points: Vec::new(),
                    centre: Vec3::ZERO,
                    length: 0.0,
                })
                .points
                .push(*p);
        }
        for [a, b] in segments {
            if let Some(g) = groups.get_mut(&root(&mut parent, a)) {
                let len = points[a].distance(points[b]);
                g.centre += (points[a] + points[b]) * (len / 2.0);
                g.length += len;
            }
        }
        let mut out: Vec<Section> = groups
            .into_values()
            .filter(|g| g.length > 1e-4)
            .map(|mut g| {
                g.centre /= g.length;
                g
            })
            .collect();
        // Hash order must not change results.
        out.sort_by(|a, b| {
            b.length
                .total_cmp(&a.length)
                .then(a.centre.x.total_cmp(&b.centre.x))
        });
        out
    }
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

impl Section {
    /// Smallest and largest value of a coordinate over the outline.
    pub fn range(&self, coordinate: impl Fn(Vec3) -> f32) -> (f32, f32) {
        self.points
            .iter()
            .map(|p| coordinate(*p))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v), hi.max(v))
            })
    }
}

/// Length of a tape pulled around horizontal points: the perimeter of their
/// convex hull (Andrew's monotone chain, 1979).
pub(crate) fn tape(points: impl Iterator<Item = Vec3>) -> f32 {
    let mut p: Vec<Vec2> = points.map(|p| Vec2::new(p.x, p.z)).collect();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    if p.len() < 3 {
        return 0.0;
    }
    let mut hull: Vec<Vec2> = Vec::new();
    let mut half = |iter: &mut dyn Iterator<Item = Vec2>| {
        let start = hull.len();
        for q in iter {
            while hull.len() >= start + 2 {
                let (a, b) = (hull[hull.len() - 2], hull[hull.len() - 1]);
                if (b - a).perp_dot(q - a) > 0.0 {
                    break;
                }
                hull.pop();
            }
            hull.push(q);
        }
        hull.pop();
    };
    half(&mut p.iter().copied());
    half(&mut p.iter().rev().copied());
    (0..hull.len())
        .map(|i| hull[i].distance(hull[(i + 1) % hull.len()]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_mesh::primitives;

    #[test]
    fn a_sphere_has_one_round_section() {
        let s = Welded::new(&primitives::uv_sphere(0.5, 64, 32)).sections(Vec3::ZERO, Vec3::Y);
        assert_eq!(s.len(), 1);
        assert!(s[0].centre.length() < 1e-3);
        let girth = std::f32::consts::PI;
        assert!((s[0].length - girth).abs() < 0.01, "{}", s[0].length);
        assert!((tape(s[0].points.iter().copied()) - girth).abs() < 0.01);
    }

    #[test]
    fn separate_parts_give_separate_sections() {
        let mut m = primitives::uv_sphere(0.1, 16, 8);
        let mut other = m.clone();
        other.scale_translate(1.0, Vec3::X);
        m.append(&other);
        assert_eq!(Welded::new(&m).sections(Vec3::ZERO, Vec3::Y).len(), 2);
        assert_eq!(
            Welded::new(&m).sections(Vec3::Y * 0.05, Vec3::Y).len(),
            2,
            "off-centre planes cut both"
        );
        assert!(Welded::new(&m).sections(Vec3::Y * 0.5, Vec3::Y).is_empty());
    }

    #[test]
    fn a_tape_spans_hollows() {
        // A concave "L" outline: the tape cuts the inner corner.
        let l = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let t = tape(l.iter().map(|&[x, z]| Vec3::new(x, 0.0, z)));
        assert!((t - (6.0 + 2f32.sqrt())).abs() < 1e-5, "{t}");
    }
}
