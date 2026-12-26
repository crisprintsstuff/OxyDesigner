//! Dress a real exported body. Skipped unless `OXY_BODY` names one (`.glb`,
//! `.gltf` or `.obj`), because bodies are not kept in this repository; see
//! docs/TESTING_AND_VALIDATION.md.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use oxy_collision::TriangleBvh;
use oxy_doc::{PatternCommand, drape, sample};
use oxy_pattern::Avatar;

#[test]
fn starter_shirt_fits_a_real_body() {
    let Some(path) = std::env::var_os("OXY_BODY").map(PathBuf::from) else {
        eprintln!("skipped: set OXY_BODY to an exported body");
        return;
    };
    let p = oxy_io::import_avatar(&path).unwrap();
    assert!(p.landmarks.is_some(), "no body found in {path:?}");
    let body = TriangleBvh::new(&p.mesh.positions, &p.mesh.triangles);
    let mut doc = sample::t_shirt();
    doc.execute(&PatternCommand::FitAvatar(Some(Arc::new(Avatar {
        name: "body".into(),
        positions: p.mesh.positions.into(),
        triangles: p.mesh.triangles.into(),
        landmarks: p.landmarks,
    }))))
    .unwrap();
    let settings = drape::settings(doc.pattern());
    let mut d = drape::build(
        doc.pattern(),
        settings,
        Some(body.clone()),
        &BTreeMap::new(),
    );
    let mut stats = Default::default();
    for _ in 0..180 {
        stats = d.world.step(1.0 / 60.0);
        assert!(!stats.rolled_back);
    }
    assert!(stats.max_seam_gap < 0.003, "{}", stats.max_seam_gap);
    for p in d.world.positions() {
        let depth = body
            .closest_point(*p, 0.05)
            .map_or(0.0, |c| -c.signed_distance(*p));
        assert!(depth < 0.002, "{depth} m below the skin at {p}");
    }
}
