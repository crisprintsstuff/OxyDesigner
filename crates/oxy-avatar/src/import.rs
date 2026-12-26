//! Bring an imported body to OxyDesigner's conventions: metres, Y up,
//! standing on the floor and facing +Z.

use oxy_math::{Quat, Vec3};
use oxy_mesh::TriMesh;

use crate::Landmarks;
use crate::section::Welded;

/// What [`prepare`] changed, for the user.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corrections {
    /// Uniform scale applied, when the file was not in metres.
    pub scale: Option<f32>,
    /// The file had Z up.
    pub stood_up: bool,
    /// Turn about the vertical axis, degrees.
    pub turned_deg: i32,
    /// Moved onto the floor or back over the origin.
    pub moved: bool,
}

impl Corrections {
    /// Short notes such as `scaled ×0.01` for a status line; empty when the
    /// file already followed the conventions.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(s) = self.scale {
            out.push(format!("scaled ×{s}"));
        }
        if self.stood_up {
            out.push("stood up (Z was up)".into());
        }
        if self.turned_deg != 0 {
            out.push(format!(
                "turned {}° to face forwards",
                self.turned_deg.abs()
            ));
        }
        if self.moved {
            out.push("moved onto the origin".into());
        }
        out
    }
}

/// An imported body ready to dress.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub mesh: TriMesh,
    /// Joint positions, or `None` when the mesh is not shaped like a body.
    pub landmarks: Option<Landmarks>,
    /// Whether the landmarks come from the file's skeleton.
    pub from_skeleton: bool,
    pub corrections: Corrections,
}

/// Correct units, up axis, facing and position. `joints` are the file's named
/// skeleton joints in the same space as the mesh. Props only have their units
/// corrected.
pub fn prepare(mut mesh: TriMesh, mut joints: Vec<(String, Vec3)>) -> Prepared {
    let mut done = Corrections::default();
    let original = mesh.clone();
    let size = mesh.bounds().size();
    // However it faces, a standing body is no deeper than its height or span.
    if size.z > 1.3 * size.y {
        rotate(
            &mut mesh,
            &mut joints,
            Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        );
        done.stood_up = true;
    }
    if let Some(scale) = unit_scale(mesh.bounds().size().y) {
        mesh.scale_translate(scale, Vec3::ZERO);
        joints.iter_mut().for_each(|(_, p)| *p *= scale);
        done.scale = Some(scale);
    }
    let quarter = quarter_turns(&mesh, &joints);
    if quarter != 0 {
        let angle = quarter as f32 * std::f32::consts::FRAC_PI_2;
        rotate(&mut mesh, &mut joints, Quat::from_rotation_y(angle));
        done.turned_deg = quarter * 90;
    }
    let landmarks = find(&mesh, &joints);
    if landmarks.is_none() {
        return prop(original);
    }
    let mut out = Prepared {
        from_skeleton: landmarks.is_some_and(|l| l.1),
        landmarks: landmarks.map(|l| l.0),
        corrections: done,
        mesh,
    };
    // Stand on the floor over the origin, where mirrored placements expect it.
    if let Some(l) = &mut out.landmarks {
        let floor = out.mesh.bounds().min.y;
        let x = (l.shoulder[0].x + l.shoulder[1].x) / 2.0;
        let z = (l.hip[0].z + l.hip[1].z) / 2.0;
        let shift = Vec3::new(
            if x.abs() > 0.01 { -x } else { 0.0 },
            if floor.abs() > 0.01 { -floor } else { 0.0 },
            if z.abs() > 0.1 { -z } else { 0.0 },
        );
        if shift != Vec3::ZERO {
            out.mesh.scale_translate(1.0, shift);
            l.neck += shift;
            for pair in [
                &mut l.shoulder,
                &mut l.elbow,
                &mut l.wrist,
                &mut l.hip,
                &mut l.knee,
                &mut l.ankle,
            ] {
                pair.iter_mut().for_each(|p| *p += shift);
            }
            out.corrections.moved = true;
        }
    }
    out
}

fn prop(mut mesh: TriMesh) -> Prepared {
    // Which way is up is a guess for a prop, so judge its units by any side.
    let scale = unit_scale(mesh.bounds().size().max_element());
    if let Some(scale) = scale {
        mesh.scale_translate(scale, Vec3::ZERO);
    }
    Prepared {
        mesh,
        landmarks: None,
        from_skeleton: false,
        corrections: Corrections {
            scale,
            ..Corrections::default()
        },
    }
}

fn find(mesh: &TriMesh, joints: &[(String, Vec3)]) -> Option<(Landmarks, bool)> {
    let mesh = Welded::new(mesh);
    Landmarks::from_joints(joints, &mesh)
        .map(|l| (l, true))
        .or_else(|| Landmarks::measure_welded(&mesh).map(|l| (l, false)))
}

/// Scale to metres for a body `height` units tall, when metres would make it a
/// giant: centimetres, decimetres or millimetres.
fn unit_scale(height: f32) -> Option<f32> {
    if height <= 10.0 {
        return None;
    }
    [0.01, 0.1, 0.001]
        .into_iter()
        .find(|s| (0.5..=2.6).contains(&(height * s)))
        .or(Some(0.01))
}

fn rotate(mesh: &mut TriMesh, joints: &mut [(String, Vec3)], q: Quat) {
    mesh.positions.iter_mut().for_each(|p| *p = q * *p);
    mesh.normals.iter_mut().for_each(|n| *n = q * *n);
    joints.iter_mut().for_each(|(_, p)| *p = q * *p);
}

/// Quarter turns about +Y that make the body face +Z.
fn quarter_turns(mesh: &TriMesh, joints: &[(String, Vec3)]) -> i32 {
    // The skeleton names its sides: the left shoulder belongs on +X.
    let side = |s| {
        let named = |j: &&(String, Vec3)| crate::landmarks::is_shoulder(&j.0, s);
        joints.iter().find(named).map(|j| j.1)
    };
    let forward = if let (Some(l), Some(r)) = (side(0), side(1)) {
        (l - r).cross(Vec3::Y)
    } else {
        toes(mesh).unwrap_or(Vec3::Z)
    };
    if Vec3::new(forward.x, 0.0, forward.z).length() < 1e-4 {
        return 0;
    }
    // A rotation by +90° about Y takes +Z to +X.
    let from_z = forward.x.atan2(forward.z).to_degrees();
    match -(from_z / 90.0).round() as i32 {
        -2 => 2,
        n => n,
    }
}

/// Direction the feet point in, when it is clear: from the ankles to the
/// middle of the soles.
fn toes(mesh: &TriMesh) -> Option<Vec3> {
    let b = mesh.bounds();
    let h = b.size().y;
    let mesh = Welded::new(mesh);
    let middle = |f: f32| {
        let cut = mesh.sections(Vec3::Y * (b.min.y + f * h), Vec3::Y);
        let length: f32 = cut.iter().map(|s| s.length).sum();
        let sum: Vec3 = cut.iter().map(|s| s.centre * s.length).sum();
        (length > 0.0).then(|| sum / length)
    };
    let d = middle(0.01)? - middle(0.09)?;
    let d = Vec3::new(d.x, 0.0, d.z);
    (d.length() > 0.015 * h).then_some(d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn props_keep_their_attitude() {
        let mut bench = oxy_mesh::primitives::cuboid(Vec3::new(0.2, 0.25, 0.9));
        bench.scale_translate(1.0, Vec3::new(2.0, 1.0, 0.0));
        let p = prepare(bench.clone(), Vec::new());
        assert!(p.landmarks.is_none());
        assert_eq!(p.corrections, Corrections::default());
        assert_eq!(p.mesh.positions, bench.positions);
    }

    use super::*;
    use oxy_mesh::primitives;

    /// The placeholder with feet, so that it has a front.
    fn figure() -> TriMesh {
        let mut m = primitives::placeholder_figure();
        for x in [-0.09, 0.09] {
            let mut foot = primitives::cuboid(Vec3::new(0.04, 0.03, 0.11));
            foot.scale_translate(1.0, Vec3::new(x, 0.03, 0.09));
            m.append(&foot);
        }
        m
    }

    fn joints() -> Vec<(String, Vec3)> {
        let l = Landmarks::placeholder();
        [
            ("UpperArm", l.shoulder),
            ("LowerArm", l.elbow),
            ("Hand", l.wrist),
            ("UpperLeg", l.hip),
            ("LowerLeg", l.knee),
            ("Foot", l.ankle),
        ]
        .into_iter()
        .flat_map(|(n, [a, b])| [(format!("Left{n}"), a), (format!("Right{n}"), b)])
        .collect()
    }

    #[test]
    fn an_upright_body_in_metres_is_left_alone() {
        let p = prepare(figure(), joints());
        assert_eq!(p.corrections, Corrections::default());
        assert!(p.from_skeleton);
        assert_eq!(p.mesh.positions, figure().positions);
        let placeholder = prepare(primitives::placeholder_figure(), Vec::new());
        assert_eq!(placeholder.corrections, Corrections::default());
        assert!(!placeholder.from_skeleton && placeholder.landmarks.is_some());
    }

    #[test]
    fn units_up_axis_facing_and_floor_are_corrected() {
        for with_joints in [true, false] {
            for (turn, scale) in [(1, 100.0), (2, 10.0), (3, 1000.0), (0, 100.0)] {
                let mut mesh = figure();
                let mut j = joints();
                let q = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)
                    * Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
                rotate(&mut mesh, &mut j, q);
                let shift = Vec3::new(0.5, 0.2, -0.7) * scale;
                mesh.scale_translate(scale, shift);
                j.iter_mut().for_each(|(_, p)| *p = *p * scale + shift);
                let p = prepare(mesh, if with_joints { j } else { Vec::new() });
                let c = p.corrections;
                assert!(c.stood_up && c.moved, "{c:?}");
                assert!((c.scale.unwrap() * scale - 1.0).abs() < 1e-5, "{c:?}");
                assert_eq!((c.turned_deg / 90 + turn).rem_euclid(4), 0, "{c:?}");
                assert_eq!(p.from_skeleton, with_joints);
                for (a, b) in p.mesh.positions.iter().zip(&figure().positions) {
                    assert!(a.distance(*b) < 0.05, "{a} {b}");
                }
                let l = p.landmarks.unwrap();
                let want = Landmarks::placeholder();
                assert!(l.shoulder[0].distance(want.shoulder[0]) < 0.08);
            }
        }
    }

    #[test]
    fn props_keep_their_place() {
        let mut m = primitives::uv_sphere(0.5, 16, 8);
        m.scale_translate(1.0, Vec3::new(1.0, 3.0, 0.0));
        let p = prepare(m.clone(), Vec::new());
        assert_eq!(p.landmarks, None);
        assert_eq!(p.mesh.positions, m.positions);
    }
}
