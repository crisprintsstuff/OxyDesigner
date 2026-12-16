//! Phase 1 starter-shirt checks. Run the worker synchronously so UI scheduling
//! cannot insert extra simulation steps between a pin, an edit and a rebuild.

use std::io::Cursor;

use super::*;
use oxy_doc::{PatternCommand, project, sample};
use oxy_math::DVec2;
use oxy_mesh::primitives;
use oxy_render::{ViewTarget, wgpu};

fn job() -> Work {
    Work {
        revision: 0,
        rebuild: None,
        settings: SimSettings::default(),
        steps: 0,
        drag: None,
        pins: None,
    }
}

pub(super) fn build(pattern: &Pattern, changed: Option<BTreeSet<PieceId>>) -> Work {
    let body = primitives::placeholder_figure();
    Work {
        rebuild: Some(Rebuild {
            snapshot: None,
            pattern: pattern.clone(),
            body: Some(TriangleBvh::new(&body.positions, &body.triangles)),
            reset_all: changed.is_none(),
            dirty_pieces: changed.unwrap_or_default(),
        }),
        ..job()
    }
}

fn authored_pin(d: &Drape, i: u32) -> Pin {
    let (panel, vertex) = d.locate(i).unwrap();
    let piece = &d.pieces[panel];
    Pin {
        piece: piece.piece,
        local: piece.mesh.positions[vertex as usize],
        target: d.world.positions()[i as usize],
    }
}

fn report(stage: &str, d: &Drape, result: &Completed) {
    assert_eq!(result.message, None);
    assert_eq!(d.pieces.len(), 4);
    assert_eq!(d.skipped_seams, 0);
    let frame = &result.frame;
    assert!(frame.seam_links > 0);
    assert!(frame.positions.iter().all(|p| p.is_finite()));
    eprintln!(
        "{stage}: {} particles, {} links, {} pins",
        frame.particle_count(),
        frame.seam_links,
        frame.pinned_count()
    );
}

fn particle(d: &Drape, piece: PieceId, local: DVec2) -> u32 {
    let panel = d.pieces.iter().find(|p| p.piece == piece).unwrap();
    let (index, _) = panel
        .mesh
        .positions
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(local)
                .total_cmp(&b.distance_squared(local))
        })
        .unwrap();
    d.world.patches()[panel.patch].first_particle + index as u32
}

#[test]
fn shirt_sleeve_edit_and_reload() {
    let mut doc = sample::t_shirt();
    let named = |name| {
        doc.pattern()
            .pieces()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0
    };
    let sleeve = named("Left sleeve");
    let front = named("Front");
    let hem = doc.pattern().piece(sleeve).unwrap().outline[0].edge;
    let end = doc.pattern().edge(hem).unwrap().b;
    let width = doc.pattern().edge_length(hem).unwrap();
    assert_eq!(doc.pattern().seams().count(), 8);

    let mut state = None;
    let mut start = build(doc.pattern(), None);
    start.steps = 12;
    let first = simulate(&mut state, start);
    let d = state.as_ref().unwrap();
    report("initial", d, &first);
    let pins = vec![
        authored_pin(d, particle(d, sleeve, DVec2::ZERO)),
        authored_pin(d, particle(d, front, DVec2::ZERO)),
    ];
    doc.execute(&PatternCommand::SetPins(pins.clone())).unwrap();
    let pinned = simulate(
        &mut state,
        Work {
            pins: Some(pins),
            ..job()
        },
    );
    report("pinned", state.as_ref().unwrap(), &pinned);
    assert_eq!(pinned.frame.pinned_count(), 2);
    let before = state.as_ref().unwrap().snapshot();
    let front_motion = state.as_ref().unwrap().piece_velocities(0).to_vec();

    let change = doc
        .execute(&PatternCommand::MoveVertices(
            vec![end],
            DVec2::new(0.020, 0.0),
        ))
        .unwrap();
    assert_eq!(change.pieces, BTreeSet::from([sleeve]));
    assert!((doc.pattern().edge_length(hem).unwrap() - width - 0.020).abs() < 1e-9);
    let edited = simulate(&mut state, build(doc.pattern(), Some(change.pieces)));
    let d = state.as_ref().unwrap();
    report("edited", d, &edited);
    let after = d.snapshot();
    assert_eq!(d.piece_velocities(0), front_motion);
    for (id, positions) in &before {
        if *id != sleeve {
            assert_eq!(&after[id], positions, "unaffected panel {id:?}");
        }
    }
    assert!(d.world.is_pinned(particle(d, front, DVec2::ZERO)));

    let mut bytes = Cursor::new(Vec::new());
    project::write_project(doc.pattern(), &mut bytes).unwrap();
    bytes.set_position(0);
    let loaded = project::read_project(bytes).unwrap();
    assert!(loaded.seams().eq(doc.pattern().seams()));
    assert!(loaded.pieces().eq(doc.pattern().pieces()));
    assert!(loaded.edges().eq(doc.pattern().edges()));
    // JSON parsing can round a coordinate by one ULP (0.18 + 0.02).
    for (id, v) in doc.pattern().vertices() {
        let restored = loaded.vertex(id).unwrap();
        assert_eq!(restored.piece, v.piece);
        assert_eq!(restored.kind, v.kind);
        assert!(restored.pos.distance(v.pos) < 1e-12);
    }
    let mut fresh = None;
    let reopened = simulate(&mut fresh, build(&loaded, None));
    assert_eq!(reopened.frame.pinned_count(), 2);
    assert_eq!(edited.frame.pinned, reopened.frame.pinned);
    report("reopened", fresh.as_ref().unwrap(), &reopened);
    assert_eq!(
        edited.frame.particle_count(),
        reopened.frame.particle_count()
    );
    assert_eq!(edited.frame.seam_links, reopened.frame.seam_links);
    assert_ne!(after[&sleeve], fresh.as_ref().unwrap().snapshot()[&sleeve]);
}

#[test]
fn fitting_survives_cuff_edit_spacing_undo_redo_and_restart() {
    let mut doc = sample::t_shirt();
    let (sleeve, panel) = doc
        .pattern()
        .pieces()
        .find(|(_, p)| p.name == "Left sleeve")
        .unwrap();
    let hem = panel.outline[0].edge;
    let end = doc.pattern().edge(hem).unwrap().b;
    let mut state = None;
    let mut work = build(doc.pattern(), None);
    work.steps = 60;
    simulate(&mut state, work);
    let d = state.as_ref().unwrap();
    let pin = authored_pin(
        d,
        particle(d, sleeve, doc.pattern().point_on_edge(hem, 0.5).unwrap()),
    );
    doc.execute(&PatternCommand::SetPins(vec![pin])).unwrap();
    doc.execute(&PatternCommand::MoveVertices(
        vec![end],
        DVec2::new(0.020, 0.),
    ))
    .unwrap();
    simulate(&mut state, build(doc.pattern(), Some([sleeve].into())));
    doc.execute(&PatternCommand::SetParticleDistance(sleeve, 0.014))
        .unwrap();
    let mut remesh = |doc: &oxy_doc::Document| {
        simulate(&mut state, build(doc.pattern(), Some([sleeve].into())));
    };
    remesh(&doc);
    doc.undo().unwrap();
    remesh(&doc);
    doc.redo().unwrap();
    remesh(&doc);
    let d = state.as_ref().unwrap();
    let snapshot = Snapshot::capture(doc.pattern(), d).unwrap();
    let mut bytes = Cursor::new(Vec::new());
    project::write_fitting(doc.pattern(), Some(&snapshot), &mut bytes).unwrap();
    bytes.set_position(0);
    let (pattern, snapshot) = project::read_fitting(bytes).unwrap();
    assert_eq!(&pattern, doc.pattern());
    let mut job = build(&pattern, None);
    job.rebuild.as_mut().unwrap().snapshot = snapshot;
    let mut fresh = None;
    let result = simulate(&mut fresh, job);
    assert_eq!(result.message.as_deref(), Some("Restored saved fitting"));
    assert_eq!(result.frame.pinned_count(), 1);
    let restored = &fresh.as_ref().unwrap().world;
    assert_eq!(restored.positions(), d.world.positions());
    assert_eq!(restored.velocities(), d.world.velocities());
    assert_eq!(restored.time(), d.world.time());
    assert_eq!(restored.sewn_for(), d.world.sewn_for());
    assert!(
        restored
            .seam_state()
            .map(|(_, r)| r)
            .eq(d.world.seam_state().map(|(_, r)| r))
    );
    let mut a = d.world.clone();
    let mut b = restored.clone();
    let before = a.step(1. / 60.);
    let after = b.step(1. / 60.);
    assert!(!before.rolled_back && !after.rolled_back);
    assert_eq!(a.positions(), b.positions());
    assert_eq!(a.velocities(), b.velocities());
}

#[test]
#[ignore = "manual timing run with a wgpu adapter"]
fn shirt_viewport_timing() {
    let doc = sample::t_shirt();
    let mut state = None;
    let mut start = build(doc.pattern(), None);
    start.steps = 120;
    let initial = simulate(&mut state, start);
    report("warmup", state.as_ref().unwrap(), &initial);

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    eprintln!("adapter: {}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let target = ViewTarget::new(&device, 800, 600);
    let mut viewport = Viewport3d::new(&device);
    viewport.add_mesh(
        &device,
        &primitives::placeholder_figure(),
        [0.6, 0.6, 0.6, 1.0],
    );
    let mut garment = Garment::default();
    assert_eq!(
        garment.apply_result(initial, &mut viewport, &device, &queue),
        None
    );
    let mut camera = OrbitCamera::default();
    camera.frame(viewport.bounds());
    let render = |viewport: &mut Viewport3d| {
        let mut encoder = device.create_command_encoder(&Default::default());
        viewport.render(&queue, &mut encoder, &target, &camera);
        queue.submit([encoder.finish()]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    };
    render(&mut viewport);
    let mut step = std::time::Duration::ZERO;
    let mut frame = std::time::Duration::ZERO;
    const N: u32 = 30;
    for _ in 0..N {
        let t = Instant::now();
        let next = simulate(&mut state, Work { steps: 1, ..job() });
        step += t.elapsed();
        let t = Instant::now();
        assert_eq!(
            garment.apply_result(next, &mut viewport, &device, &queue),
            None
        );
        render(&mut viewport);
        frame += t.elapsed();
    }
    eprintln!(
        "mean worker step incl. snapshot: {:?}, mean 3D upload + render: {:?}",
        step / N,
        frame / N
    );
}

#[test]
fn panel_hits_follow_mesh_ids_and_reject_stale_or_blocked_clicks() {
    let doc = sample::t_shirt();
    let result = simulate(&mut None, build(doc.pattern(), None));
    let mut garment = Garment {
        frame: Some(result.frame),
        frame_revision: Some(result.revision),
        export: result.topology.unwrap(),
        ..Garment::default()
    };
    // Pick the centroid of a sleeve triangle from just outside its surface.
    // Both sleeves use the same local coordinates but have distinct IDs.
    for name in ["Left sleeve", "Right sleeve"] {
        let id = doc
            .pattern()
            .pieces()
            .find(|(_, p)| p.name == name)
            .unwrap()
            .0;
        let mesh = garment.export.iter().find(|m| m.name == name).unwrap();
        let [a, b, c] = mesh.triangles[0].map(|i| mesh.positions[i as usize]);
        let [u, v, w] = mesh.triangles[0].map(|i| mesh.uvs[i as usize]);
        let normal = (b - a).cross(c - a).normalize();
        let ray = Ray3::new((a + b + c) / 3.0 + normal * 0.001, -normal).unwrap();
        let (piece, triangle, local) = garment.panel_hit(&ray).unwrap();
        assert_eq!((piece, triangle), (id, 0));
        assert!(local.distance((u + v + w) / 3.0) < 1e-5);
    }

    // Approach from behind so the second panel, not the first, wins.
    let ray = Ray3::new(Vec3::new(0.0, 1.2, -2.0), Vec3::Z).unwrap();
    let (piece, _, _) = garment.panel_hit(&ray).unwrap();
    assert_eq!(doc.pattern().piece(piece).unwrap().name, "Back");
    garment.body = Some(TriangleBvh::new(
        &[
            Vec3::new(-1., 0., -1.),
            Vec3::new(1., 0., -1.),
            Vec3::new(0., 2., -1.),
        ],
        &[[0, 1, 2]],
    ));
    assert!(garment.panel_hit(&ray).is_none());
    garment.body = None;
    garment.tool = Tool3d::Pin;
    assert!(!garment.can_select());
    garment.tool = Tool3d::Grab;
    garment.visible = false;
    assert!(!garment.can_select());
    garment.visible = true;
    garment.running = true;
    assert!(garment.can_select());
    garment.invalidate();
    assert!(!garment.can_select());
    assert!(garment.panel_hit(&ray).is_none());
}

#[test]
fn isolation_keeps_the_shirt_and_pins_intact() {
    let doc = sample::t_shirt();
    let mut state = None;
    let initial = simulate(&mut state, build(doc.pattern(), None));
    let d = state.as_ref().unwrap();
    let front = d.pieces[0].piece;
    let sleeve = d.pieces[2].piece;
    let a = particle(d, front, DVec2::ZERO);
    let b = particle(d, sleeve, DVec2::ZERO);
    let pins = Some(vec![authored_pin(d, a), authored_pin(d, b)]);
    let pinned = simulate(&mut state, Work { pins, ..job() });
    let mut g = Garment {
        frame: Some(pinned.frame),
        frame_revision: Some(0),
        dirty: false,
        export: initial.topology.unwrap(),
        ..Garment::default()
    };
    let ray = Ray3::new(Vec3::new(0., 1.2, 2.), Vec3::NEG_Z).unwrap();
    assert_eq!(g.panel_hit(&ray).unwrap().0, front);
    let stats = |g: &Garment| {
        let f = g.drape().unwrap();
        (
            f.particle_count(),
            f.seam_links,
            f.pinned.clone(),
            g.export_pieces().unwrap().len(),
        )
    };
    let before = stats(&g);
    assert_eq!(before.2.len(), 2);
    g.toggle_isolation(&[sleeve]);
    assert!(g.panel_hit(&ray).is_none());
    assert!(!g.visible_ranges().flatten().any(|i| i == a as usize));
    assert!(g.visible_ranges().flatten().any(|i| i == b as usize));
    assert!(g.selected_bounds(&[front]).is_empty());
    assert!(!g.selected_bounds(&[sleeve]).is_empty());
    assert_eq!(stats(&g), before);
    g.toggle_isolation(&[]);
    assert_eq!(g.panel_hit(&ray).unwrap().0, front);
    assert_eq!(stats(&g), before);
    assert!(!g.is_rebuilding());
    eprintln!("particles, links, pins, exported panels before and after: {before:?}");
}

#[test]
fn paused_drag_respects_isolation_and_escape() {
    use egui::{Event, PointerButton, RawInput};
    use oxy_doc::SelItem;
    let mut doc = sample::t_shirt();
    let original = doc.pattern().clone();
    let result = simulate(&mut None, build(&original, None));
    let front = result.frame.pieces[0];
    let sleeve = result.frame.pieces[2];
    let mut g = Garment {
        frame: Some(result.frame),
        frame_revision: Some(0),
        dirty: false,
        export: result.topology.unwrap(),
        tool: Tool3d::Move,
        ..Default::default()
    };
    g.toggle_isolation(&[sleeve]);
    doc.selection.set([front, sleeve].map(SelItem::Piece));
    let camera = OrbitCamera {
        target: g.selected_bounds(&[sleeve]).center(),
        yaw: 0.,
        pitch: 0.,
        ..Default::default()
    };
    let ctx = egui::Context::default();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
    let start = rect.center() + egui::vec2(50., 0.);
    let end = start + egui::vec2(40., 0.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    let mut frame = |events, doc: &mut oxy_doc::Document| {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(rect),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.allocate_rect(rect, egui::Sense::click_and_drag());
                g.placement_input(&response, &camera, rect, doc).unwrap();
            },
        );
        output.textures_delta.clear();
        g.placement.is_some()
    };
    frame(vec![], &mut doc);
    for cancel in [true, false] {
        frame(
            vec![Event::PointerMoved(start), button(start, true)],
            &mut doc,
        );
        assert!(frame(vec![Event::PointerMoved(end)], &mut doc));
        assert_eq!(doc.pattern(), &original);
        if cancel {
            assert!(!frame(
                vec![Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default()
                }],
                &mut doc
            ));
        }
        assert!(!frame(vec![button(end, false)], &mut doc));
        assert_eq!(doc.pattern() == &original, cancel);
    }
    assert_eq!(doc.pattern().piece(front), original.piece(front));
    assert_ne!(doc.pattern().piece(sleeve), original.piece(sleeve));
    doc.undo().unwrap();
    assert_eq!(doc.pattern(), &original);
}

#[test]
fn seam_inspection_tracks_the_drape_and_isolation() {
    let doc = sample::t_shirt();
    let p = doc.pattern();
    let (id, armhole) = p.seams().find(|(_, s)| s.side_a.len() == 2).unwrap();
    let cap = armhole.side_b[0];
    let sleeve = p.edge(cap.edge).unwrap().piece;
    let mut state = None;
    let result = simulate(&mut state, build(p, None));
    let mut g = Garment {
        frame: Some(result.frame),
        frame_revision: Some(0),
        dirty: false,
        export: result.topology.unwrap(),
        ..Default::default()
    };
    let counts = |g: &Garment| {
        let f = g.drape().unwrap();
        (f.particle_count(), f.seam_links, f.pinned_count())
    };
    let before = counts(&g);
    let camera = OrbitCamera::default();
    let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.));
    let cap_point = |g: &Garment| {
        let f = g.drape().unwrap();
        let points = &f.boundaries[&cap.edge];
        let index = points[points.len() / 2].1 as usize;
        project(
            camera.view_projection(rect.aspect_ratio()),
            rect,
            f.positions[index],
        )
        .unwrap()
    };
    let path = |g: &Garment| {
        g.edge_path(
            p,
            camera.view_projection(rect.aspect_ratio()),
            rect,
            cap.edge,
        )
    };
    assert!(!path(&g).is_empty());
    let pos = cap_point(&g);
    let expected = Some(seams::SeamHit {
        seam: id,
        segment: cap,
    });
    assert_eq!(g.seam_at(p, &camera, rect, pos), expected);
    let now = Instant::now();
    for _ in 0..1000 {
        std::hint::black_box(g.seam_at(p, &camera, rect, pos));
    }
    eprintln!(
        "{} µs per CPU seam pick (1000 calls)",
        now.elapsed().as_secs_f64() * 1000.
    );
    g.toggle_isolation(&[p.edge(armhole.side_a[0].edge).unwrap().piece]);
    assert_ne!(g.seam_at(p, &camera, rect, pos), expected);
    assert!(path(&g).is_empty());
    g.toggle_isolation(&[]);
    g.toggle_isolation(&[sleeve]);
    assert_eq!(g.seam_at(p, &camera, rect, pos), expected);
    assert_eq!(counts(&g), before);
    eprintln!("particles, seam links, pins before and after inspection: {before:?}");
    g.frame = Some(simulate(&mut state, Work { steps: 12, ..job() }).frame);
    let moved = cap_point(&g);
    assert_ne!(moved, pos);
    assert_eq!(g.seam_at(p, &camera, rect, moved), expected);
    g.invalidate();
    assert_eq!(g.seam_at(p, &camera, rect, moved), None);
    assert!(path(&g).is_empty());
    assert!(!doc.history().can_undo());
}

#[test]
#[ignore = "manual fit comparison"]
fn remesh_metrics() {
    let mut doc = sample::t_shirt();
    let sleeve = doc
        .pattern()
        .pieces()
        .find(|(_, p)| p.name == "Left sleeve")
        .unwrap()
        .0;
    let hem = doc.pattern().piece(sleeve).unwrap().outline[0].edge;
    let end = doc.pattern().edge(hem).unwrap().b;
    let mut state = None;
    let mut start = build(doc.pattern(), None);
    start.steps = 180;
    simulate(&mut state, start);
    let change = doc
        .execute(&PatternCommand::MoveVertices(
            vec![end],
            DVec2::new(0.020, 0.),
        ))
        .unwrap();
    let t = Instant::now();
    simulate(&mut state, build(doc.pattern(), Some(change.pieces)));
    let rebuild = t.elapsed();
    let t = Instant::now();
    let result = simulate(&mut state, Work { steps: 30, ..job() });
    let ms = t.elapsed().as_secs_f64() * 1000. / 30.;
    let d = state.as_ref().unwrap();
    let mut sum = 0.;
    let mut count = 0;
    for (i, p) in d.pieces.iter().enumerate() {
        let x = d.piece_positions(i);
        for tri in &p.mesh.triangles {
            for k in 0..3 {
                let (a, b) = (tri[k] as usize, tri[(k + 1) % 3] as usize);
                sum += (x[a].distance(x[b]) as f64
                    / p.mesh.positions[a].distance(p.mesh.positions[b])
                    - 1.)
                    .abs();
                count += 1;
            }
        }
    }
    let inside = d
        .world
        .positions()
        .iter()
        .filter(|v| (1.0..1.35).contains(&v.y) && v.x.abs() < 0.16 && v.z.abs() < 0.09)
        .count();
    eprintln!(
        "rebuild {rebuild:?} {ms:.2} ms/step, gap {:.3}mm, mean strain {:.3}%, {inside} inside torso",
        result.frame.stats.max_seam_gap * 1000.,
        sum * 100. / count as f64
    );
    assert!(result.message.is_none());
}
