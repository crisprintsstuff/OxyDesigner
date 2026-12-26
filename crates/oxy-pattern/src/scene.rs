//! Authored fitting data. Solver state lives outside the pattern.
use crate::{Pattern, PieceId};
use oxy_avatar::Landmarks;
use oxy_math::{DVec2, Vec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Imported collision surface, including import transforms, in world metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Avatar {
    /// Display name only. Never opened as a path.
    pub name: String,
    /// Shared, so versions that differ only in their landmarks are cheap.
    pub positions: Arc<Vec<Vec3>>,
    pub triangles: Arc<Vec<[u32; 3]>>,
    /// Joint positions from the file's skeleton, measured at import or placed
    /// by hand. Format 1.8. Without them the mesh is measured again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landmarks: Option<Landmarks>,
}

impl Avatar {
    /// Whether two avatars have the same surface, whatever their landmarks.
    pub fn same_surface(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.positions, &other.positions) || self.positions == other.positions)
            && (Arc::ptr_eq(&self.triangles, &other.triangles) || self.triangles == other.triangles)
    }
}

/// Attachment in piece-local rest metres with a fixed world target in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub piece: PieceId,
    pub local: DVec2,
    pub target: Vec3,
}

/// User-editable solver parameters. Speed is m/s and damping is per second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Simulation {
    pub substeps: u32,
    pub sewing_speed: f32,
    pub damping: f32,
    pub gravity: bool,
    pub floor: bool,
    pub self_collision: bool,
}

impl Default for Simulation {
    fn default() -> Self {
        Self {
            substeps: 10,
            sewing_speed: 0.6,
            damping: 0.8,
            gravity: true,
            floor: true,
            self_collision: true,
        }
    }
}

/// Persistent fitting state. An absent avatar selects the placeholder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub avatar: Option<Arc<Avatar>>,
    pub simulation: Simulation,
    pub pins: Vec<Pin>,
}

impl Scene {
    pub(crate) fn is_default(&self) -> bool {
        self == &Self::default()
    }

    /// Validate references and ranges before constructing render or solver buffers.
    pub fn validate(&self, pattern: &Pattern) -> Result<(), String> {
        self.validate_controls(pattern)?;
        if let Some(a) = &self.avatar
            && (a.triangles.is_empty()
                || a.positions.iter().any(|v| !v.is_finite())
                || a.triangles
                    .iter()
                    .flatten()
                    .any(|&i| i as usize >= a.positions.len()))
        {
            return Err("invalid avatar geometry".into());
        }
        if let Some(a) = &self.avatar
            && let Some(Err(why)) = a.landmarks.map(|l| l.check())
        {
            return Err(format!("invalid avatar landmarks: {why}"));
        }
        Ok(())
    }

    /// Check settings and attachments without scanning an unchanged avatar.
    pub fn validate_controls(&self, pattern: &Pattern) -> Result<(), String> {
        let s = self.simulation;
        if !(4..=30).contains(&s.substeps)
            || !(0.05..=3.).contains(&s.sewing_speed)
            || !(0.0..=5.).contains(&s.damping)
        {
            return Err("invalid simulation settings".into());
        }
        if self.pins.iter().any(|p| {
            pattern.piece(p.piece).is_none() || !p.local.is_finite() || !p.target.is_finite()
        }) {
            return Err("invalid pin position or missing piece".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_pin_owner_and_non_finite_positions_are_invalid() {
        let p = Pattern::new();
        let mut scene = Scene::default();
        scene.pins.push(Pin {
            piece: PieceId(42),
            local: DVec2::ZERO,
            target: Vec3::ZERO,
        });
        assert!(scene.validate(&p).is_err());
        scene.pins.clear();
        scene.avatar = Some(Arc::new(Avatar {
            name: String::new(),
            positions: vec![Vec3::NAN, Vec3::X, Vec3::Y].into(),
            triangles: vec![[0, 1, 2]].into(),
            landmarks: None,
        }));
        assert!(scene.validate(&p).is_err());
    }
}
