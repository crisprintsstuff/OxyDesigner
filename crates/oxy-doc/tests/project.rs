#![allow(clippy::unwrap_used)] // test helpers may unwrap

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use oxy_doc::project::{self, FORMAT_VERSION, ProjectError};
use oxy_doc::{Document, PatternCommand as C};
use oxy_math::{Curve2, DVec2, Transform2};
use oxy_pattern::{EdgeShape, LineKind, Pattern, SeamSegment};
use proptest::prelude::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A small pattern exercising every entity type, built deterministically.
fn sample() -> Document {
    let mut doc = Document::default();
    doc.execute(&C::CreateRectangle {
        name: "Panel".into(),
        size: v(0.4, 0.3),
        transform: Transform2::IDENTITY,
    })
    .unwrap();
    doc.execute(&C::CreatePiece {
        name: "Curved".into(),
        points: vec![v(0.0, 0.0), v(0.4, 0.0), v(0.4, 0.3), v(0.0, 0.3)],
        shapes: vec![
            EdgeShape::Line,
            EdgeShape::Quad { c: v(0.45, 0.15) },
            EdgeShape::Cubic {
                c1: v(0.3, 0.4),
                c2: v(0.1, 0.4),
            },
            EdgeShape::Line,
        ],
        transform: Transform2 {
            rotation: 0.25,
            mirrored: true,
            translation: v(1.0, 0.0),
        },
    })
    .unwrap();
    let pieces: Vec<_> = doc.pattern().pieces().map(|(id, _)| id).collect();
    let e0 = doc.pattern().piece_edges(pieces[0]);
    let e1 = doc.pattern().piece_edges(pieces[1]);
    doc.execute(&C::AddNotches(vec![(e0[0], 0.5)])).unwrap();
    doc.execute(&C::SetSeamAllowance(vec![e0[0], e0[1]], Some(0.01)))
        .unwrap();
    doc.execute(&C::AddInternalLine(
        pieces[0],
        Curve2::line(v(0.1, 0.1), v(0.3, 0.2)),
        LineKind::Fold,
    ))
    .unwrap();
    doc.execute(&C::AddSeam {
        side_a: vec![SeamSegment::whole(e0[1])],
        side_b: vec![SeamSegment {
            edge: e1[3],
            u0: 1.0,
            u1: 0.0,
        }],
        reversed: true,
    })
    .unwrap();
    doc.execute(&C::SetGrainAngle(pieces[1], 0.785)).unwrap();
    doc
}

fn to_bytes(p: &Pattern) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    project::write_project(p, &mut buf).unwrap();
    buf.into_inner()
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

#[test]
fn roundtrip_preserves_pattern() {
    let doc = sample();
    let back = project::read_project(Cursor::new(to_bytes(doc.pattern()))).unwrap();
    assert_eq!(&back, doc.pattern());
}

#[test]
fn output_is_byte_for_byte_deterministic() {
    let doc = sample();
    assert_eq!(to_bytes(doc.pattern()), to_bytes(doc.pattern()));
}

#[test]
fn ids_continue_after_reload() {
    // A deleted piece's ID must not be handed out again after save/load.
    let mut doc = sample();
    let first = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::DeletePieces(vec![first])).unwrap();
    let mut reopened =
        Document::new(project::read_project(Cursor::new(to_bytes(doc.pattern()))).unwrap());
    reopened
        .execute(&C::CreateRectangle {
            name: "new".into(),
            size: v(0.1, 0.1),
            transform: Transform2::IDENTITY,
        })
        .unwrap();
    assert!(reopened.pattern().piece(first).is_none());
}

#[test]
fn placement_is_one_undo_step_and_survives_reload() {
    use oxy_math::glam::{DQuat, DVec3};
    let json = std::fs::read_to_string(golden_dir().join("pattern_v1_2.json")).unwrap();
    let original: Pattern = serde_json::from_str(&json).unwrap();
    assert_eq!(&original, sample().pattern());
    let mut doc = Document::new(original.clone());
    let rotation = DQuat::from_xyzw(0.5, 0.5, 0.5, 0.5);
    let changes: Vec<_> = original
        .pieces()
        .map(|(id, p)| {
            (
                id,
                p.arrangement.transformed(DVec3::ZERO, rotation, DVec3::Y),
            )
        })
        .collect();
    let mut invalid = changes.clone();
    invalid[1].1.orientation = DQuat::from_xyzw(0., 0., 0., 0.);
    assert!(doc.execute(&C::SetArrangements(invalid)).is_err());
    assert_eq!(doc.pattern(), &original);
    doc.execute(&C::SetArrangements(changes.clone())).unwrap();
    let saved = project::read_project(Cursor::new(to_bytes(doc.pattern()))).unwrap();
    for (id, a) in changes {
        assert_eq!(saved.piece(id).unwrap().arrangement, a);
    }
    doc.undo().unwrap();
    assert_eq!(doc.pattern(), &original);
    doc.redo().unwrap();
    assert_eq!(doc.pattern(), &saved);
    let a = saved.pieces().next().unwrap().1.arrangement;
    let golden = golden_dir().join("arrangement_v1_3.json");
    let output = serde_json::to_string_pretty(&a).unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());
}

/// Identity orientation keeps the 1.2 JSON layout byte-for-byte.
#[test]
fn pattern_json_matches_golden_file() {
    let bytes = to_bytes(sample().pattern());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut json = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("pattern.json").unwrap(), &mut json).unwrap();
    assert_eq!(
        json,
        std::fs::read_to_string(golden_dir().join("pattern_v1_2.json")).unwrap()
    );
}

/// Format 1.0 had no arrangement or fabric; its pattern.json still reads,
/// with the defaults a new piece gets.
#[test]
fn v1_0_pattern_json_reads_with_defaults() {
    let json = std::fs::read_to_string(golden_dir().join("pattern_v1_0.json")).unwrap();
    assert!(!json.contains("arrangement"));
    let pattern: oxy_pattern::Pattern = serde_json::from_str(&json).unwrap();
    assert_eq!(&pattern, sample().pattern());
}

/// Format 1.1 had no arrangement tilt; its pattern.json still reads, and
/// tilt stays out of the file while it is zero.
#[test]
fn v1_1_pattern_json_reads_and_matches_current_output() {
    let json = std::fs::read_to_string(golden_dir().join("pattern_v1_1.json")).unwrap();
    let pattern: oxy_pattern::Pattern = serde_json::from_str(&json).unwrap();
    assert_eq!(&pattern, sample().pattern());
    assert!(!json.contains("tilt"));
}

/// A project saved by format 1.0 keeps opening in later builds.
#[test]
fn opens_checked_in_v1_0_project() {
    // Never regenerated: it must stay a file written by format 1.0.
    let path = golden_dir().join("sample_v1_0.oxy");
    let doc = Document::open(&path).unwrap();
    assert_eq!(doc.pattern(), sample().pattern());
    assert_eq!(doc.title(), "sample_v1_0");
}

#[test]
fn save_is_atomic_and_tracks_dirty_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("shirt.oxy");
    let mut doc = sample();
    assert!(doc.is_dirty());
    doc.save_as(&path).unwrap();
    assert!(!doc.is_dirty());
    assert_eq!(doc.title(), "shirt");
    // No temporary file is left behind.
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("shirt.oxy")]);

    let p = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::RenamePiece(p, "x".into())).unwrap();
    assert!(doc.is_dirty());
    doc.undo();
    assert!(!doc.is_dirty(), "undoing back to the saved state is clean");
    doc.redo();
    assert!(doc.is_dirty());

    // After undo, a new edit discards the saved state from the redo branch.
    doc.save_as(&path).unwrap();
    doc.undo();
    doc.execute(&C::RenamePiece(p, "y".into())).unwrap();
    doc.undo();
    doc.redo();
    assert!(doc.is_dirty());
}

#[test]
fn drag_merging_into_saved_entry_marks_dirty() {
    let dir = tempfile::tempdir().unwrap();
    let mut doc = sample();
    let p = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::TranslatePieces(vec![p], v(0.01, 0.0)))
        .unwrap();
    doc.save_as(&dir.path().join("a.oxy")).unwrap();
    // Same drag continues after the save and merges into the saved entry.
    doc.execute(&C::TranslatePieces(vec![p], v(0.01, 0.0)))
        .unwrap();
    assert!(doc.is_dirty());
}

#[test]
fn rejects_non_projects_and_newer_versions() {
    let err = project::read_project(Cursor::new(b"hello".to_vec())).unwrap_err();
    assert!(matches!(err, ProjectError::NotAProject(_)), "{err}");

    let zip_with = |manifest: &str, pattern: &str| {
        let mut buf = Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("manifest.json", o).unwrap();
        z.write_all(manifest.as_bytes()).unwrap();
        z.start_file("pattern.json", o).unwrap();
        z.write_all(pattern.as_bytes()).unwrap();
        z.finish().unwrap();
        buf.into_inner()
    };
    let other = zip_with(r#"{"format":"something-else"}"#, "{}");
    assert!(matches!(
        project::read_project(Cursor::new(other)),
        Err(ProjectError::NotAProject(_))
    ));

    let newer = format!(
        r#"{{"format":"oxydesigner-project","format_version":{{"major":{},"minor":0}}}}"#,
        FORMAT_VERSION.major + 1
    );
    let err = project::read_project(Cursor::new(zip_with(&newer, "{}"))).unwrap_err();
    assert!(matches!(err, ProjectError::TooNew { .. }), "{err}");

    // A newer *minor* version with unknown extra fields still opens.
    let json = serde_json::to_string(sample().pattern()).unwrap();
    let minor =
        r#"{"format":"oxydesigner-project","format_version":{"major":1,"minor":8},"future":true}"#;
    assert!(project::read_project(Cursor::new(zip_with(minor, &json))).is_ok());

    for invalid in [
        serde_json::json!({"simulation":{"substeps":0}}),
        serde_json::json!({"avatar":{"name":"bad","positions":[[0,0,0]],"triangles":[[0,1,2]]}}),
        serde_json::json!({"pins":[{"piece":9999,"local":[0,0],"target":[0,0,0]}]}),
    ] {
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["scene"] = invalid;
        assert!(matches!(
            project::read_project(Cursor::new(zip_with(minor, &value.to_string()))),
            Err(ProjectError::Corrupt(_))
        ));
    }

    // Dangling references are refused, not loaded.
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["edges"]["items"]["1"]["a"] = serde_json::json!(9999);
    let bad = zip_with(minor, &value.to_string());
    assert!(matches!(
        project::read_project(Cursor::new(bad)),
        Err(ProjectError::Corrupt(_))
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    /// Damaged files never panic the loader: flip random bytes of a valid
    /// project (inside the compressed data, headers or JSON) and load.
    #[test]
    fn damaged_files_never_panic(flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..8)) {
        let mut bytes = to_bytes(sample().pattern());
        for (i, x) in flips {
            let n = bytes.len();
            bytes[i % n] ^= x.max(1);
        }
        let _ = project::read_project(Cursor::new(bytes));
    }

    /// Same for damaged *uncompressed JSON*, which survives the ZIP layer
    /// and reaches the deserialiser and validator.
    #[test]
    fn damaged_json_never_panics(flips in prop::collection::vec((any::<usize>(), any::<u8>()), 1..8)) {
        let mut json = serde_json::to_vec(sample().pattern()).unwrap();
        for (i, x) in flips {
            let n = json.len();
            json[i % n] = x;
        }
        let mut buf = Cursor::new(Vec::new());
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file("manifest.json", o).unwrap();
        z.write_all(br#"{"format":"oxydesigner-project","format_version":{"major":1,"minor":0}}"#).unwrap();
        z.start_file("pattern.json", o).unwrap();
        z.write_all(&json).unwrap();
        z.finish().unwrap();
        if let Ok(p) = project::read_project(Cursor::new(buf.into_inner())) {
            // Anything that loads must be safe to query.
            for (id, _) in p.pieces() {
                let _ = p.outline_polygon(id, 1e-3);
                let _ = p.piece_area(id);
            }
            let _ = oxy_pattern::lint::lint(&p);
        }
    }
}

#[test]
fn arrangement_tilt_survives_save_and_load() {
    let mut doc = sample();
    let p = doc.pattern().pieces().next().unwrap().0;
    let arrangement = oxy_pattern::Arrangement {
        tilt: 0.7,
        ..oxy_pattern::Arrangement::default()
    };
    doc.execute(&C::SetArrangement(p, arrangement)).unwrap();
    let bytes = to_bytes(doc.pattern());
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes.clone())).unwrap();
    let mut json = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("pattern.json").unwrap(), &mut json).unwrap();
    assert!(
        json.contains("\"tilt\": 0.7"),
        "tilt missing from pattern.json"
    );
    let back = project::read_project(Cursor::new(bytes)).unwrap();
    assert_eq!(back.piece(p).unwrap().arrangement.tilt, 0.7);
}

#[test]
fn authored_scene_is_undoable_and_in_recovery_copies() {
    use oxy_math::Vec3;
    use oxy_pattern::{Avatar, Pin, Simulation};
    let mut doc = sample();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.oxy");
    let recovery = dir.path().join("recovery.oxy");
    doc.save_as(&path).unwrap();
    let piece = doc.pattern().pieces().next().unwrap().0;
    let body = Avatar {
        name: "Test triangle".into(),
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y].into(),
        triangles: vec![[0, 1, 2]].into(),
        landmarks: None,
    };
    assert!(
        doc.execute(&C::SetAvatar(Some(body.into())))
            .unwrap()
            .scene_changed
    );
    assert!(doc.is_dirty());
    doc.undo().unwrap();
    assert!(!doc.is_dirty());
    assert!(doc.pattern().scene().avatar.is_none());
    doc.redo().unwrap();
    for substeps in [11, 12] {
        doc.execute(&C::SetSimulation(Simulation {
            substeps,
            gravity: false,
            ..Default::default()
        }))
        .unwrap();
    }
    doc.end_interaction();
    doc.undo().unwrap();
    assert_eq!(doc.pattern().scene().simulation, Simulation::default());
    doc.redo().unwrap();
    let pin = Pin {
        piece,
        local: v(0., 0.),
        target: Vec3::new(0.25, 1., 0.),
    };
    doc.execute(&C::SetPins(vec![pin])).unwrap();
    let scene = doc.pattern().scene().clone();
    let golden = golden_dir().join("scene_v1_4.json");
    let output = serde_json::to_string_pretty(&scene).unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());
    doc.save_copy(&recovery).unwrap();
    assert!(doc.is_dirty());
    assert_eq!(Document::open(&recovery).unwrap().pattern().scene(), &scene);
    doc.save_as(&path).unwrap();
    let mut reopened = Document::open(&path).unwrap();
    assert_eq!(reopened.pattern().scene(), &scene);
    let settings = oxy_doc::drape::settings(reopened.pattern());
    assert_eq!(settings.substeps, 12);
    assert_eq!(settings.gravity, Vec3::ZERO);
    let d = oxy_doc::drape::build(reopened.pattern(), settings, None, &Default::default());
    assert_eq!(d.world.pinned_count(), 1);
    assert!(
        (0..d.world.particle_count())
            .any(|i| d.world.is_pinned(i as u32) && d.world.positions()[i] == pin.target)
    );
    for action in [
        C::SetPins(vec![]),
        C::SetArrangement(
            piece,
            oxy_pattern::Arrangement {
                height: 1.5,
                ..Default::default()
            },
        ),
        C::DeletePieces(vec![piece]),
    ] {
        reopened.execute(&action).unwrap();
        assert!(reopened.pattern().scene().pins.is_empty());
        reopened.undo().unwrap();
        assert_eq!(reopened.pattern().scene(), &scene);
        assert!(!reopened.is_dirty());
    }
}

#[test]
fn fitting_cache_is_optional_and_bound_to_the_authored_scene() {
    use oxy_doc::{drape, snapshot::Snapshot};
    use oxy_math::Vec3;
    use oxy_pattern::{Avatar, Pin, Simulation};
    let mut doc = Document::default();
    doc.execute(&C::CreateRectangle {
        name: "Swatch".into(),
        size: v(0.04, 0.04),
        transform: Transform2::IDENTITY,
    })
    .unwrap();
    let piece = doc.pattern().pieces().next().unwrap().0;
    doc.execute(&C::SetAvatar(Some(
        Avatar {
            name: "Triangle".into(),
            positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y].into(),
            triangles: vec![[0, 1, 2]].into(),
            landmarks: None,
        }
        .into(),
    )))
    .unwrap();
    let build = |p: &Pattern| {
        let body = p
            .scene()
            .avatar
            .as_ref()
            .map(|a| oxy_collision::TriangleBvh::new(&a.positions, &a.triangles));
        drape::build(p, drape::settings(p), body, &Default::default())
    };
    let pin = Pin {
        piece,
        local: v(0., 0.),
        target: Vec3::Y,
    };
    doc.execute(&C::SetPins(vec![pin])).unwrap();
    let d = build(doc.pattern());
    let snap = Snapshot::capture(doc.pattern(), &d).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fitting.oxy");
    doc.save_fitting(&path, Some(&snap)).unwrap();
    let mut recovered = Document::recover(&path).unwrap();
    assert!(recovered.is_dirty() && recovered.path().is_none());
    assert_eq!(recovered.pattern(), doc.pattern());
    assert!(
        recovered
            .take_snapshot()
            .unwrap()
            .restore(doc.pattern(), &mut build(doc.pattern()))
    );
    assert!(recovered.take_snapshot().is_none());

    let mut archive = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
    let manifest = std::io::read_to_string(archive.by_name("manifest.json").unwrap()).unwrap();
    assert!(manifest.contains("sim/state.bin"));
    let mut raw = Vec::new();
    std::io::Read::read_to_end(&mut archive.by_name("sim/state.bin").unwrap(), &mut raw).unwrap();
    let golden = golden_dir().join("state_v1_5.bin");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &raw).unwrap();
    }
    assert_eq!(raw, std::fs::read(golden).unwrap());
    let mut nan = raw.clone();
    nan[20..24].copy_from_slice(&f32::NAN.to_le_bytes());
    let mut wrong_mesh = raw.clone();
    wrong_mesh[8] ^= 1;
    for bad in [None, Some(vec![0; 9]), Some(nan), Some(wrong_mesh)] {
        let mut buf = Cursor::new(Vec::new());
        let mut zip = zip::ZipWriter::new(&mut buf);
        for name in ["manifest.json", "pattern.json"] {
            zip.raw_copy_file(archive.by_name(name).unwrap()).unwrap();
        }
        if let Some(bytes) = bad {
            zip.start_file("sim/state.bin", zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(&bytes).unwrap();
        }
        zip.finish().unwrap();
        let (p, cache) = project::read_fitting(Cursor::new(buf.into_inner())).unwrap();
        assert_eq!(&p, doc.pattern());
        let mut fresh = build(&p);
        let initial = fresh.snapshot();
        assert!(!cache.unwrap().restore(&p, &mut fresh));
        assert_eq!(fresh.snapshot(), initial);
        assert_eq!(fresh.world.pinned_count(), 1);
    }
    for edit in [
        C::SetAvatar(None),
        C::SetSimulation(Simulation {
            gravity: false,
            ..Default::default()
        }),
        C::SetParticleDistance(piece, 0.01),
    ] {
        doc.execute(&edit).unwrap();
        let p = doc.pattern();
        assert!(!snap.restore(p, &mut build(p)));
        let mut bytes = Cursor::new(Vec::new());
        project::write_fitting(p, Some(&snap), &mut bytes).unwrap();
        let (loaded, cache) = project::read_fitting(Cursor::new(bytes.into_inner())).unwrap();
        assert_eq!(loaded.scene().pins, vec![pin]);
        assert!(cache.is_none());
        doc.undo().unwrap();
    }
}

#[test]
fn folds_are_saved_and_lines_from_before_1_6_open_flat() {
    let mut doc = Document::default();
    doc.execute(&C::CreateRectangle {
        name: "Cuff".into(),
        size: v(0.3, 0.1),
        transform: Transform2::IDENTITY,
    })
    .unwrap();
    let piece = doc.pattern().pieces().next().unwrap().0;
    let across = |y| Curve2::line(v(0.0, y), v(0.3, y));
    for (y, kind) in [(0.04, LineKind::Fold), (0.07, LineKind::Guide)] {
        doc.execute(&C::AddInternalLine(piece, across(y), kind))
            .unwrap();
    }
    let line = doc.pattern().lines().next().unwrap().0;
    // A flat line is written exactly as format 1.5 wrote it.
    assert!(
        !serde_json::to_string(doc.pattern())
            .unwrap()
            .contains("fold_angle")
    );
    doc.execute(&C::SetLineFold(line, LineKind::Fold, -2.5))
        .unwrap();

    let golden = golden_dir().join("lines_v1_6.json");
    let output = serde_json::to_string_pretty(doc.pattern()).unwrap();
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cuff.oxy");
    doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().pattern(), doc.pattern());

    let mut value: serde_json::Value = serde_json::from_str(&output).unwrap();
    let text = output.replace("-2.5", "-3.5");
    let bad: Pattern = serde_json::from_str(&text).unwrap();
    assert!(oxy_pattern::lint::validate_structure(&bad).is_err());
    strip_fold_angles(&mut value);
    let old: Pattern = serde_json::from_value(value).unwrap();
    assert!(old.lines().all(|(_, l)| l.fold_angle == 0.0));
}

fn strip_fold_angles(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            map.remove("fold_angle");
            map.values_mut().for_each(strip_fold_angles);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(strip_fold_angles),
        _ => {}
    }
}

#[test]
fn landmarks_are_saved_and_avatars_from_before_1_8_open_without_them() {
    use oxy_math::Vec3;
    use oxy_pattern::Avatar;
    let mut doc = Document::default();
    let avatar = Avatar {
        name: "Body".into(),
        positions: vec![Vec3::ZERO, Vec3::X, Vec3::Y].into(),
        triangles: vec![[0, 1, 2]].into(),
        landmarks: Some(oxy_avatar::Landmarks::placeholder()),
    };
    doc.execute(&C::SetAvatar(Some(avatar.clone().into())))
        .unwrap();
    let output = serde_json::to_string_pretty(doc.pattern()).unwrap();
    let golden = golden_dir().join("landmarks_v1_8.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("body.oxy");
    doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().pattern(), doc.pattern());

    // Without landmarks an avatar is written exactly as format 1.7 wrote it.
    let mut value: serde_json::Value = serde_json::from_str(&output).unwrap();
    value["scene"]["avatar"]
        .as_object_mut()
        .unwrap()
        .remove("landmarks")
        .unwrap();
    let old: Pattern = serde_json::from_value(value).unwrap();
    assert_eq!(old.scene().avatar.as_ref().unwrap().landmarks, None);
    assert!(!serde_json::to_string(&old).unwrap().contains("landmarks"));

    // Joints that make no body are refused instead of placing pieces wildly.
    let mut upside_down = avatar;
    if let Some(l) = &mut upside_down.landmarks {
        std::mem::swap(&mut l.hip, &mut l.ankle);
    }
    assert!(
        doc.execute(&C::SetAvatar(Some(upside_down.into())))
            .is_err()
    );
}

#[test]
fn ease_is_saved_and_seams_without_it_read_as_before_1_9() {
    let mut doc = Document::default();
    let mut edges = Vec::new();
    for (w, x) in [(0.4, 0.0), (0.42, 1.0)] {
        doc.execute(&C::CreateRectangle {
            name: "Panel".into(),
            size: v(w, 0.2),
            transform: Transform2::from_translation(v(x, 0.0)),
        })
        .unwrap();
        let id = doc.pattern().pieces().last().unwrap().0;
        edges.push(doc.pattern().piece_edges(id)[0]);
    }
    doc.execute(&C::AddSeam {
        side_a: vec![SeamSegment::whole(edges[0])],
        side_b: vec![SeamSegment::whole(edges[1])],
        reversed: false,
    })
    .unwrap();
    let plain = serde_json::to_string_pretty(doc.pattern()).unwrap();
    assert!(!plain.contains("ease"), "written as format 1.8 wrote it");

    let seam = doc.pattern().seams().next().unwrap().0;
    doc.execute(&C::SetSeamEase(seam, 0.02)).unwrap();
    doc.execute(&C::AddNotches(vec![(edges[0], 0.5), (edges[1], 0.4)]))
        .unwrap();
    let output = serde_json::to_string_pretty(doc.pattern()).unwrap();
    let golden = golden_dir().join("ease_v1_9.json");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &output).unwrap();
    }
    assert_eq!(output, std::fs::read_to_string(golden).unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ease.oxy");
    doc.save_as(&path).unwrap();
    assert_eq!(Document::open(&path).unwrap().pattern(), doc.pattern());
}
