//! Cloth–cloth (self) collision: vertex–triangle proximity (`docs/SIMULATION.md` §8.2).
//!
//! Broad phase: a uniform spatial hash over triangle bounds (Teschner et al.,
//! *Optimized Spatial Hashing for Collision Detection of Deformable Objects*,
//! VMV 2003), stored as a sorted list of `(cell, triangle)` keys so the result
//! does not depend on hash-map iteration order. Narrow phase: for each
//! particle, the closest point on nearby triangles. A pair is kept when the
//! particle is within reach of the triangle; the side it must stay on is the
//! side it was on at the start of the substep, so cloth that is not crossed
//! never crosses (Bridson, Fedkiw, Anderson 2002 use the same principle).
//!
//! Not yet: edge–edge contacts, continuous (swept) tests, and intersection
//! recovery for cloth that is already tangled.

use std::collections::HashMap;

use oxy_collision::closest_point_on_triangle;
use oxy_math::Vec3;

/// A particle near a triangle, and the side of it the particle stays on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SelfPair {
    pub particle: u32,
    pub triangle: u32,
    /// +1 or −1: which side of the triangle's winding the particle is on.
    pub side: f32,
}

fn cell_of(p: Vec3, inv_cell: f32) -> [i32; 3] {
    [
        (p.x * inv_cell).floor() as i32,
        (p.y * inv_cell).floor() as i32,
        (p.z * inv_cell).floor() as i32,
    ]
}

fn key([x, y, z]: [i32; 3]) -> u64 {
    // 21 bits per axis: ±1M cells, far beyond any garment.
    let f = |v: i32| (v as i64 + (1 << 20)) as u64 & 0x1F_FFFF;
    (f(x) << 42) | (f(y) << 21) | f(z)
}

/// Barycentric coordinates of `q` (in the plane of `abc`).
pub(crate) fn barycentric(q: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (v0, v1, v2) = (b - a, c - a, q - a);
    let (d00, d01, d11) = (v0.dot(v0), v0.dot(v1), v1.dot(v1));
    let (d20, d21) = (v2.dot(v0), v2.dot(v1));
    let den = d00 * d11 - d01 * d01;
    if den.abs() < 1e-20 {
        return [1.0, 0.0, 0.0];
    }
    let v = (d11 * d20 - d01 * d21) / den;
    let w = (d00 * d21 - d01 * d20) / den;
    [1.0 - v - w, v, w]
}

/// Particles within `depth` hops of each particle over `edges` (mesh edges
/// and seam links), sorted, the particle itself included. Contacts between a
/// particle and triangles touching its neighbourhood are not real collisions:
/// they are the cloth's own folds next to the particle, or the other piece
/// right across a seam, and pushing them apart would fight the seam.
///
/// `edges` carry their rest length. A neighbour is within `depth` edges, or
/// within `near` metres along the cloth however fine the mesh is.
pub(crate) fn neighbourhoods(
    n: usize,
    edges: &[(u32, u32, f32)],
    depth: usize,
    near: f32,
) -> Vec<Vec<u32>> {
    let mut adj: Vec<Vec<(u32, f32)>> = vec![Vec::new(); n];
    for &(a, b, len) in edges {
        if a != b && (a as usize) < n && (b as usize) < n {
            adj[a as usize].push((b, len));
            adj[b as usize].push((a, len));
        }
    }
    for list in &mut adj {
        list.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        list.dedup_by_key(|e| e.0);
    }
    (0..n as u32)
        .map(|start| {
            // (particle, shortest known distance)
            let mut ring = vec![(start, 0.0f32)];
            let mut frontier = ring.clone();
            let mut hops = 0;
            while !frontier.is_empty() {
                hops += 1;
                let mut next = Vec::new();
                for &(v, dv) in &frontier {
                    for &(w, len) in &adj[v as usize] {
                        let d = dv + len;
                        if hops > depth && d > near {
                            continue;
                        }
                        match ring.iter_mut().find(|r| r.0 == w) {
                            Some(r) if r.1 <= d => continue,
                            Some(r) => r.1 = d,
                            None => ring.push((w, d)),
                        }
                        next.push((w, d));
                    }
                }
                frontier = next;
            }
            let mut ring: Vec<u32> = ring.into_iter().map(|r| r.0).collect();
            ring.sort_unstable();
            ring
        })
        .collect()
}

/// Find particle–triangle pairs within `reach`.
///
/// `x` decides proximity; `x_side` (the substep's start positions) decides
/// the side. Triangles with a vertex in the particle's neighbourhood
/// ([`neighbourhoods`]) are skipped. `active[i] == false` particles (frozen or
/// pinned) are not tested but their triangles still collide.
pub(crate) fn find_pairs(
    x: &[Vec3],
    x_side: &[Vec3],
    tris: &[[u32; 3]],
    active: &[bool],
    rings: &[Vec<u32>],
    reach: f32,
) -> Vec<SelfPair> {
    if tris.is_empty() || reach <= 0.0 {
        return Vec::new();
    }
    // Hash particles (one entry each) in cells of twice the reach; each
    // triangle then looks up the cells its padded bounds cover. That keeps
    // the sorted list short (one key per particle) and the lookups few.
    let cell = (2.0 * reach).max(1e-4);
    let inv = 1.0 / cell;
    let mut entries: Vec<(u64, u32)> = x
        .iter()
        .enumerate()
        .filter(|(i, _)| active.get(*i).copied().unwrap_or(false))
        .map(|(i, p)| (key(cell_of(*p, inv)), i as u32))
        .collect();
    entries.sort_unstable();
    // Cell -> range of `entries`, for O(1) lookups.
    let mut ranges: HashMap<u64, (usize, usize)> = HashMap::with_capacity(entries.len());
    let mut i = 0;
    while i < entries.len() {
        let k = entries[i].0;
        let mut j = i + 1;
        while j < entries.len() && entries[j].0 == k {
            j += 1;
        }
        ranges.insert(k, (i, j));
        i = j;
    }

    let mut out = Vec::new();
    for (ti, t) in tris.iter().enumerate() {
        let [a, b, c] = t.map(|i| x[i as usize]);
        let lo = cell_of(a.min(b).min(c) - Vec3::splat(reach), inv);
        let hi = cell_of(a.max(b).max(c) + Vec3::splat(reach), inv);
        // Guard against degenerate, exploded triangles flooding the lookups.
        let span =
            (hi[0] - lo[0] + 1) as i64 * (hi[1] - lo[1] + 1) as i64 * (hi[2] - lo[2] + 1) as i64;
        if span > 4096 {
            continue;
        }
        let [sa, sb, sc] = t.map(|i| x_side[i as usize]);
        let side_normal = (sb - sa).cross(sc - sa);
        for cx in lo[0]..=hi[0] {
            for cy in lo[1]..=hi[1] {
                for cz in lo[2]..=hi[2] {
                    let Some(&(from, to)) = ranges.get(&key([cx, cy, cz])) else {
                        continue;
                    };
                    for &(_, pu) in &entries[from..to] {
                        let p = pu as usize;
                        let ring = &rings[p];
                        if t.iter().any(|v| ring.binary_search(v).is_ok()) {
                            continue;
                        }
                        let q = closest_point_on_triangle(x[p], a, b, c);
                        if (x[p] - q).length() > reach {
                            continue;
                        }
                        // Side from the start of the substep.
                        let sq = closest_point_on_triangle(x_side[p], sa, sb, sc);
                        let s = (x_side[p] - sq).dot(side_normal);
                        out.push(SelfPair {
                            particle: pu,
                            triangle: ti as u32,
                            side: if s >= 0.0 { 1.0 } else { -1.0 },
                        });
                    }
                }
            }
        }
    }
    // Deterministic, particle-major order (Gauss–Seidel results depend on it).
    out.sort_unstable_by_key(|p| (p.particle, p.triangle));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn barycentric_of_vertices_and_centre() {
        let (a, b, c) = (Vec3::ZERO, Vec3::X, Vec3::Y);
        let w = barycentric(Vec3::new(1.0 / 3.0, 1.0 / 3.0, 0.0), a, b, c);
        assert!(w.iter().all(|v| (v - 1.0 / 3.0).abs() < 1e-6), "{w:?}");
        assert_eq!(barycentric(b, a, b, c).map(|v| v.round()), [0.0, 1.0, 0.0]);
    }

    #[test]
    fn finds_a_particle_above_a_triangle_with_its_side() {
        // A 5 cm triangle, about the size of a cloth triangle.
        let x = vec![
            Vec3::ZERO,
            Vec3::X * 0.05,
            Vec3::Y * 0.05,
            Vec3::new(0.01, 0.01, 0.003), // just above (+z, the winding's front)
            Vec3::new(0.01, 0.01, -0.003), // just below
            Vec3::new(0.01, 0.01, 0.5),   // far away
        ];
        let tris = [[0, 1, 2]];
        let active = vec![true; x.len()];
        let rings = neighbourhoods(x.len(), &[(0, 1, 1.0), (1, 2, 1.0), (2, 0, 1.0)], 2, 0.0);
        let pairs = find_pairs(&x, &x, &tris, &active, &rings, 0.01);
        assert_eq!(pairs.len(), 2);
        assert_eq!(
            pairs[0],
            SelfPair {
                particle: 3,
                triangle: 0,
                side: 1.0
            }
        );
        assert_eq!(
            pairs[1],
            SelfPair {
                particle: 4,
                triangle: 0,
                side: -1.0
            }
        );
    }

    #[test]
    fn own_triangles_seam_partners_and_inactive_particles_are_skipped() {
        let x = vec![
            Vec3::ZERO,
            Vec3::X * 0.05,
            Vec3::Y * 0.05,
            Vec3::new(0.01, 0.01, 0.002),
            Vec3::new(0.02, 0.01, 0.002),
        ];
        let tris = [[0, 1, 2]];
        let mut active = vec![true; x.len()];
        active[4] = false;
        // Particle 3 is sewn to vertex 0.
        let rings = neighbourhoods(
            x.len(),
            &[(0, 1, 1.0), (1, 2, 1.0), (2, 0, 1.0), (0, 3, 1.0)],
            2,
            0.0,
        );
        let pairs = find_pairs(&x, &x, &tris, &active, &rings, 0.01);
        assert!(pairs.is_empty(), "{pairs:?}");
    }

    #[test]
    fn neighbourhoods_follow_edges_and_seams_to_the_given_depth() {
        // A chain 0-1-2-3-4, with 4 sewn to 5.
        let edges = [
            (0, 1, 1.0),
            (1, 2, 1.0),
            (2, 3, 1.0),
            (3, 4, 1.0),
            (4, 5, 0.0),
        ];
        let rings = neighbourhoods(6, &edges, 2, 0.0);
        assert_eq!(rings[0], vec![0, 1, 2]);
        assert_eq!(rings[3], vec![1, 2, 3, 4, 5]);
        assert_eq!(rings[5], vec![3, 4, 5]);
        // Further along a fine mesh: up to three units, seams cost nothing.
        let rings = neighbourhoods(6, &edges, 2, 3.0);
        assert_eq!(rings[0], vec![0, 1, 2, 3]);
        assert_eq!(rings[5], vec![1, 2, 3, 4, 5]);
    }
}
