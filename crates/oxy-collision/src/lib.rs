//! Collision detection for cloth against bodies (`docs/SIMULATION.md` §8).
//!
//! [`TriangleBvh`] is a bounding volume hierarchy over a static triangle
//! mesh (the avatar) answering closest-point queries within a radius. It is
//! the broad and narrow phase for particle–body contacts. Signed distance
//! fields, spatial hashing for self-collision and CCD come later (P2.4/P2.5).
//!
//! The closest point on a triangle follows the region classification in
//! Ericson, *Real-Time Collision Detection* (2005), §5.1.5.

use oxy_math::{Aabb3, Ray3, Vec3};

/// Result of a closest-point query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closest {
    /// Closest point on the surface.
    pub point: Vec3,
    /// Unit normal of the triangle the point lies on (its winding's front side).
    pub face_normal: Vec3,
    /// Distance from the query point to `point`.
    pub distance: f32,
    /// Index of the triangle in the input order.
    pub triangle: u32,
}

impl Closest {
    /// Signed distance: positive on the front (outside) of the face.
    pub fn signed_distance(&self, query: Vec3) -> f32 {
        let s = (query - self.point).dot(self.face_normal);
        if s >= 0.0 {
            self.distance
        } else {
            -self.distance
        }
    }

    /// Direction that pushes `query` out of the surface. Along the
    /// point-to-surface vector when the point is clear of the surface (smooth
    /// around edges and corners), otherwise the face normal.
    pub fn push_direction(&self, query: Vec3) -> Vec3 {
        let d = query - self.point;
        let len = d.length();
        if len > 1e-5 {
            let dir = d / len;
            if dir.dot(self.face_normal) >= 0.0 {
                dir
            } else {
                -dir
            }
        } else {
            self.face_normal
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Node {
    bounds: Aabb3,
    /// Leaf: first index into `order`. Interior: index of the left child
    /// (the right child is `left + 1`).
    start: u32,
    /// Number of triangles for a leaf, 0 for an interior node.
    count: u32,
}

/// BVH over a static triangle soup.
#[derive(Clone, Debug, Default)]
pub struct TriangleBvh {
    tris: Vec<[Vec3; 3]>,
    normals: Vec<Vec3>,
    nodes: Vec<Node>,
    order: Vec<u32>,
}

const LEAF_SIZE: usize = 4;

impl TriangleBvh {
    /// Build from positions and triangle indices. Degenerate triangles are kept
    /// (they still have a closest point) but get an arbitrary normal.
    pub fn new(positions: &[Vec3], triangles: &[[u32; 3]]) -> Self {
        let tris: Vec<[Vec3; 3]> = triangles
            .iter()
            .map(|t| t.map(|i| positions[i as usize]))
            .collect();
        let normals = tris
            .iter()
            .map(|[a, b, c]| (*b - *a).cross(*c - *a).normalize_or(Vec3::Y))
            .collect();
        let mut bvh = Self {
            order: (0..tris.len() as u32).collect(),
            tris,
            normals,
            nodes: Vec::new(),
        };
        if !bvh.tris.is_empty() {
            let centroids: Vec<Vec3> = bvh
                .tris
                .iter()
                .map(|[a, b, c]| (*a + *b + *c) / 3.0)
                .collect();
            bvh.nodes.push(Node {
                bounds: Aabb3::EMPTY,
                start: 0,
                count: bvh.tris.len() as u32,
            });
            bvh.split(0, &centroids);
        }
        bvh
    }

    pub fn triangle_count(&self) -> usize {
        self.tris.len()
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    /// Bounds of all triangles.
    pub fn bounds(&self) -> Aabb3 {
        self.nodes.first().map_or(Aabb3::EMPTY, |n| n.bounds)
    }

    fn split(&mut self, node: usize, centroids: &[Vec3]) {
        let (start, count) = (
            self.nodes[node].start as usize,
            self.nodes[node].count as usize,
        );
        let range = start..start + count;
        let bounds = self.order[range.clone()]
            .iter()
            .flat_map(|&t| self.tris[t as usize])
            .fold(Aabb3::EMPTY, Aabb3::including);
        self.nodes[node].bounds = bounds;
        if count <= LEAF_SIZE {
            return;
        }
        let cb = self.order[range.clone()]
            .iter()
            .map(|&t| centroids[t as usize])
            .fold(Aabb3::EMPTY, Aabb3::including);
        let size = cb.size();
        let axis = if size.x >= size.y && size.x >= size.z {
            0
        } else if size.y >= size.z {
            1
        } else {
            2
        };
        if size[axis] <= 0.0 {
            return; // all centroids coincide: keep a (large) leaf
        }
        let mid = count / 2;
        self.order[range].select_nth_unstable_by(mid, |&a, &b| {
            centroids[a as usize][axis].total_cmp(&centroids[b as usize][axis])
        });
        let left = self.nodes.len();
        self.nodes.push(Node {
            bounds: Aabb3::EMPTY,
            start: start as u32,
            count: mid as u32,
        });
        self.nodes.push(Node {
            bounds: Aabb3::EMPTY,
            start: (start + mid) as u32,
            count: (count - mid) as u32,
        });
        self.nodes[node].start = left as u32;
        self.nodes[node].count = 0;
        self.split(left, centroids);
        self.split(left + 1, centroids);
    }

    /// Closest point to `p` on one triangle (by input index), with no radius
    /// limit. Used to re-check a cached contact cheaply.
    pub fn closest_on_triangle(&self, triangle: u32, p: Vec3) -> Option<Closest> {
        let [a, b, c] = *self.tris.get(triangle as usize)?;
        let point = closest_point_on_triangle(p, a, b, c);
        Some(Closest {
            point,
            face_normal: self.normals[triangle as usize],
            distance: (p - point).length(),
            triangle,
        })
    }

    /// Whether a body triangle blocks the ray before `distance_m` metres.
    pub fn occludes(&self, ray: &Ray3, distance_m: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let node = self.nodes[index as usize];
            if !ray
                .intersect_aabb(&node.bounds)
                .is_some_and(|t| t < distance_m)
            {
                continue;
            }
            if node.count == 0 {
                stack.extend([node.start, node.start + 1]);
            } else {
                for &id in &self.order[node.start as usize..(node.start + node.count) as usize] {
                    let [a, b, c] = self.tris[id as usize];
                    if ray
                        .intersect_triangle(a, b, c)
                        .is_some_and(|t| t < distance_m)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Closest surface point to `p` no farther than `max_distance`.
    pub fn closest_point(&self, p: Vec3, max_distance: f32) -> Option<Closest> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best_d2 = max_distance * max_distance;
        let mut best: Option<(Vec3, u32)> = None;
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let node = self.nodes[stack[top] as usize];
            if aabb_distance2(&node.bounds, p) > best_d2 {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.start as usize..(node.start + node.count) as usize] {
                    let [a, b, c] = self.tris[t as usize];
                    let q = closest_point_on_triangle(p, a, b, c);
                    let d2 = (p - q).length_squared();
                    if d2 <= best_d2 {
                        best_d2 = d2;
                        best = Some((q, t));
                    }
                }
            } else if top + 2 <= stack.len() {
                // Visit the nearer child first (pushed last).
                let (l, r) = (node.start, node.start + 1);
                let dl = aabb_distance2(&self.nodes[l as usize].bounds, p);
                let dr = aabb_distance2(&self.nodes[r as usize].bounds, p);
                let (near, far) = if dl <= dr { (l, r) } else { (r, l) };
                stack[top] = far;
                stack[top + 1] = near;
                top += 2;
            }
        }
        best.map(|(point, t)| Closest {
            point,
            face_normal: self.normals[t as usize],
            distance: best_d2.sqrt(),
            triangle: t,
        })
    }
}

fn aabb_distance2(b: &Aabb3, p: Vec3) -> f32 {
    (p.clamp(b.min, b.max) - p).length_squared()
}

/// Closest point to `p` on triangle `abc` (Ericson 2005, §5.1.5).
pub fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc);
    if !denom.is_finite() {
        // Degenerate triangle: fall back to the nearest vertex.
        return [a, b, c]
            .into_iter()
            .min_by(|x, y| {
                (p - *x)
                    .length_squared()
                    .total_cmp(&(p - *y).length_squared())
            })
            .unwrap_or(a);
    }
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn occlusion_stops_at_the_panel() {
        let (points, faces) = cube();
        let bvh = TriangleBvh::new(&points, &faces);
        let r = Ray3::new(Vec3::Z * 3.0, Vec3::NEG_Z).unwrap();
        assert!(!bvh.occludes(&r, 2.0));
        assert!(bvh.occludes(&r, 2.1));
        assert!(!TriangleBvh::default().occludes(&r, 4.0));
    }

    fn cube() -> (Vec<Vec3>, Vec<[u32; 3]>) {
        // Unit cube [-1, 1]³ with outward winding.
        let p: Vec<Vec3> = (0..8)
            .map(|i| {
                Vec3::new(
                    if i & 1 == 0 { -1.0 } else { 1.0 },
                    if i & 2 == 0 { -1.0 } else { 1.0 },
                    if i & 4 == 0 { -1.0 } else { 1.0 },
                )
            })
            .collect();
        let quads = [
            [0, 2, 3, 1], // z = -1
            [4, 5, 7, 6], // z = +1
            [0, 1, 5, 4], // y = -1
            [2, 6, 7, 3], // y = +1
            [0, 4, 6, 2], // x = -1
            [1, 3, 7, 5], // x = +1
        ];
        let t = quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
            .collect();
        (p, t)
    }

    #[test]
    fn closest_point_regions() {
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
        let f = closest_point_on_triangle(Vec3::new(0.2, 0.2, 1.0), a, b, c);
        assert!((f - Vec3::new(0.2, 0.2, 0.0)).length() < 1e-6, "{f}");
        assert_eq!(
            closest_point_on_triangle(Vec3::new(-1.0, -1.0, 0.0), a, b, c),
            a
        );
        assert_eq!(
            closest_point_on_triangle(Vec3::new(2.0, -0.5, 0.0), a, b, c),
            b
        );
        let e = closest_point_on_triangle(Vec3::new(1.0, 1.0, 0.0), a, b, c);
        assert!((e - Vec3::new(0.5, 0.5, 0.0)).length() < 1e-6);
    }

    #[test]
    fn cube_faces_have_outward_normals_and_signs() {
        let (p, t) = cube();
        let bvh = TriangleBvh::new(&p, &t);
        let q = Vec3::new(0.2, 1.3, -0.1);
        let c = bvh.closest_point(q, 1.0).unwrap();
        assert!((c.point - Vec3::new(0.2, 1.0, -0.1)).length() < 1e-6);
        assert!((c.distance - 0.3).abs() < 1e-6);
        assert!(c.face_normal.dot(Vec3::Y) > 0.99);
        assert!(c.signed_distance(q) > 0.0);
        let inside = Vec3::new(0.1, 0.9, 0.0);
        let c = bvh.closest_point(inside, 1.0).unwrap();
        assert!(c.signed_distance(inside) < 0.0);
        assert!(c.push_direction(inside).dot(Vec3::Y) > 0.99);
        // Beyond the radius nothing is found.
        assert!(bvh.closest_point(Vec3::new(0.0, 5.0, 0.0), 1.0).is_none());
    }

    #[test]
    fn bvh_matches_brute_force() {
        // A sphere-ish fan of many triangles.
        let mesh_p: Vec<Vec3> = (0..400)
            .map(|i| {
                let a = i as f32 * 0.618_034 * std::f32::consts::TAU;
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / 400.0;
                let r = (1.0 - y * y).sqrt();
                Vec3::new(r * a.cos(), y, r * a.sin())
            })
            .collect();
        let tris: Vec<[u32; 3]> = (0..398).map(|i| [i, i + 1, i + 2]).collect();
        let bvh = TriangleBvh::new(&mesh_p, &tris);
        for k in 0..50 {
            let f = k as f32;
            let q = Vec3::new(
                (f * 0.37).sin() * 1.3,
                (f * 0.73).cos(),
                (f * 1.1).sin() * 0.9,
            );
            let brute = tris
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| mesh_p[i as usize]);
                    (q - closest_point_on_triangle(q, a, b, c)).length()
                })
                .fold(f32::INFINITY, f32::min);
            let got = bvh.closest_point(q, 10.0).unwrap().distance;
            assert!((got - brute).abs() < 1e-5, "{got} vs {brute}");
        }
    }

    #[test]
    fn single_triangle_query_matches_the_full_query() {
        let (p, t) = cube();
        let bvh = TriangleBvh::new(&p, &t);
        let q = Vec3::new(0.3, -1.2, 0.4);
        let full = bvh.closest_point(q, 1.0).unwrap();
        let one = bvh.closest_on_triangle(full.triangle, q).unwrap();
        assert_eq!(full, one);
        assert!(bvh.closest_on_triangle(99, q).is_none());
    }

    #[test]
    fn empty_bvh_finds_nothing() {
        let bvh = TriangleBvh::new(&[], &[]);
        assert!(bvh.is_empty());
        assert!(bvh.closest_point(Vec3::ZERO, 1.0).is_none());
    }
}
