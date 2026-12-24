//! Panels placed already folded.
//!
//! A cuff or hem is pressed before it is sewn. Turning it up afterwards would
//! have to stretch its rim round the closed sleeve, so a freshly arranged
//! panel starts folded: the creases cut its mesh into flat regions, and each
//! region hinges rigidly on the one it hangs from.
//!
//! Only straight creases that split the panel can be placed this way. Curved
//! ones, and ones that end inside it, bend the cloth between them, which is
//! left to the solver.

use std::collections::HashMap;

use oxy_math::{DMat3, DVec2, DVec3};
use oxy_pattern::Pattern;
use oxy_pattern::mesh::PieceMesh;

/// A crease line: a point on it, its direction and its angle.
type Crease = (DVec2, DVec2, f64);

/// Rigid motion `x ↦ rot·x + shift`.
#[derive(Clone, Copy)]
struct Hinge {
    rot: DMat3,
    shift: DVec3,
}

impl Hinge {
    const NONE: Hinge = Hinge {
        rot: DMat3::IDENTITY,
        shift: DVec3::ZERO,
    };

    /// Rotation by `angle` about the line through `p` along unit `dir`.
    fn about(p: DVec2, dir: DVec2, angle: f64) -> Self {
        let rot = DMat3::from_axis_angle(dir.extend(0.0), angle);
        let p = p.extend(0.0);
        Self {
            rot,
            shift: p - rot * p,
        }
    }

    fn apply(self, x: DVec3) -> DVec3 {
        self.rot * x + self.shift
    }

    /// `other` first, then `self`.
    fn after(self, other: Self) -> Self {
        Self {
            rot: self.rot * other.rot,
            shift: self.apply(other.shift),
        }
    }
}

/// Mesh vertices of a piece folded along its creases, in rest space with +Z
/// towards the outside of the garment. The largest region stays put. `None`
/// if no crease can be placed folded.
pub(crate) fn folded(pattern: &Pattern, mesh: &PieceMesh) -> Option<Vec<DVec3>> {
    let mut creases: HashMap<(u32, u32), Crease> = HashMap::new();
    for (id, verts) in &mesh.lines {
        let angle = pattern.line(*id).map_or(0.0, |l| l.fold_angle);
        let at = |v: u32| mesh.positions[v as usize];
        let (Some(&first), Some(&last)) = (verts.first(), verts.last()) else {
            continue;
        };
        let (p, Some(dir)) = (at(first), (at(last) - at(first)).try_normalize()) else {
            continue;
        };
        if angle == 0.0 || verts.iter().any(|&v| dir.perp_dot(at(v) - p).abs() > 1e-6) {
            continue;
        }
        for w in verts.windows(2) {
            creases.insert((w[0].min(w[1]), w[0].max(w[1])), (p, dir, angle));
        }
    }
    if creases.is_empty() {
        return None;
    }

    // Triangle adjacency, split into ordinary edges and creases.
    let mut sides: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            sides.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let n = mesh.triangles.len();
    let mut flat: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut hinged: Vec<Vec<(usize, Crease)>> = vec![Vec::new(); n];
    for (edge, tris) in &sides {
        let &[a, b] = tris.as_slice() else { continue };
        if let Some(&c) = creases.get(edge) {
            hinged[a].push((b, c));
            hinged[b].push((a, c));
        } else {
            flat[a].push(b);
            flat[b].push(a);
        }
    }

    // Flat regions, and the largest one.
    let mut region = vec![usize::MAX; n];
    let mut members: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if region[start] != usize::MAX {
            continue;
        }
        let r = members.len();
        region[start] = r;
        let mut list = vec![start];
        let mut next = 0;
        while let Some(&t) = list.get(next) {
            next += 1;
            for &u in &flat[t] {
                if region[u] == usize::MAX {
                    region[u] = r;
                    list.push(u);
                }
            }
        }
        members.push(list);
    }
    if members.len() < 2 {
        return None;
    }
    let corners = |t: usize| mesh.triangles[t].map(|v| mesh.positions[v as usize]);
    let area = |r: &Vec<usize>| -> f64 {
        r.iter()
            .map(|&t| corners(t))
            .map(|[a, b, c]| (b - a).perp_dot(c - a).abs())
            .sum()
    };
    let base = (0..members.len()).max_by(|&a, &b| {
        area(&members[a])
            .total_cmp(&area(&members[b]))
            .then(b.cmp(&a))
    })?;

    // Walk outwards from the base, hinging each region on its neighbour.
    let mut placed: Vec<Option<Hinge>> = vec![None; members.len()];
    placed[base] = Some(Hinge::NONE);
    let mut queue = std::collections::VecDeque::from([base]);
    while let Some(r) = queue.pop_front() {
        let Some(parent) = placed[r] else { continue };
        for &t in &members[r] {
            for &(u, (p, dir, angle)) in &hinged[t] {
                let child = region[u];
                if placed[child].is_some() {
                    continue;
                }
                // Lift the child's side of the crease towards +Z.
                let [a, b, c] = corners(u);
                let left = dir.perp_dot((a + b + c) / 3.0 - p) > 0.0;
                let hinge = Hinge::about(p, dir, if left { angle } else { -angle });
                placed[child] = Some(parent.after(hinge));
                queue.push_back(child);
            }
        }
    }

    let mut out: Vec<DVec3> = mesh.positions.iter().map(|q| q.extend(0.0)).collect();
    for (t, r) in mesh.triangles.iter().zip(&region) {
        let Some(hinge) = placed[*r] else { continue };
        for &v in t {
            out[v as usize] = hinge.apply(mesh.positions[v as usize].extend(0.0));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, PatternCommand as C};
    use oxy_math::{Curve2, Transform2};
    use oxy_pattern::LineKind;
    use oxy_pattern::mesh::mesh_piece;

    fn strip(folds: &[(f64, f64)]) -> (Document, PieceMesh) {
        let mut doc = Document::default();
        doc.execute(&C::CreateRectangle {
            name: "strip".into(),
            size: DVec2::new(0.1, 0.4),
            transform: Transform2::IDENTITY,
        })
        .unwrap();
        let id = doc.pattern().pieces().next().unwrap().0;
        for &(y, deg) in folds {
            let curve = Curve2::line(DVec2::new(0.0, y), DVec2::new(0.1, y));
            doc.execute(&C::AddInternalLine(id, curve, LineKind::Fold))
                .unwrap();
            let line = doc.pattern().lines().last().unwrap().0;
            doc.execute(&C::SetLineFold(line, LineKind::Fold, f64::to_radians(deg)))
                .unwrap();
        }
        let mesh = mesh_piece(doc.pattern(), id).unwrap();
        (doc, mesh)
    }

    fn at(mesh: &PieceMesh, x: &[DVec3], y: f64) -> DVec3 {
        let i = mesh
            .positions
            .iter()
            .position(|q| q.distance(DVec2::new(0.0, y)) < 1e-9)
            .unwrap();
        x[i]
    }

    #[test]
    fn a_hem_turns_up_without_stretching() {
        let (doc, mesh) = strip(&[(0.1, 90.0)]);
        let x = folded(doc.pattern(), &mesh).unwrap();
        assert!(at(&mesh, &x, 0.0).distance(DVec3::new(0.0, 0.1, 0.1)) < 1e-9);
        assert!(at(&mesh, &x, 0.4).distance(DVec3::new(0.0, 0.4, 0.0)) < 1e-9);
        for t in &mesh.triangles {
            for k in 0..3 {
                let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
                let rest = mesh.positions[a].distance(mesh.positions[b]);
                assert!((x[a].distance(x[b]) - rest).abs() < 1e-9);
            }
        }
    }

    /// Opposite folds make a step: the far part ends up parallel to the base.
    #[test]
    fn folds_chain_outwards_from_the_largest_part() {
        let (doc, mesh) = strip(&[(0.1, -90.0), (0.15, 90.0)]);
        let x = folded(doc.pattern(), &mesh).unwrap();
        assert!(at(&mesh, &x, 0.1).distance(DVec3::new(0.0, 0.15, 0.05)) < 1e-9);
        assert!(at(&mesh, &x, 0.0).distance(DVec3::new(0.0, 0.05, 0.05)) < 1e-9);
    }

    #[test]
    fn flat_lines_and_uncreased_panels_stay_flat() {
        for folds in [&[][..], &[(0.1, 0.0)]] {
            let (doc, mesh) = strip(folds);
            assert!(folded(doc.pattern(), &mesh).is_none());
        }
    }
}
