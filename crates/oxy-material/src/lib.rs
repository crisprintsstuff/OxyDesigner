//! Fabric physical parameters and presets (`docs/SIMULATION.md` §4.4).
//!
//! A [`Fabric`] stores measurable quantities in physical units. The solver
//! turns them into XPBD compliances; see `oxy-sim`.
//!
//! The presets are authored by this project from published measurement
//! ranges for common fabrics (tensile, shear and bending rigidity studies in
//! the KES-F / FAST tradition, and areal weights from textile handbooks).
//! They are starting points, not measurements of any particular product,
//! and are tuned for the solver's default particle distance (20 mm).

use serde::{Deserialize, Serialize};

/// Physical description of a fabric.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fabric {
    /// Stable identifier stored in projects (`"cotton_jersey"`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Areal density, grams per square metre.
    pub density_gsm: f32,
    /// In-plane stretch stiffness across the grain (weft), N/m.
    pub stretch_weft: f32,
    /// In-plane stretch stiffness along the grain (warp), N/m.
    pub stretch_warp: f32,
    /// In-plane shear stiffness, N/m.
    pub shear: f32,
    /// Bending rigidity across the grain, micro-newton metres.
    pub bend_weft_unm: f32,
    /// Bending rigidity along the grain, micro-newton metres.
    pub bend_warp_unm: f32,
    /// Scale applied to stretch stiffness under compression (0–1). Low
    /// values let fabric buckle into wrinkles instead of compressing.
    pub buckling_ratio: f32,
    /// Coulomb friction coefficient against bodies.
    pub friction: f32,
    /// Collision thickness, millimetres.
    pub thickness_mm: f32,
    /// Display colour, sRGB 0–1.
    pub color: [f32; 3],
}

impl Fabric {
    /// Areal density in kg/m².
    pub fn density_kg_m2(&self) -> f32 {
        self.density_gsm * 1e-3
    }

    /// Mean bending rigidity in N·m along an edge whose rest direction makes
    /// `cos2 = cos²(angle to the warp)`.
    pub fn bend_nm(&self, cos2_warp: f32) -> f32 {
        let c = cos2_warp.clamp(0.0, 1.0);
        (self.bend_warp_unm * c + self.bend_weft_unm * (1.0 - c)) * 1e-6
    }

    /// Collision thickness in metres.
    pub fn thickness_m(&self) -> f32 {
        self.thickness_mm * 1e-3
    }

    /// Check every parameter is finite and in its valid range.
    pub fn validate(&self) -> Result<(), String> {
        let positive = [
            ("density", self.density_gsm),
            ("stretch_weft", self.stretch_weft),
            ("stretch_warp", self.stretch_warp),
            ("shear", self.shear),
            ("bend_weft", self.bend_weft_unm),
            ("bend_warp", self.bend_warp_unm),
            ("thickness", self.thickness_mm),
        ];
        for (name, v) in positive {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("{name} must be positive, got {v}"));
            }
        }
        if !(0.0..=1.0).contains(&self.buckling_ratio) {
            return Err(format!(
                "buckling ratio {} outside 0–1",
                self.buckling_ratio
            ));
        }
        if !(self.friction.is_finite() && self.friction >= 0.0) {
            return Err(format!("friction {} must be ≥ 0", self.friction));
        }
        Ok(())
    }
}

/// Id of the fabric used when a piece names none (or an unknown one).
pub const DEFAULT_FABRIC: &str = "cotton_jersey";

#[allow(clippy::too_many_arguments)]
fn fabric(
    id: &str,
    name: &str,
    density_gsm: f32,
    stretch: [f32; 2],
    shear: f32,
    bend: [f32; 2],
    buckling_ratio: f32,
    friction: f32,
    thickness_mm: f32,
    color: [f32; 3],
) -> Fabric {
    Fabric {
        id: id.into(),
        name: name.into(),
        density_gsm,
        stretch_weft: stretch[0],
        stretch_warp: stretch[1],
        shear,
        bend_weft_unm: bend[0],
        bend_warp_unm: bend[1],
        buckling_ratio,
        friction,
        thickness_mm,
        color,
    }
}

/// The built-in fabric library.
pub fn presets() -> Vec<Fabric> {
    vec![
        fabric(
            "cotton_jersey",
            "Cotton jersey",
            180.0,
            [60.0, 140.0],
            12.0,
            [3.0, 4.0],
            0.15,
            0.35,
            2.0,
            [0.80, 0.82, 0.86],
        ),
        fabric(
            "cotton_poplin",
            "Cotton poplin",
            120.0,
            [1200.0, 1800.0],
            25.0,
            [6.0, 9.0],
            0.08,
            0.30,
            1.5,
            [0.92, 0.90, 0.84],
        ),
        fabric(
            "denim",
            "Denim (12 oz)",
            400.0,
            [3500.0, 5000.0],
            60.0,
            [35.0, 55.0],
            0.05,
            0.45,
            2.5,
            [0.22, 0.32, 0.52],
        ),
        fabric(
            "silk_charmeuse",
            "Silk charmeuse",
            75.0,
            [500.0, 700.0],
            6.0,
            [0.8, 1.2],
            0.1,
            0.20,
            1.0,
            [0.78, 0.30, 0.36],
        ),
        fabric(
            "wool_suiting",
            "Wool suiting",
            250.0,
            [1000.0, 1500.0],
            30.0,
            [12.0, 16.0],
            0.08,
            0.40,
            2.0,
            [0.34, 0.36, 0.40],
        ),
        fabric(
            "chiffon",
            "Polyester chiffon",
            45.0,
            [250.0, 350.0],
            4.0,
            [0.3, 0.4],
            0.1,
            0.25,
            1.0,
            [0.90, 0.80, 0.62],
        ),
        fabric(
            "fleece",
            "Fleece",
            280.0,
            [90.0, 160.0],
            15.0,
            [10.0, 12.0],
            0.2,
            0.55,
            4.0,
            [0.42, 0.55, 0.40],
        ),
        fabric(
            "leather",
            "Leather (lightweight)",
            700.0,
            [6000.0, 7000.0],
            300.0,
            [120.0, 150.0],
            0.05,
            0.6,
            3.0,
            [0.40, 0.25, 0.16],
        ),
    ]
}

/// The preset with `id`, or the default fabric for an empty or unknown id.
pub fn preset_or_default(id: &str) -> Fabric {
    let all = presets();
    let pick = all
        .iter()
        .position(|f| f.id == id)
        .or_else(|| all.iter().position(|f| f.id == DEFAULT_FABRIC))
        .unwrap_or(0);
    all.into_iter()
        .nth(pick)
        .expect("the preset list is never empty")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_and_unique() {
        let all = presets();
        assert!(all.len() >= 6);
        for f in &all {
            f.validate().unwrap_or_else(|e| panic!("{}: {e}", f.id));
        }
        let mut ids: Vec<_> = all.iter().map(|f| f.id.as_str()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        assert!(all.iter().any(|f| f.id == DEFAULT_FABRIC));
    }

    #[test]
    fn heavier_fabrics_are_stiffer_where_expected() {
        let jersey = preset_or_default("cotton_jersey");
        let denim = preset_or_default("denim");
        assert!(denim.stretch_warp > 10.0 * jersey.stretch_warp);
        assert!(denim.bend_nm(1.0) > jersey.bend_nm(1.0));
        assert!(denim.density_kg_m2() > jersey.density_kg_m2());
    }

    #[test]
    fn unknown_ids_fall_back_to_the_default() {
        assert_eq!(preset_or_default("").id, DEFAULT_FABRIC);
        assert_eq!(preset_or_default("no-such-fabric").id, DEFAULT_FABRIC);
        assert_eq!(preset_or_default("denim").id, "denim");
    }

    #[test]
    fn bending_interpolates_by_direction() {
        let f = preset_or_default("denim");
        assert!((f.bend_nm(1.0) - 55e-6).abs() < 1e-9);
        assert!((f.bend_nm(0.0) - 35e-6).abs() < 1e-9);
    }

    #[test]
    fn validation_rejects_bad_values() {
        let mut f = preset_or_default("");
        f.density_gsm = 0.0;
        assert!(f.validate().is_err());
        let mut f = preset_or_default("");
        f.buckling_ratio = 2.0;
        assert!(f.validate().is_err());
    }
}
