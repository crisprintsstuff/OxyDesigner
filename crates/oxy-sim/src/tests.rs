use super::*;

/// Regular grid sheet `w × h` metres with `n × m` cells, rest in the XY plane.
fn grid(w: f32, h: f32, n: u32, m: u32) -> (Vec<Vec2>, Vec<[u32; 3]>) {
    let mut rest = Vec::new();
    for j in 0..=m {
        for i in 0..=n {
            rest.push(Vec2::new(
                w * i as f32 / n as f32 - w / 2.0,
                h * j as f32 / m as f32 - h / 2.0,
            ));
        }
    }
    let row = n + 1;
    let mut tris = Vec::new();
    for j in 0..m {
        for i in 0..n {
            let a = j * row + i;
            tris.push([a, a + 1, a + row + 1]);
            tris.push([a, a + row + 1, a + row]);
        }
    }
    (rest, tris)
}

fn sheet(placed: impl Fn(Vec2) -> Vec3, n: u32) -> PatchDesc {
    let (rest, triangles) = grid(0.5, 0.5, n, n);
    PatchDesc {
        positions: rest.iter().map(|p| placed(*p)).collect(),
        rest,
        grain_angle: 0.0,
        triangles,
        material: MaterialParams::default(),
        frozen: false,
        folds: Vec::new(),
    }
}

fn max_edge_strain(world: &ClothWorld, desc: &PatchDesc) -> f32 {
    let x = world.positions();
    let mut worst = 0.0f32;
    for t in &desc.triangles {
        for k in 0..3 {
            let (a, b) = (t[k] as usize, t[(k + 1) % 3] as usize);
            let rest = (desc.rest[a] - desc.rest[b]).length();
            let now = (x[a] - x[b]).length();
            worst = worst.max(now / rest - 1.0);
        }
    }
    worst
}

#[test]
fn dihedral_gradient_matches_finite_differences() {
    let p = [
        Vec3::new(0.3, 0.9, 0.2),
        Vec3::new(0.6, -0.8, 0.5),
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(1.0, 0.1, -0.05),
    ];
    let (theta, g) = dihedral(p).unwrap();
    assert!(theta.abs() > 0.1, "test configuration should be bent");
    let eps = 1e-3f32;
    for v in 0..4 {
        for axis in 0..3 {
            let mut plus = p;
            let mut minus = p;
            plus[v][axis] += eps;
            minus[v][axis] -= eps;
            let fd = (dihedral(plus).unwrap().0 - dihedral(minus).unwrap().0) / (2.0 * eps);
            let an = g[v][axis];
            assert!(
                (fd - an).abs() < 2e-2 * (1.0 + an.abs()),
                "vertex {v} axis {axis}: fd {fd} vs analytic {an}"
            );
        }
    }
    // Translation invariance: the gradients sum to zero.
    let sum = g.iter().copied().sum::<Vec3>();
    assert!(sum.length() < 1e-4, "{sum}");
}

#[test]
fn flat_hinge_has_zero_angle() {
    let p = [
        Vec3::new(0.5, 1.0, 0.0),
        Vec3::new(0.5, -1.0, 0.0),
        Vec3::ZERO,
        Vec3::X,
    ];
    let (theta, _) = dihedral(p).unwrap();
    assert!(theta.abs() < 1e-6);
}

#[test]
fn seam_sides_pair_both_ways() {
    let side = |first: u32, n: u32| -> Vec<SidePoint> {
        (0..n)
            .map(|k| SidePoint {
                particle: first + k,
                s: k as f32 / (n - 1) as f32,
            })
            .collect()
    };
    // 3 points against 5 points: every point gets a link.
    let links = pair_sides(&side(0, 3), &side(10, 5), false);
    assert_eq!(links.len(), 8);
    // The middle of side a lands exactly on the middle of side b.
    let mid = links.iter().find(|l| l.a == 1).unwrap();
    let at = if mid.t < 0.5 { mid.b } else { mid.c };
    assert_eq!(at, 12);
    // Reversed: the start of a meets the end of b.
    let links = pair_sides(&side(0, 3), &side(10, 5), true);
    let first = links.iter().find(|l| l.a == 0).unwrap();
    assert!(first.b == 14 || first.c == 14);
}

#[test]
fn hanging_sheet_settles_without_overstretching() {
    let n = 12;
    let desc = sheet(|p| Vec3::new(p.x, 1.5 + p.y, 0.0), n);
    let mut world = ClothWorld::new(SimSettings::default());
    world.add_patch(&desc);
    // Pin the two top corners.
    let top_left = n * (n + 1);
    world.set_pinned(top_left, true);
    world.set_pinned(top_left + n, true);
    for _ in 0..180 {
        let s = world.step(1.0 / 60.0);
        assert!(!s.rolled_back);
    }
    let x = world.positions();
    assert!(x.iter().all(|p| p.is_finite()));
    // The pins hold.
    assert!((x[top_left as usize] - Vec3::new(-0.25, 1.75, 0.0)).length() < 1e-6);
    // The sheet hangs below the pins and has come (almost) to rest.
    let lowest = x.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
    assert!(lowest < 1.3, "lowest {lowest}");
    assert!(
        world.last_stats().max_speed < 0.5,
        "{:?}",
        world.last_stats()
    );
    // Jersey is stretchy, but not rubber.
    let strain = max_edge_strain(&world, &desc);
    assert!(strain < 0.25, "max strain {strain}");
}

#[test]
fn sheet_drapes_on_a_sphere_without_passing_through() {
    let sphere = oxy_mesh::primitives::uv_sphere(0.2, 48, 24);
    let body = oxy_collision::TriangleBvh::new(&sphere.positions, &sphere.triangles);
    let mut world = ClothWorld::new(SimSettings::default());
    world.set_body(Some(body));
    let desc = sheet(|p| Vec3::new(p.x, 0.3, p.y), 16);
    world.add_patch(&desc);
    let mut contacts = 0;
    for _ in 0..150 {
        contacts = world.step(1.0 / 60.0).contacts;
    }
    assert!(contacts > 10, "the sheet should rest on the sphere");
    let min_r = world
        .positions()
        .iter()
        .map(|p| (*p - Vec3::new(0.0, 0.0, 0.0)).length())
        .fold(f32::INFINITY, f32::min);
    // Faceted sphere (48×24) sits slightly inside the analytic radius.
    assert!(
        min_r > 0.195,
        "a particle went into the sphere: r = {min_r}"
    );
    // The edges hang down around the sphere.
    let lowest = world
        .positions()
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    assert!(lowest < 0.05, "lowest {lowest}");
}

#[test]
fn sewing_closes_the_gap_between_two_panels() {
    let mut world = ClothWorld::new(SimSettings {
        gravity: Vec3::ZERO,
        ..SimSettings::default()
    });
    let n = 8;
    let a = sheet(|p| Vec3::new(p.x, p.y + 1.0, 0.0), n);
    let b = sheet(|p| Vec3::new(p.x + 0.6, p.y + 1.0, 0.0), n);
    world.add_patch(&a);
    let pb = world.add_patch(&b);
    let off = world.patches()[pb].first_particle;
    let row = n + 1;
    // Right edge of a (x = +0.25) to the left edge of b (x = 0.35).
    let side = |first: u32, col: u32| -> Vec<SidePoint> {
        (0..=n)
            .map(|j| SidePoint {
                particle: first + j * row + col,
                s: j as f32 / n as f32,
            })
            .collect()
    };
    let links = pair_sides(&side(0, n), &side(off, 0), false);
    world.add_seam_links(&links);
    assert!(world.step(1.0 / 60.0).max_seam_gap > 0.05);
    let mut gap = 1.0;
    for _ in 0..120 {
        gap = world.step(1.0 / 60.0).max_seam_gap;
    }
    assert!(gap < 0.005, "seam still open by {gap} m");
}

#[test]
fn frozen_patches_and_pins_do_not_move() {
    let mut world = ClothWorld::new(SimSettings::default());
    let mut desc = sheet(|p| Vec3::new(p.x, 1.0 + p.y, 0.0), 4);
    desc.frozen = true;
    world.add_patch(&desc);
    let before = world.positions().to_vec();
    for _ in 0..30 {
        world.step(1.0 / 60.0);
    }
    assert_eq!(world.positions(), &before[..]);
}

#[test]
fn unpinned_particles_fall_and_pick_finds_them() {
    let mut world = ClothWorld::new(SimSettings::default());
    world.add_patch(&sheet(|p| Vec3::new(p.x, 1.0, p.y), 4));
    world.set_pinned(0, true);
    assert!(world.is_pinned(0));
    world.set_pinned(0, false);
    assert_eq!(world.pinned_count(), 0);
    let i = world
        .pick(Vec3::new(-0.25, 3.0, -0.25), Vec3::NEG_Y, 0.01)
        .unwrap();
    assert_eq!(i, 0);
    world.step(1.0 / 60.0);
    assert!(world.positions()[0].y < 1.0);
}

#[test]
fn drag_pulls_a_particle_towards_the_target() {
    let mut world = ClothWorld::new(SimSettings {
        gravity: Vec3::ZERO,
        ..SimSettings::default()
    });
    world.add_patch(&sheet(|p| Vec3::new(p.x, 1.0 + p.y, 0.0), 6));
    let target = Vec3::new(0.0, 1.0, 0.4);
    world.set_drag(Some((24, target)));
    for _ in 0..60 {
        world.step(1.0 / 60.0);
    }
    assert!((world.positions()[24] - target).length() < 0.05);
}

#[test]
fn membrane_restores_a_stretched_patch() {
    let mut world = ClothWorld::new(SimSettings {
        gravity: Vec3::ZERO,
        floor: false,
        ..SimSettings::default()
    });
    // Start 30% wider than rest.
    let desc = sheet(|p| Vec3::new(p.x * 1.3, p.y, 0.0), 6);
    world.add_patch(&desc);
    for _ in 0..120 {
        world.step(1.0 / 60.0);
    }
    let strain = max_edge_strain(&world, &desc);
    assert!(strain < 0.03, "residual strain {strain}");
}

#[test]
fn degenerate_input_does_not_produce_nans() {
    let mut world = ClothWorld::new(SimSettings::default());
    // All particles at one point.
    let mut desc = sheet(|_| Vec3::new(0.0, 1.0, 0.0), 3);
    desc.grain_angle = 0.7;
    world.add_patch(&desc);
    for _ in 0..20 {
        world.step(1.0 / 60.0);
    }
    assert!(world.positions().iter().all(|p| p.is_finite()));
}

/// Drop a sheet onto a frozen sheet 10 cm below. Returns the lowest particle
/// of the falling sheet after 1.5 s, and the last step's stats.
fn drop_onto_sheet(self_collision: bool) -> (f32, StepStats) {
    let mut world = ClothWorld::new(SimSettings {
        self_collision,
        floor: false,
        ..SimSettings::default()
    });
    let mut lower = sheet(|p| Vec3::new(p.x * 1.4, 0.5, p.y * 1.4), 10);
    // Bigger than the falling sheet, so nothing can slide off its edge.
    lower.rest = lower.rest.iter().map(|p| *p * 1.4).collect();
    lower.frozen = true;
    world.add_patch(&lower);
    // Slightly rotated so its vertices do not line up with the lower grid.
    let upper = sheet(
        |p| {
            let (s, c) = 0.3f32.sin_cos();
            Vec3::new(p.x * c - p.y * s, 0.6, p.x * s + p.y * c)
        },
        12,
    );
    let first = world.add_patch(&upper);
    let r = world.patches()[first];
    let mut stats = StepStats::default();
    for _ in 0..90 {
        stats = world.step(1.0 / 60.0);
        assert!(!stats.rolled_back);
    }
    let lowest = world.positions()
        [r.first_particle as usize..(r.first_particle + r.particle_count) as usize]
        .iter()
        .map(|p| p.y)
        .fold(f32::INFINITY, f32::min);
    (lowest, stats)
}

#[test]
fn cloth_lands_on_cloth_instead_of_passing_through() {
    let (lowest, stats) = drop_onto_sheet(true);
    assert!(stats.self_contacts > 50, "{stats:?}");
    // Rests on top, about the self distance (4 mm) above the lower sheet.
    assert!(lowest > 0.5 + 0.002, "fell through: lowest {lowest}");
    assert!(
        lowest < 0.52,
        "should be resting on the sheet: lowest {lowest}"
    );
}

#[test]
fn without_self_collision_cloth_passes_through() {
    let (lowest, stats) = drop_onto_sheet(false);
    assert_eq!(stats.self_contacts, 0);
    assert!(lowest < 0.45, "lowest {lowest}");
}

#[test]
fn self_collision_waits_until_seams_close() {
    let mut world = ClothWorld::new(SimSettings {
        gravity: Vec3::ZERO,
        ..SimSettings::default()
    });
    let n = 6;
    let a = sheet(|p| Vec3::new(p.x, p.y + 1.0, 0.0), n);
    let b = sheet(|p| Vec3::new(p.x + 0.6, p.y + 1.0, 0.0), n);
    world.add_patch(&a);
    let pb = world.add_patch(&b);
    let off = world.patches()[pb].first_particle;
    let row = n + 1;
    let side = |first: u32, col: u32| -> Vec<SidePoint> {
        (0..=n)
            .map(|j| SidePoint {
                particle: first + j * row + col,
                s: j as f32 / n as f32,
            })
            .collect()
    };
    world.add_seam_links(&pair_sides(&side(0, n), &side(off, 0), false));
    let s = world.step(1.0 / 60.0);
    assert!(world.is_sewing());
    assert_eq!(s.self_contacts, 0);
    // Once sewn, the seam partners never push each other apart.
    let mut gap = 1.0;
    for _ in 0..120 {
        gap = world.step(1.0 / 60.0).max_seam_gap;
    }
    assert!(!world.is_sewing());
    assert!(gap < 0.005, "seam reopened by self-collision: {gap}");
}

/// Metrics for the drop scene (run with `--ignored --nocapture`, release).
#[test]
#[ignore = "prints metrics; run on demand"]
fn drop_scene_metrics() {
    for on in [false, true] {
        let t = std::time::Instant::now();
        let (lowest, stats) = drop_onto_sheet(on);
        println!(
            "self_collision={on}: lowest {lowest:.4} m, self contacts {}, {:.2} ms/step",
            stats.self_contacts,
            t.elapsed().as_secs_f64() * 1000.0 / 90.0
        );
    }
}

#[test]
fn restored_pin_holds_its_world_target() {
    let mut world = ClothWorld::new(SimSettings::default());
    world.add_patch(&sheet(|p| Vec3::new(p.x, 1.0, p.y), 4));
    let target = world.positions()[0] + Vec3::Y * 0.01;
    world.pin_at(0, target);
    world.step(1.0 / 60.0);
    assert_eq!(world.positions()[0], target);
    world.set_pinned(0, false);
    assert_eq!(world.pinned_count(), 0);
}

#[test]
fn remeshed_motion_respects_frozen_particles() {
    let mut world = ClothWorld::new(SimSettings::default());
    let mut desc = sheet(|p| Vec3::new(p.x, 1.0, p.y), 4);
    let v = vec![Vec3::X; desc.positions.len()];
    let live = world.add_patch(&desc);
    desc.frozen = true;
    let fixed = world.add_patch(&desc);
    world.restore_motion(live, &v);
    world.restore_motion(fixed, &v);
    assert_eq!(&world.velocities()[..v.len()], v);
    assert!(
        world.velocities()[v.len()..]
            .iter()
            .all(|&x| x == Vec3::ZERO)
    );
}

#[test]
fn snapshot_restore_is_atomic_and_respects_authored_pins() {
    let mut world = ClothWorld::default();
    world.add_patch(&sheet(|p| p.extend(0.), 2));
    world.pin_at(0, Vec3::Y);
    let before = world.positions().to_vec();
    let x = vec![Vec3::Z; before.len()];
    let mut v = vec![Vec3::X; before.len()];
    v[2] = Vec3::NAN;
    assert!(!world.restore_state(&x, &v, &[], 3., 1.));
    assert_eq!(world.positions(), before);
    v[2] = Vec3::ZERO;
    assert!(world.restore_state(&x, &v, &[], 3., 1.));
    assert_eq!(world.positions()[0], Vec3::Y);
    assert_eq!(world.velocities()[0], Vec3::ZERO);
    assert_eq!(world.velocities()[1], Vec3::X);
    assert_eq!(world.sewn_for(), 1.);
}

/// Hang a 0.5 m sheet from its top edge with a crease 12.5 cm above the hem.
/// Returns the mean fold angle along the crease (radians, positive towards
/// +Z) and the stats after `steps` steps.
fn hang_with_crease(angle: f32, steps: usize) -> (f32, StepStats) {
    let n = 16u32;
    let row = n + 1;
    let mut desc = sheet(|p| Vec3::new(p.x, p.y + 1.0, 0.0), n);
    let crease = 4 * row;
    desc.folds = (0..n)
        .map(|i| ([crease + i, crease + i + 1], angle))
        .collect();
    let mut world = ClothWorld::new(SimSettings::default());
    world.add_patch(&desc);
    for i in 0..row {
        world.set_pinned(n * row + i, true);
    }
    let mut stats = StepStats::default();
    for _ in 0..steps {
        stats = world.step(1.0 / 60.0);
        assert!(!stats.rolled_back);
    }
    // Hinges the crease runs along; flat cloth has none marked, so look the
    // same edges up by position in the grid.
    let on = |i: u32| (crease..crease + row).contains(&i);
    let bends: Vec<&Bend> = world
        .bends
        .iter()
        .filter(|b| on(b.v[2]) && on(b.v[3]))
        .collect();
    assert_eq!(bends.len(), n as usize);
    let side = |b: &&Bend| fold_side(b.v.map(|i| desc.rest[i as usize]));
    let mean = bends
        .iter()
        .map(|b| dihedral(b.v.map(|i| world.x[i as usize])).unwrap().0 * side(b))
        .sum::<f32>()
        / n as f32;
    (mean, stats)
}

#[test]
fn creases_fold_to_their_side_and_settle() {
    let (flat, _) = hang_with_crease(0.0, 120);
    assert!(flat.abs() < 0.02, "flat cloth hangs straight: {flat}");
    for target in [1.5, -1.5, 2.9] {
        let (angle, stats) = hang_with_crease(target, 240);
        assert!((angle / target - 1.0).abs() < 0.04, "{angle} for {target}");
        assert!(stats.max_speed < 0.1, "{stats:?}");
    }
}

#[test]
fn a_crease_does_not_care_about_triangle_order_or_edge_direction() {
    let mut a = sheet(|p| p.extend(0.0), 4);
    a.folds = vec![([10, 11], 1.0), ([11, 12], 1.0)];
    let mut b = a.clone();
    b.triangles.reverse();
    b.folds = vec![([11, 10], 1.0), ([12, 11], 1.0)];
    let settle = |d: &PatchDesc| {
        let mut w = ClothWorld::new(SimSettings {
            gravity: Vec3::ZERO,
            floor: false,
            ..SimSettings::default()
        });
        w.add_patch(d);
        for _ in 0..60 {
            w.step(1.0 / 60.0);
        }
        // Wings lift relative to the crease.
        w.positions()[1].z + w.positions()[21].z - 2.0 * w.positions()[11].z
    };
    let (za, zb) = (settle(&a), settle(&b));
    assert!(za > 0.01 && zb > 0.01, "{za} {zb}");
}

/// Two sheets that start 1 mm apart (overlapping by the contact distance)
/// ease apart (about 0.7 m/s; 1.35 without the limit) instead of being thrown.
#[test]
fn overlapping_layers_separate_gently() {
    let mut w = ClothWorld::new(SimSettings {
        gravity: Vec3::ZERO,
        floor: false,
        damping: 0.0,
        ..SimSettings::default()
    });
    w.add_patch(&sheet(|p| Vec3::new(p.x, 0.0, p.y), 8));
    w.add_patch(&sheet(|p| Vec3::new(p.x + 0.013, 0.001, p.y + 0.017), 8));
    let mut fastest = 0.0f32;
    for _ in 0..60 {
        fastest = fastest.max(w.step(1.0 / 60.0).max_speed);
    }
    assert!(fastest < 1.0, "thrown apart at {fastest} m/s");
    let n = w.particle_count() / 2;
    let mean = |r: std::ops::Range<usize>| {
        let len = r.len() as f32;
        w.positions()[r].iter().map(|x| x.y).sum::<f32>() / len
    };
    let gap = mean(n..2 * n) - mean(0..n);
    assert!(gap > 0.0035, "still overlapping: {gap}");
}
