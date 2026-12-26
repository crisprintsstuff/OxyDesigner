//! Placing pieces on a body, and moving a garment from one body to another
//! (`docs/SIMULATION.md` §7).

use oxy_avatar::{Anchor, Body, BodyPart, Landmarks};
use oxy_math::{DVec2, DVec3, glam::DQuat};
use oxy_mesh::{TriMesh, primitives};
use oxy_pattern::{Arrangement, Avatar, Pattern, PieceId};

/// Measure an avatar, or the placeholder figure for `None`. Returns `None` for
/// props and other meshes that are not shaped like a standing body.
pub fn body_of(avatar: Option<&Avatar>) -> Option<Body> {
    match avatar {
        Some(a) => {
            let mesh = TriMesh::from_positions(a.positions.to_vec(), a.triangles.to_vec()).ok()?;
            Body::new(&mesh, a.landmarks)
        }
        None => Body::new(
            &primitives::placeholder_figure(),
            Some(Landmarks::placeholder()),
        ),
    }
}

/// Room between the skin and a newly placed piece, and how far the piece's
/// top edge starts above the part's top, in metres.
fn clearance_and_rise(part: BodyPart) -> (f64, f64) {
    match part {
        // Above the shoulders, so the shoulder seams close over them.
        BodyPart::Torso => (0.045, 0.04),
        BodyPart::Waist => (0.03, 0.0),
        BodyPart::LeftArm | BodyPart::RightArm => (0.02, -0.0125),
        BodyPart::LeftForearm | BodyPart::RightForearm => (0.02, 0.0),
        _ => (0.03, 0.0),
    }
}

/// Smallest radius at which a panel of `width` wraps without overlapping
/// itself, with room for its closing seam.
fn wrap_radius(width: f64) -> f64 {
    1.15 * width / std::f64::consts::TAU
}

/// Hang a piece from the top of a body part. Sleeves and one-piece legs face
/// outwards, so they close under the arm and at the inseam. Other pieces stay
/// in front or behind, whichever they are nearer to.
pub fn place_on(pattern: &Pattern, piece: PieceId, body: &Body, part: BodyPart) -> Arrangement {
    let length = pattern.piece_bounds(piece).size().y as f32;
    hang(pattern, piece, part, &body.anchor(part, length))
}

/// Whether a piece still hangs where [`place_on`] put it. Its angle, distance
/// and shift around the part may differ. Cheap enough to call every frame.
pub fn hangs_from(pattern: &Pattern, piece: PieceId, body: &Body, part: BodyPart) -> bool {
    let Some(a) = pattern.piece(piece).map(|p| p.arrangement) else {
        return false;
    };
    let length = pattern.piece_bounds(piece).size().y as f32;
    let b = hang(pattern, piece, part, &body.axis(part, length));
    (a.height - b.height).abs() < 1e-4
        && a.axis.distance(b.axis) < 1e-4
        && (a.tilt - b.tilt).abs() < 1e-4
        && a.orientation.angle_between(b.orientation) < 1e-3
}

fn hang(pattern: &Pattern, piece: PieceId, part: BodyPart, anchor: &Anchor) -> Arrangement {
    let current = pattern
        .piece(piece)
        .map(|p| p.arrangement)
        .unwrap_or_default();
    let size = pattern.piece_bounds(piece).size();
    let (clearance, rise) = clearance_and_rise(part);
    let axis = Axis::of(anchor);
    let origin = axis.top + axis.down * (size.y / 2.0 - rise);
    let arm = matches!(
        part,
        BodyPart::LeftArm | BodyPart::RightArm | BodyPart::LeftForearm | BodyPart::RightForearm
    );
    let (tilt, orientation) = axis.attitude(axis.upright());
    let radius = (axis.radius + clearance).max(wrap_radius(size.x));
    let tube = part.side() != 0.0 && size.x > std::f64::consts::PI * radius;
    Arrangement {
        angle: if arm || tube {
            f64::from(part.side()) * std::f64::consts::FRAC_PI_2
        } else if current.angle.cos() >= 0.0 {
            0.0
        } else {
            std::f64::consts::PI
        },
        height: origin.y,
        radius,
        offset: 0.0,
        axis: DVec2::new(origin.x, origin.z),
        wrap: true,
        tilt,
        orientation,
    }
}

/// Arrangements that keep every piece where it was relative to its body part
/// when `from` is replaced by `to`: the same distance down the part and the
/// same clearance.
pub fn refit(pattern: &Pattern, from: &Body, to: &Body) -> Vec<(PieceId, Arrangement)> {
    pattern
        .pieces()
        .map(|(id, p)| {
            let size = pattern.piece_bounds(id).size();
            (id, refit_one(p.arrangement, size, from, to))
        })
        .collect()
}

fn refit_one(a: Arrangement, size: DVec2, from: &Body, to: &Body) -> Arrangement {
    let turn = a.orientation * DQuat::from_rotation_z(a.tilt);
    let origin = DVec3::new(a.axis.x, a.height, a.axis.y);
    let down = turn * DVec3::NEG_Y;
    let part = nearest_part(origin, down, size.y, from);
    let (old, new) = (
        from.anchor(part, size.y as f32),
        to.anchor(part, size.y as f32),
    );
    if old == new {
        // Exactly unchanged, so the piece keeps its pins and drape.
        return a;
    }
    let (old, new) = (Axis::of(&old), Axis::of(&new));

    let swing = DQuat::from_rotation_arc(old.down, new.down);
    let offset = origin - old.top;
    let along = offset.dot(old.down);
    let origin = new.top + new.down * along + swing * (offset - old.down * along);
    let (tilt, orientation) = new.attitude(swing * turn);
    let mut radius = (a.radius + new.radius - old.radius).max(new.radius + 0.005);
    if a.wrap {
        radius = radius.max(wrap_radius(size.x).min(a.radius));
    }
    Arrangement {
        height: origin.y,
        radius,
        axis: DVec2::new(origin.x, origin.z),
        tilt,
        orientation,
        ..a
    }
}

/// The body part a placed piece belongs to: the one whose axis is nearest in
/// position and direction, and starts nearest to the piece's top edge.
fn nearest_part(origin: DVec3, down: DVec3, height: f64, body: &Body) -> BodyPart {
    let cost = |part: BodyPart| {
        let axis = Axis::of(&body.axis(part, height as f32));
        let t = (origin - axis.top).dot(axis.down).clamp(0.0, axis.length);
        let away = (axis.top + axis.down * t).distance(origin);
        let top = (origin - down * (height / 2.0)).distance(axis.top);
        away + 0.5 * axis.down.angle_between(down) + 0.3 * top
    };
    BodyPart::ALL
        .into_iter()
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)))
        .unwrap_or(BodyPart::Torso)
}

/// An [`Anchor`] in the pattern's precision.
struct Axis {
    top: DVec3,
    down: DVec3,
    length: f64,
    radius: f64,
}

impl Axis {
    fn of(a: &Anchor) -> Self {
        Self {
            top: a.top.as_dvec3(),
            down: a.down.as_dvec3().normalize_or(DVec3::NEG_Y),
            length: f64::from(a.length),
            radius: f64::from(a.radius),
        }
    }

    /// Sideways lean of the axis, as [`Arrangement::tilt`] measures it.
    fn tilt(&self) -> f64 {
        let t = self.down.x.atan2(-self.down.y);
        if t.abs() < 1e-6 { 0.0 } else { t }
    }

    /// Rotation that takes an upright piece onto this axis without twisting
    /// it: the sideways lean, then the rest of the way front to back.
    fn upright(&self) -> DQuat {
        let lean = DQuat::from_rotation_z(self.tilt());
        DQuat::from_rotation_arc(lean * DVec3::NEG_Y, self.down) * lean
    }

    /// Split a rotation into the tilt of this axis and the remaining
    /// orientation, which is exactly the identity when nothing remains.
    fn attitude(&self, turn: DQuat) -> (f64, DQuat) {
        let tilt = self.tilt();
        let rest = (turn * DQuat::from_rotation_z(-tilt)).normalize();
        if rest.angle_between(DQuat::IDENTITY) < 1e-5 {
            (tilt, DQuat::IDENTITY)
        } else {
            (tilt, rest)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, PatternCommand, sample};
    use oxy_math::Vec3;
    use std::sync::Arc;

    fn placeholder() -> Body {
        body_of(None).unwrap()
    }

    /// The placeholder scaled and with its arms raised to a T-pose and turned
    /// a little forwards.
    fn other() -> Avatar {
        let l = Landmarks::placeholder();
        let mut mesh = primitives::placeholder_figure();
        let raise = |side: f32| {
            let s = l.shoulder[usize::from(side < 0.0)];
            let q = oxy_math::Quat::from_rotation_y(-side * 0.2)
                * oxy_math::Quat::from_rotation_z(side * 50f32.to_radians());
            move |p: Vec3| s + q * (p - s)
        };
        let is_arm = |p: Vec3| p.x.abs() > 0.18 && p.y < 1.5;
        for p in &mut mesh.positions {
            if is_arm(*p) {
                *p = raise(p.x.signum())(*p);
            }
        }
        let mut landmarks = l;
        for i in 0..2 {
            let f = raise(if i == 0 { 1.0 } else { -1.0 });
            landmarks.elbow[i] = f(l.elbow[i]);
            landmarks.wrist[i] = f(l.wrist[i]);
        }
        Avatar {
            name: "other".into(),
            positions: mesh.positions.into(),
            triangles: mesh.triangles.into(),
            landmarks: Some(landmarks),
        }
    }

    fn close(a: Arrangement, b: Arrangement, tolerance: f64) -> bool {
        [DVec2::ZERO, DVec2::new(0.1, 0.1), DVec2::new(-0.1, 0.05)]
            .iter()
            .all(|q| {
                DVec3::from_array(a.place(*q)).distance(DVec3::from_array(b.place(*q))) < tolerance
            })
    }

    #[test]
    fn placing_on_the_placeholder_matches_the_starter_shirt() {
        let doc = sample::t_shirt();
        let (p, body) = (doc.pattern(), placeholder());
        for (id, piece) in p.pieces() {
            let part = match piece.name.as_str() {
                "Left sleeve" => BodyPart::LeftArm,
                "Right sleeve" => BodyPart::RightArm,
                _ => BodyPart::Torso,
            };
            let placed = place_on(p, id, &body, part);
            assert!(
                close(placed, piece.arrangement, 0.006),
                "{}: {placed:?}",
                piece.name
            );
            let mut moved = p.clone();
            let mut rec = oxy_pattern::Recorder::new(&mut moved);
            oxy_pattern::ops::set_arrangement(&mut rec, id, placed).unwrap();
            rec.finish();
            for other in BodyPart::ALL {
                assert_eq!(hangs_from(&moved, id, &body, other), other == part);
            }
        }
    }

    #[test]
    fn one_piece_legs_open_at_the_inseam() {
        let mut doc = Document::default();
        for (name, width) in [("Whole leg", 0.55), ("Front panel", 0.25)] {
            doc.execute(&PatternCommand::CreateRectangle {
                name: name.into(),
                size: DVec2::new(width, 0.7),
                transform: oxy_math::Transform2::IDENTITY,
            })
            .unwrap();
        }
        let (p, body) = (doc.pattern(), placeholder());
        for (id, piece) in p.pieces() {
            let whole = piece.name == "Whole leg";
            for (part, side) in [(BodyPart::LeftLeg, 1.0), (BodyPart::RightLeg, -1.0)] {
                let a = place_on(p, id, &body, part);
                let want = if whole { [side, 0.0] } else { [0.0, 1.0] };
                let n = a.normal();
                assert!((n[0] - want[0]).abs() < 1e-3 && (n[2] - want[1]).abs() < 1e-3);
                // The side edges stay on this leg's half of the body.
                for x in [-0.275, 0.275] {
                    let edge = a.place(DVec2::new(x, 0.0));
                    assert!(!whole || edge[0] * side > 0.0, "{edge:?}");
                }
            }
        }
    }

    #[test]
    fn refitting_to_the_same_body_changes_nothing() {
        let doc = sample::t_shirt();
        let body = placeholder();
        for (id, a) in refit(doc.pattern(), &body, &body) {
            let before = doc.pattern().piece(id).unwrap().arrangement;
            assert!(close(a, before, 1e-6), "{a:?}");
            assert_eq!(a.orientation, before.orientation);
        }
    }

    #[test]
    fn sleeves_follow_the_arms_to_another_pose_and_back() {
        let doc = sample::t_shirt();
        let (from, to) = (placeholder(), body_of(Some(&other())).unwrap());
        let mut moved = doc.pattern().clone();
        let mut rec = oxy_pattern::Recorder::new(&mut moved);
        for (id, a) in refit(doc.pattern(), &from, &to) {
            oxy_pattern::ops::set_arrangement(&mut rec, id, a).unwrap();
        }
        rec.finish();
        for (id, piece) in moved.pieces() {
            let before = doc.pattern().piece(id).unwrap().arrangement;
            let a = piece.arrangement;
            if piece.name.contains("sleeve") {
                let side = usize::from(piece.name.starts_with("Right"));
                let l = to.landmarks();
                let (s, e) = (l.shoulder[side].as_dvec3(), l.elbow[side].as_dvec3());
                // The sleeve's axis is the raised arm.
                let centre = DVec3::new(a.axis.x, a.height, a.axis.y);
                let dir = (e - s).normalize();
                let off = centre - s;
                assert!((off - dir * off.dot(dir)).length() < 1e-3, "{a:?}");
                assert!((off.dot(dir) - 0.12).abs() < 1e-3, "{a:?}");
                assert!(DVec3::from_array(a.normal()).y > 0.9, "faces up: {a:?}");
            } else {
                assert!(close(a, before, 0.03), "{a:?}");
            }
        }
        for (id, a) in refit(&moved, &to, &from) {
            let before = doc.pattern().piece(id).unwrap().arrangement;
            assert!(close(a, before, 2e-3), "{a:?} {before:?}");
        }
    }

    #[test]
    fn fitting_an_avatar_is_one_undo_step() {
        let mut doc = sample::t_shirt();
        let before = doc.pattern().clone();
        doc.execute(&PatternCommand::FitAvatar(Some(Arc::new(other()))))
            .unwrap();
        let sleeve = |d: &Document| {
            d.pattern()
                .pieces()
                .find(|(_, p)| p.name == "Left sleeve")
                .unwrap()
                .1
                .arrangement
        };
        assert!(sleeve(&doc).tilt > 80f64.to_radians());
        let after = doc.pattern().clone();
        doc.undo().unwrap();
        assert_eq!(*doc.pattern(), before);
        doc.redo().unwrap();
        assert_eq!(*doc.pattern(), after);
        // A prop has no parts: the pieces stay.
        let prop = primitives::uv_sphere(0.3, 16, 8);
        doc.execute(&PatternCommand::FitAvatar(Some(Arc::new(Avatar {
            name: "ball".into(),
            positions: prop.positions.into(),
            triangles: prop.triangles.into(),
            landmarks: None,
        }))))
        .unwrap();
        assert_eq!(sleeve(&doc), {
            doc.undo().unwrap();
            sleeve(&doc)
        });
    }

    #[test]
    fn moving_a_joint_moves_only_the_pieces_on_that_part() {
        use oxy_avatar::Joint;
        let mut doc = sample::t_shirt();
        let body = other();
        let l = body.landmarks.unwrap();
        doc.execute(&PatternCommand::FitAvatar(Some(Arc::new(body))))
            .unwrap();
        let ids: Vec<_> = doc.pattern().pieces().map(|(id, _)| id).collect();
        let pin = |piece| oxy_pattern::Pin {
            piece,
            local: DVec2::ZERO,
            target: Vec3::Y,
        };
        doc.execute(&PatternCommand::SetPins(
            ids.iter().map(|id| pin(*id)).collect(),
        ))
        .unwrap();
        let moved = |doc: &Document, before: &Pattern| -> Vec<String> {
            doc.pattern()
                .pieces()
                .filter(|(id, p)| before.piece(*id).unwrap().arrangement != p.arrangement)
                .map(|(_, p)| p.name.clone())
                .collect()
        };
        for (joint, both, names) in [
            (Joint::LeftKnee, true, vec![]),
            (Joint::LeftElbow, false, vec!["Left sleeve"]),
            (Joint::RightElbow, true, vec!["Left sleeve", "Right sleeve"]),
        ] {
            let before = doc.pattern().clone();
            let to = l.get(joint) + Vec3::new(0.0, 0.03, 0.02);
            doc.execute(&PatternCommand::SetLandmarks(l.moved(joint, to, both)))
                .unwrap();
            assert_eq!(moved(&doc, &before), names, "{joint:?}");
            // Pieces that stay put keep their pins and share the body's mesh.
            assert_eq!(doc.pattern().scene().pins.len(), 4 - names.len());
            let mesh = |p: &Pattern| p.scene().avatar.clone().unwrap().positions.clone();
            assert!(Arc::ptr_eq(&mesh(doc.pattern()), &mesh(&before)));
            doc.undo().unwrap();
            assert_eq!(*doc.pattern(), before);
        }
    }

    #[test]
    fn joints_can_be_placed_on_an_unrecognised_mesh_but_not_the_placeholder() {
        let mut doc = sample::t_shirt();
        let l = Landmarks::placeholder();
        assert!(doc.execute(&PatternCommand::SetLandmarks(l)).is_err());
        let post = primitives::cuboid(Vec3::new(0.1, 0.9, 0.1));
        let guess = Landmarks::by_proportions(&post).unwrap();
        doc.execute(&PatternCommand::FitAvatar(Some(Arc::new(Avatar {
            name: "post".into(),
            positions: post.positions.into(),
            triangles: post.triangles.into(),
            landmarks: None,
        }))))
        .unwrap();
        let avatar = |d: &Document| d.pattern().scene().avatar.clone();
        assert!(body_of(avatar(&doc).as_deref()).is_none());
        doc.execute(&PatternCommand::SetLandmarks(guess)).unwrap();
        assert!(body_of(avatar(&doc).as_deref()).is_some());
        let before = doc.pattern().clone();
        let mut crossed = guess;
        crossed.hip.swap(0, 1);
        let err = doc.execute(&PatternCommand::SetLandmarks(crossed));
        assert!(err.unwrap_err().to_string().contains("cross"));
        assert_eq!(*doc.pattern(), before);
    }

    #[test]
    fn long_and_lower_body_pieces_find_their_part() {
        let body = placeholder();
        let l = Landmarks::placeholder();
        let on = |origin: Vec3, down: Vec3, h| {
            nearest_part(origin.as_dvec3(), down.normalize().as_dvec3(), h, &body)
        };
        let arm = l.wrist[1] - l.shoulder[1];
        assert_eq!(on(l.shoulder[1] + arm / 2.0, arm, 0.58), BodyPart::RightArm);
        assert_eq!(
            on(
                l.elbow[0] + arm * Vec3::new(-0.2, 0.2, 0.2),
                arm * Vec3::new(-1.0, 1.0, 1.0),
                0.2
            ),
            BodyPart::LeftForearm
        );
        assert_eq!(
            on(Vec3::new(0.09, 0.5, 0.0), Vec3::NEG_Y, 0.6),
            BodyPart::LeftLeg
        );
        let waist = body.anchor(BodyPart::Waist, 0.4).top.y;
        assert_eq!(
            on(Vec3::new(0.0, waist - 0.2, 0.0), Vec3::NEG_Y, 0.4),
            BodyPart::Waist
        );
        assert_eq!(on(Vec3::Y * 1.1, Vec3::NEG_Y, 0.75), BodyPart::Torso);
    }
}
