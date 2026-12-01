//! Procedural primitive meshes (placeholders, test scenes, collision proxies).

use crate::TriMesh;
use oxy_math::Vec3;
use std::f32::consts::{PI, TAU};

/// UV sphere centred at the origin. `segments` ≥ 3 around, `rings` ≥ 2 pole to pole.
pub fn uv_sphere(radius: f32, segments: u32, rings: u32) -> TriMesh {
    let (segments, rings) = (segments.max(3), rings.max(2));
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for r in 0..=rings {
        let phi = PI * r as f32 / rings as f32;
        for s in 0..=segments {
            let theta = TAU * s as f32 / segments as f32;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), -phi.sin() * theta.sin());
            positions.push(n * radius);
            normals.push(n);
        }
    }
    let row = segments + 1;
    let mut triangles = Vec::new();
    for r in 0..rings {
        for s in 0..segments {
            let (a, b) = (r * row + s, (r + 1) * row + s);
            if r != 0 {
                triangles.push([a, b, a + 1]);
            }
            if r != rings - 1 {
                triangles.push([a + 1, b, b + 1]);
            }
        }
    }
    TriMesh {
        positions,
        normals,
        triangles,
    }
}

/// Axis-aligned box with flat-shaded faces, centred at the origin.
pub fn cuboid(half_extents: Vec3) -> TriMesh {
    let mut mesh = TriMesh::default();
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    for (i, &n_axis) in axes.iter().enumerate() {
        for sign in [1.0f32, -1.0] {
            let n = n_axis * sign;
            let u = axes[(i + 1) % 3] * sign;
            let v = n.cross(u);
            let c = n * half_extents;
            let (hu, hv) = (u * half_extents, v * half_extents);
            let base = mesh.positions.len() as u32;
            for p in [c - hu - hv, c + hu - hv, c + hu + hv, c - hu + hv] {
                mesh.positions.push(p);
                mesh.normals.push(n);
            }
            mesh.triangles.push([base, base + 1, base + 2]);
            mesh.triangles.push([base, base + 2, base + 3]);
        }
    }
    mesh
}

/// A simple stand-in figure (stacked spheres and boxes, ~1.7 m tall, feet
/// at y = 0) shown before the user loads an avatar. Original placeholder
/// geometry; not a body model.
pub fn placeholder_figure() -> TriMesh {
    let mut fig = TriMesh::default();
    let mut add = |mut m: TriMesh, at: Vec3| {
        m.scale_translate(1.0, at);
        fig.append(&m);
    };
    add(uv_sphere(0.11, 32, 16), Vec3::new(0.0, 1.58, 0.0)); // head
    add(
        cuboid(Vec3::new(0.17, 0.27, 0.10)),
        Vec3::new(0.0, 1.17, 0.0),
    ); // torso
    // Parts touch instead of overlapping: buried faces of overlapping boxes
    // would push cloth into the body.
    add(
        cuboid(Vec3::new(0.16, 0.075, 0.10)),
        Vec3::new(0.0, 0.825, 0.0),
    ); // hips
    for x in [-0.09f32, 0.09] {
        add(
            cuboid(Vec3::new(0.06, 0.375, 0.06)),
            Vec3::new(x, 0.375, 0.0),
        ); // legs
    }
    // Arms in an A-pose, 40° out from the sides, hanging from the shoulders.
    for side in [-1.0f32, 1.0] {
        let tilt = side * 40f32.to_radians();
        let rot = oxy_math::Quat::from_rotation_z(tilt);
        let shoulder = Vec3::new(side * 0.225, 1.41, 0.0);
        let mut arm = cuboid(Vec3::new(0.04, 0.30, 0.04));
        for (p, n) in arm.positions.iter_mut().zip(&mut arm.normals) {
            *p = shoulder + rot * (*p - Vec3::new(0.0, 0.30, 0.0));
            *n = rot * *n;
        }
        fig.append(&arm);
    }
    fig
}

#[cfg(test)]
mod tests {
    use super::*;

    /// For a closed mesh with outward normals, the divergence theorem gives
    /// a positive signed volume.
    fn signed_volume(m: &TriMesh) -> f32 {
        m.triangles
            .iter()
            .map(|&[a, b, c]| {
                let (a, b, c) = (
                    m.positions[a as usize],
                    m.positions[b as usize],
                    m.positions[c as usize],
                );
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    #[test]
    fn sphere_is_outward_and_close_to_analytic_volume() {
        let v = signed_volume(&uv_sphere(1.0, 64, 32));
        let exact = 4.0 / 3.0 * PI;
        assert!(v > 0.0);
        assert!((v - exact).abs() / exact < 0.01, "{v}");
    }

    #[test]
    fn cuboid_volume_and_winding() {
        let v = signed_volume(&cuboid(Vec3::new(1.0, 2.0, 3.0)));
        assert!((v - 48.0).abs() < 1e-4, "{v}");
    }

    #[test]
    fn figure_stands_on_ground() {
        let b = placeholder_figure().bounds();
        assert!(b.min.y.abs() < 1e-4);
        assert!((1.6..1.8).contains(&b.max.y));
    }
}
