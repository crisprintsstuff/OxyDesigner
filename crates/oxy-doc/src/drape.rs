//! Build a cloth simulation from a pattern (`docs/SIMULATION.md` §2, §6, §7).
//!
//! Each visible piece is meshed at its particle distance, placed in 3D by
//! its [`Arrangement`](oxy_pattern::Arrangement), given its fabric, and
//! added to an [`oxy_sim::ClothWorld`]. Seams become particle-to-point links
//! that pull the arranged pieces together.

use oxy_mesh::remap::BaryMap;
use std::collections::{BTreeMap, BTreeSet};

use oxy_collision::TriangleBvh;
use oxy_material::Fabric;
use oxy_math::{Aabb2, DVec2, DVec3, Vec2, Vec3};
use oxy_pattern::mesh::{PieceMesh, mesh_piece};
use oxy_pattern::{EdgeId, Pattern, PieceId, SeamSegment, SideNotch};
use oxy_sim::{ClothWorld, MaterialParams, PatchDesc, SidePoint, SimSettings, pair_sides};

/// One simulated piece.
#[derive(Clone, Debug)]
pub struct DrapePiece {
    pub piece: PieceId,
    /// Patch index in the world.
    pub patch: usize,
    pub mesh: PieceMesh,
    pub fabric: Fabric,
    placement: (oxy_pattern::Arrangement, f64, bool),
    spacing: f64,
}

/// Mesh boundary samples grouped by pattern edge, sorted by normalised
/// arc length from vertex A. Each entry identifies a world particle.
pub type BoundaryMap = BTreeMap<EdgeId, Vec<(f64, u32)>>;

/// A world built from a pattern, with the mapping back to pieces.
#[derive(Debug)]
pub struct Drape {
    pub world: ClothWorld,
    /// Pins without a nearby, distinct particle on a visible panel.
    pub unbound: Vec<oxy_pattern::Pin>,
    pub pieces: Vec<DrapePiece>,
    /// Pieces that could not be meshed, with the reason.
    pub skipped: Vec<(PieceId, String)>,
    /// Seams that were left out (a side on a hidden or unmeshed piece).
    pub skipped_seams: usize,
    /// Shared across snapshots until the next topology rebuild.
    pub boundaries: std::sync::Arc<BoundaryMap>,
}

/// Editor settings shared by interactive and headless simulation.
pub fn settings(pattern: &Pattern) -> SimSettings {
    let s = pattern.scene().simulation;
    SimSettings {
        gravity: if s.gravity {
            SimSettings::default().gravity
        } else {
            Vec3::ZERO
        },
        floor: s.floor,
        self_collision: s.self_collision,
        substeps: s.substeps,
        sewing_speed: s.sewing_speed,
        damping: s.damping,
        ..Default::default()
    }
}

/// Resolve a piece-local rest point to the closest mesh sample.
pub fn nearest(local: DVec2, points: impl Iterator<Item = DVec2>) -> Option<usize> {
    points
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            a.distance_squared(local)
                .total_cmp(&b.distance_squared(local))
        })
        .map(|(i, _)| i)
}

impl Drape {
    /// Rebind authored pins to this mesh. Excluded pieces keep dormant pins.
    pub fn bind_pins(&mut self, pins: &[oxy_pattern::Pin]) {
        for i in 0..self.world.particle_count() as u32 {
            if self.world.is_pinned(i) {
                self.world.set_pinned(i, false);
            }
        }
        self.unbound.clear();
        for &pin in pins {
            let Some(piece) = self.pieces.iter().find(|p| p.piece == pin.piece) else {
                if self.skipped.iter().any(|(id, _)| *id == pin.piece) {
                    self.unbound.push(pin);
                }
                continue;
            };
            if let Some(i) = nearest(pin.local, piece.mesh.positions.iter().copied()) {
                let j = self.world.patches()[piece.patch].first_particle + i as u32;
                if piece.mesh.positions[i].distance(pin.local) <= 1.5 * piece.spacing
                    && !self.world.is_pinned(j)
                {
                    self.world.pin_at(j, pin.target);
                    continue;
                }
            }
            self.unbound.push(pin);
        }
    }

    /// Current 3D positions of a piece (piece-mesh vertex order).
    pub fn piece_positions(&self, index: usize) -> &[Vec3] {
        let r = self.world.patches()[self.pieces[index].patch];
        let start = r.first_particle as usize;
        &self.world.positions()[start..start + r.particle_count as usize]
    }

    /// Velocities of a piece in mesh order (m/s).
    pub fn piece_velocities(&self, index: usize) -> &[Vec3] {
        let r = self.world.patches()[self.pieces[index].patch];
        let start = r.first_particle as usize;
        &self.world.velocities()[start..start + r.particle_count as usize]
    }

    /// Positions of every piece for diagnostics.
    pub fn snapshot(&self) -> BTreeMap<PieceId, Vec<Vec3>> {
        (0..self.pieces.len())
            .map(|i| (self.pieces[i].piece, self.piece_positions(i).to_vec()))
            .collect()
    }

    /// The draped pieces as export meshes: current positions and normals,
    /// rest positions (metres) as UVs, and each piece's fabric as material.
    pub fn export_pieces(&self, pattern: &Pattern) -> Vec<oxy_io::obj_export::ExportPiece> {
        self.pieces
            .iter()
            .enumerate()
            .map(|(i, dp)| oxy_io::obj_export::ExportPiece {
                name: pattern
                    .piece(dp.piece)
                    .map_or_else(|| format!("piece_{i}"), |p| p.name.clone()),
                positions: self.piece_positions(i).to_vec(),
                normals: self.world.patch_normals(dp.patch),
                uvs: dp.mesh.uvs(),
                triangles: self.world.patch_triangles(dp.patch),
                material: dp.fabric.name.clone(),
                color: dp.fabric.color,
            })
            .collect()
    }

    /// Index into [`Drape::pieces`] and piece-local vertex of a world particle.
    pub fn locate(&self, particle: u32) -> Option<(usize, u32)> {
        self.pieces.iter().enumerate().find_map(|(i, p)| {
            let r = self.world.patches()[p.patch];
            (particle >= r.first_particle && particle < r.first_particle + r.particle_count)
                .then(|| (i, particle - r.first_particle))
        })
    }
}

/// Map a fabric onto solver units.
pub fn material_params(f: &Fabric) -> MaterialParams {
    MaterialParams {
        density: f.density_kg_m2(),
        stretch_weft: f.stretch_weft,
        stretch_warp: f.stretch_warp,
        shear: f.shear,
        bend_warp: f.bend_warp_unm * 1e-6,
        bend_weft: f.bend_weft_unm * 1e-6,
        buckling_ratio: f.buckling_ratio,
        friction: f.friction,
        thickness: f.thickness_m(),
    }
}

/// Arranged 3D positions of a meshed piece, folded along its creases.
pub fn arranged_positions(pattern: &Pattern, piece: PieceId, mesh: &PieceMesh) -> Vec<Vec3> {
    pattern
        .piece(piece)
        .map(|p| place_mesh(pattern, p.transform, p.arrangement, mesh))
        .unwrap_or_default()
}

/// Preview of a piece at another arrangement. `rest` are its current mesh
/// vertices, so an unfolded piece needs no meshing.
pub fn preview_positions(
    pattern: &Pattern,
    piece: PieceId,
    arrangement: oxy_pattern::Arrangement,
    rest: impl Iterator<Item = DVec2>,
) -> Vec<Vec3> {
    let Some(p) = pattern.piece(piece) else {
        return Vec::new();
    };
    let flat = place_points(p.transform, arrangement, rest);
    let creased = pattern
        .lines()
        .any(|(_, l)| l.piece == piece && l.fold_angle != 0.0);
    match creased.then(|| mesh_piece(pattern, piece)) {
        Some(Ok(mesh)) if mesh.positions.len() == flat.len() => {
            place_mesh(pattern, p.transform, arrangement, &mesh)
        }
        _ => flat,
    }
}

fn place_mesh(
    pattern: &Pattern,
    transform: oxy_math::Transform2,
    arrangement: oxy_pattern::Arrangement,
    mesh: &PieceMesh,
) -> Vec<Vec3> {
    let flat = place_points(transform, arrangement, mesh.positions.iter().copied());
    let Some(folded) = crate::fold::folded(pattern, mesh) else {
        return flat;
    };
    // Folded parts lie over the arranged surface, off it along its normal.
    let oriented = |q: DVec2| transform.apply_vector(q);
    let centre = Aabb2::from_points(mesh.positions.iter().map(|q| oriented(*q))).center();
    folded
        .into_iter()
        .map(|q| {
            let at = oriented(q.truncate()) - centre;
            let place = |d: DVec2| DVec3::from_array(arrangement.place(at + d));
            let e = 1e-4;
            let along = |d: DVec2| place(d * e) - place(d * -e);
            let normal = along(DVec2::X).cross(along(DVec2::Y)).normalize_or_zero();
            (place(DVec2::ZERO) + normal * q.z).as_vec3()
        })
        .collect()
}

/// Place flat local rest points (metres).
fn place_points(
    transform: oxy_math::Transform2,
    arrangement: oxy_pattern::Arrangement,
    points: impl Iterator<Item = oxy_math::DVec2>,
) -> Vec<Vec3> {
    // Canvas orientation (rotation + mirror) carries over; translation does not.
    let oriented: Vec<DVec2> = points.map(|q| transform.apply_vector(q)).collect();
    let centre = Aabb2::from_points(oriented.iter().copied()).center();
    oriented
        .into_iter()
        .map(|q| {
            let [x, y, z] = arrangement.place(q - centre);
            Vec3::new(x as f32, y as f32, z as f32)
        })
        .collect()
}

/// Creased mesh edges of a piece. Positive angles fold towards the outside of
/// the garment; placing a mirrored piece swaps the sides of its rest shape.
fn folds(pattern: &Pattern, mesh: &PieceMesh, mirrored: bool) -> Vec<([u32; 2], f32)> {
    let side = if mirrored { -1.0 } else { 1.0 };
    mesh.lines
        .iter()
        .filter_map(|(id, verts)| Some((pattern.line(*id)?.fold_angle * side, verts)))
        .filter(|(angle, _)| *angle != 0.0)
        .flat_map(|(angle, verts)| verts.windows(2).map(move |w| ([w[0], w[1]], angle as f32)))
        .collect()
}

/// Build from arrangement or a caller-supplied snapshot of the identical
/// mesh. Use [`rebuild`] for live edits where vertex order may change.
pub fn build(
    pattern: &Pattern,
    settings: SimSettings,
    body: Option<TriangleBvh>,
    keep: &BTreeMap<PieceId, Vec<Vec3>>,
) -> Drape {
    assemble(pattern, settings, body, keep, None)
}

/// Transfer the previous drape by piece ID and local rest coordinates.
/// Mark both sides of edited seams dirty because seam ends affect sampling.
pub fn rebuild(
    pattern: &Pattern,
    settings: SimSettings,
    body: Option<TriangleBvh>,
    old: &Drape,
    dirty: &BTreeSet<PieceId>,
) -> Drape {
    assemble(
        pattern,
        settings,
        body,
        &BTreeMap::new(),
        Some((old, dirty)),
    )
}

fn assemble(
    pattern: &Pattern,
    settings: SimSettings,
    body: Option<TriangleBvh>,
    keep: &BTreeMap<PieceId, Vec<Vec3>>,
    previous: Option<(&Drape, &BTreeSet<PieceId>)>,
) -> Drape {
    let mut world = ClothWorld::new(settings);
    if let Some((old, _)) = previous {
        world.resume_clock(&old.world);
    }
    world.set_body(body);
    let mut pieces = Vec::new();
    let mut skipped = Vec::new();
    for (id, piece) in pattern.pieces() {
        if piece.flags.hidden {
            continue;
        }
        let placement = (
            piece.arrangement,
            piece.transform.rotation,
            piece.transform.mirrored,
        );
        let source = previous.and_then(|(old, dirty)| {
            old.pieces
                .iter()
                .enumerate()
                .find(|(_, p)| p.piece == id && p.placement == placement)
                .map(|(i, p)| (old, i, &p.mesh, dirty.contains(&id)))
        });
        let mesh = match source {
            Some((_, _, mesh, false)) => mesh.clone(),
            _ => match mesh_piece(pattern, id) {
                Ok(m) => m,
                Err(e) => {
                    skipped.push((id, e.to_string()));
                    continue;
                }
            },
        };
        let fabric = oxy_material::preset_or_default(&piece.fabric);
        let mut motion = None;
        let positions = if let Some((old, i, rest, _)) = source {
            let (x, v) = (old.piece_positions(i), old.piece_velocities(i));
            if rest.positions == mesh.positions {
                motion = Some(v.to_vec());
                x.to_vec()
            } else if let Some(map) =
                BaryMap::new(&rest.positions, &rest.triangles, &mesh.positions)
            {
                let (mut x, v) = map.transfer(x, v);
                map.relax(&mesh.positions, &mesh.triangles, &mut x);
                motion = Some(v);
                x
            } else {
                arranged_positions(pattern, id, &mesh)
            }
        } else {
            keep.get(&id)
                .filter(|x| x.len() == mesh.positions.len())
                .cloned()
                .unwrap_or_else(|| arranged_positions(pattern, id, &mesh))
        };
        let patch = world.add_patch(&PatchDesc {
            rest: mesh.positions.iter().map(|p| p.as_vec2()).collect(),
            grain_angle: piece.grain_angle as f32,
            positions,
            triangles: mesh.triangles.clone(),
            material: material_params(&fabric),
            frozen: piece.flags.frozen,
            folds: folds(pattern, &mesh, piece.transform.mirrored),
        });
        if let Some(v) = motion {
            world.restore_motion(patch, &v);
        }
        pieces.push(DrapePiece {
            placement,
            spacing: piece.particle_distance,
            piece: id,
            patch,
            mesh,
            fabric,
        });
    }

    // Per edge: (u, world particle, rest position) along the edge, sorted by u.
    let mut edge_points: BTreeMap<EdgeId, Vec<(f64, u32, Vec2)>> = BTreeMap::new();
    for dp in &pieces {
        let Some(piece) = pattern.piece(dp.piece) else {
            continue;
        };
        let base = world.patches()[dp.patch].first_particle;
        let b = &dp.mesh.boundary;
        let n = b.len();
        for k in 0..n {
            let bv = b[k];
            let rest = |v: u32| dp.mesh.positions[v as usize].as_vec2();
            edge_points
                .entry(bv.edge)
                .or_default()
                .push((bv.u, base + bv.vertex, rest(bv.vertex)));
            // The next corner closes this edge.
            let next = b[(k + 1) % n];
            if next.edge != bv.edge {
                let reversed = piece
                    .outline
                    .iter()
                    .find(|oe| oe.edge == bv.edge)
                    .is_some_and(|oe| oe.reversed);
                let end_u = if reversed { 0.0 } else { 1.0 };
                edge_points.entry(bv.edge).or_default().push((
                    end_u,
                    base + next.vertex,
                    rest(next.vertex),
                ));
            }
        }
    }
    for list in edge_points.values_mut() {
        list.sort_by(|a, b| a.0.total_cmp(&b.0));
        list.dedup_by(|a, b| a.1 == b.1);
    }

    let mut skipped_seams = 0;
    for (_, seam) in pattern.seams() {
        let side = |s: &[SeamSegment]| side_points(s, &pattern.side_notches(s), &edge_points);
        match (side(&seam.side_a), side(&seam.side_b)) {
            (Some((a, on_a)), Some((mut b, on_b))) => {
                match_notches(&on_a, &mut b, &on_b, seam.reversed);
                world.add_seam_links(&pair_sides(&a, &b, seam.reversed));
            }
            _ => skipped_seams += 1,
        }
    }

    let mut drape = Drape {
        unbound: Vec::new(),
        world,
        pieces,
        skipped,
        skipped_seams,
        boundaries: std::sync::Arc::new(
            edge_points
                .into_iter()
                .map(|(edge, points)| (edge, points.into_iter().map(|(u, i, _)| (u, i)).collect()))
                .collect(),
        ),
    };
    drape.bind_pins(&pattern.scene().pins);
    drape
}

/// Mesh particles along a seam side, parameterised by rest arc length
/// (summed segment by segment, so pieces' separate rest frames never mix),
/// and the parameters of its notches.
fn side_points(
    side: &[SeamSegment],
    notches: &[SideNotch],
    edge_points: &BTreeMap<EdgeId, Vec<(f64, u32, Vec2)>>,
) -> Option<(Vec<SidePoint>, Vec<f32>)> {
    let mut out: Vec<(u32, f32)> = Vec::new();
    let mut marks = Vec::new();
    let mut acc = 0.0f32;
    for (segment, seg) in side.iter().enumerate() {
        let list = edge_points.get(&seg.edge)?;
        let (lo, hi) = (seg.u0.min(seg.u1) - 1e-6, seg.u0.max(seg.u1) + 1e-6);
        let mut run: Vec<(u32, Vec2, bool)> = list
            .iter()
            .filter(|(u, _, _)| (lo..=hi).contains(u))
            .map(|&(u, i, r)| {
                let notch = |n: &SideNotch| n.segment == segment && (n.u - u).abs() < 1e-7;
                (i, r, notches.iter().any(notch))
            })
            .collect();
        if seg.u0 > seg.u1 {
            run.reverse();
        }
        if run.len() < 2 {
            return None;
        }
        for k in 0..run.len() {
            if k > 0 {
                acc += (run[k].1 - run[k - 1].1).length();
            }
            if run[k].2 {
                marks.push(acc);
            }
            // A corner shared by consecutive segments appears once.
            if out.last().is_some_and(|l| l.0 == run[k].0) {
                continue;
            }
            out.push((run[k].0, acc));
        }
    }
    let total = acc.max(1e-9);
    let points = out
        .into_iter()
        .map(|(particle, s)| SidePoint {
            particle,
            s: s / total,
        })
        .collect();
    Some((points, marks.into_iter().map(|s| s / total).collect()))
}

/// Shift the parameters of side `b` so that its notches get those of their
/// partners on side `a` and the cloth between is spread evenly. Does nothing
/// unless both sides have equally many ([`Pattern::seam_match`]).
fn match_notches(on_a: &[f32], b: &mut [SidePoint], on_b: &[f32], reversed: bool) {
    if on_a.is_empty() || on_a.len() != on_b.len() {
        return;
    }
    let ends = |inner: Vec<f32>| -> Vec<f32> {
        std::iter::once(0.0)
            .chain(inner)
            .chain(std::iter::once(1.0))
            .collect()
    };
    let from = ends(on_b.to_vec());
    let to = ends(if reversed {
        on_a.iter().rev().map(|s| 1.0 - s).collect()
    } else {
        on_a.to_vec()
    });
    for p in b {
        let k = from.partition_point(|&s| s <= p.s).clamp(1, from.len() - 1);
        let f = (p.s - from[k - 1]) / (from[k] - from[k - 1]).max(1e-9);
        p.s = to[k - 1] + (to[k] - to[k - 1]) * f.clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    #[test]
    fn sample_garment_builds_with_all_seams() {
        let doc = sample::tank_top();
        let drape = build(
            doc.pattern(),
            SimSettings::default(),
            None,
            &BTreeMap::new(),
        );
        for (edge, samples) in drape.boundaries.iter() {
            let piece = doc.pattern().edge(*edge).unwrap().piece;
            assert_eq!(samples.first().unwrap().0, 0.);
            assert_eq!(samples.last().unwrap().0, 1.);
            assert!(samples.windows(2).all(|pair| pair[0].0 < pair[1].0));
            for &(_, particle) in samples {
                let (panel, _) = drape.locate(particle).unwrap();
                assert_eq!(drape.pieces[panel].piece, piece);
            }
        }
        assert_eq!(drape.pieces.len(), 2);
        assert!(drape.skipped.is_empty());
        assert_eq!(drape.skipped_seams, 0);
        assert!(drape.world.seam_link_count() > 40);
        // Front sits in front of the body, back behind it.
        let front = drape.piece_positions(0);
        let back = drape.piece_positions(1);
        let mean_z = |p: &[Vec3]| p.iter().map(|v| v.z).sum::<f32>() / p.len() as f32;
        assert!(mean_z(front) > 0.1 && mean_z(back) < -0.1);
    }

    #[test]
    fn hidden_pieces_are_left_out_and_their_seams_skipped() {
        let mut doc = sample::tank_top();
        let id = doc.pattern().pieces().next().unwrap().0;
        let mut flags = doc.pattern().piece(id).unwrap().flags;
        flags.hidden = true;
        doc.execute(&crate::PatternCommand::SetFlags(id, flags))
            .unwrap();
        let drape = build(
            doc.pattern(),
            SimSettings::default(),
            None,
            &BTreeMap::new(),
        );
        assert_eq!(drape.pieces.len(), 1);
        assert_eq!(drape.skipped_seams, 4);
    }

    #[test]
    fn draped_sheet_keeps_surface_and_motion_on_spacing_changes() {
        use crate::{Document, PatternCommand as C};
        let mut doc = Document::default();
        let changed = doc
            .execute(&C::CreateRectangle {
                name: "sheet".into(),
                size: DVec2::splat(0.4),
                transform: Default::default(),
            })
            .unwrap();
        let id = *changed.pieces.first().unwrap();
        let settings = SimSettings::default();
        let mut old = build(doc.pattern(), settings, None, &BTreeMap::new());
        for _ in 0..36 {
            old.world.step(1. / 60.);
        }
        let surface = TriangleBvh::new(old.piece_positions(0), &old.pieces[0].mesh.triangles);
        doc.execute(&C::SetParticleDistance(id, 0.013)).unwrap();
        let next = rebuild(doc.pattern(), settings, None, &old, &changed.pieces);
        assert_ne!(old.world.particle_count(), next.world.particle_count());
        let error = next
            .world
            .positions()
            .iter()
            .map(|&p| surface.closest_point(p, 1.).unwrap().distance)
            .fold(0., f32::max);
        eprintln!("maximum distance to previous sheet: {} mm", error * 1000.);
        assert!(error < 0.002);
        assert_eq!(next.world.time(), old.world.time());
        assert!(next.world.velocities().iter().any(|v| v.length() > 0.1));
        doc.undo().unwrap();
        let undone = rebuild(doc.pattern(), settings, None, &next, &changed.pieces);
        assert_eq!(undone.world.particle_count(), old.world.particle_count());
        doc.redo().unwrap();
        let redone = rebuild(doc.pattern(), settings, None, &undone, &changed.pieces);
        assert_eq!(redone.world.particle_count(), next.world.particle_count());
        let mut placement = doc.pattern().piece(id).unwrap().arrangement;
        placement.height += 0.3;
        doc.execute(&C::SetArrangement(id, placement)).unwrap();
        let placed = rebuild(doc.pattern(), settings, None, &redone, &changed.pieces);
        assert_eq!(
            placed.piece_positions(0),
            arranged_positions(doc.pattern(), id, &placed.pieces[0].mesh)
        );
        assert!(placed.world.velocities().iter().all(|v| *v == Vec3::ZERO));
    }

    #[test]
    fn duplicate_and_distant_pins_do_not_steal_targets() {
        let doc = sample::tank_top();
        let mut d = build(
            doc.pattern(),
            settings(doc.pattern()),
            None,
            &BTreeMap::new(),
        );
        let pin = oxy_pattern::Pin {
            piece: d.pieces[0].piece,
            local: d.pieces[0].mesh.positions[0],
            target: Vec3::Y,
        };
        let duplicate = oxy_pattern::Pin {
            target: Vec3::X,
            ..pin
        };
        let lost = oxy_pattern::Pin {
            local: DVec2::splat(3.),
            ..pin
        };
        d.bind_pins(&[pin, duplicate, lost]);
        assert_eq!(d.unbound, [duplicate, lost]);
        assert_eq!(d.world.pinned_count(), 1);
        assert_eq!(d.world.positions()[0], pin.target);
    }

    #[test]
    fn kept_positions_are_reused() {
        let doc = sample::tank_top();
        let first = build(
            doc.pattern(),
            SimSettings::default(),
            None,
            &BTreeMap::new(),
        );
        let mut keep = first.snapshot();
        for v in keep.values_mut() {
            for p in v.iter_mut() {
                p.y += 1.0;
            }
        }
        let second = build(doc.pattern(), SimSettings::default(), None, &keep);
        assert!(
            (second.piece_positions(0)[0].y - first.piece_positions(0)[0].y - 1.0).abs() < 1e-5
        );
    }

    /// The starter garment sews shut and hangs on the placeholder figure.
    #[test]
    fn tank_top_drapes_on_the_placeholder() {
        let doc = sample::tank_top();
        let fig = oxy_mesh::primitives::placeholder_figure();
        let body = TriangleBvh::new(&fig.positions, &fig.triangles);
        let mut drape = build(
            doc.pattern(),
            SimSettings::default(),
            Some(body),
            &BTreeMap::new(),
        );
        let mut stats = drape.world.step(1.0 / 60.0);
        for _ in 0..240 {
            stats = drape.world.step(1.0 / 60.0);
            assert!(!stats.rolled_back);
        }
        assert!(stats.max_seam_gap < 0.01, "{stats:?}");
        let p = drape.world.positions();
        let lowest = p.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
        let highest = p.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max);
        // It hangs from the shoulders instead of falling to the floor.
        assert!(highest > 1.4 && lowest > 0.5, "y range {lowest}..{highest}");
        // Nothing ends up inside the torso box (|x| < 0.17, |z| < 0.10 at chest height).
        let inside = p
            .iter()
            .filter(|v| (1.0..1.35).contains(&v.y) && v.x.abs() < 0.16 && v.z.abs() < 0.09)
            .count();
        assert_eq!(inside, 0);
    }

    /// The T-shirt sews shut, hangs from the shoulders, and its sleeves end
    /// up around the arms without anything inside the body.
    #[test]
    fn t_shirt_drapes_with_sleeves_on_the_arms() {
        let doc = sample::t_shirt();
        let fig = oxy_mesh::primitives::placeholder_figure();
        let body = TriangleBvh::new(&fig.positions, &fig.triangles);
        let mut drape = build(
            doc.pattern(),
            SimSettings::default(),
            Some(body),
            &BTreeMap::new(),
        );
        assert_eq!(drape.pieces.len(), 4);
        assert_eq!(drape.skipped_seams, 0);
        let mut stats = drape.world.step(1.0 / 60.0);
        for _ in 0..210 {
            stats = drape.world.step(1.0 / 60.0);
            assert!(!stats.rolled_back);
        }
        assert!(stats.max_seam_gap < 0.01, "{stats:?}");
        let p = drape.world.positions();
        let lowest = p.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
        let highest = p.iter().map(|v| v.y).fold(f32::NEG_INFINITY, f32::max);
        assert!(highest > 1.4 && lowest > 0.6, "y range {lowest}..{highest}");
        let in_torso = p
            .iter()
            .filter(|v| (1.0..1.35).contains(&v.y) && v.x.abs() < 0.16 && v.z.abs() < 0.09)
            .count();
        assert_eq!(in_torso, 0);
        // Arm boxes: 0.08 m square, 0.6 m long, hanging 40° out from the
        // shoulders at (±0.225, 1.41). Test in each arm's own frame.
        let (s, c) = 40f32.to_radians().sin_cos();
        for (i, side) in [(2usize, 1.0f32), (3, -1.0)] {
            let mut in_arm = 0;
            let mut near_arm = 0;
            for v in drape.piece_positions(i) {
                let rel = *v - oxy_math::Vec3::new(side * 0.225, 1.41, 0.0);
                // Along the arm (downwards) and across it.
                let along = rel.x * side * s - rel.y * c;
                let across = rel.x * side * c + rel.y * s;
                if (0.02..0.58).contains(&along) && across.abs() < 0.035 && rel.z.abs() < 0.035 {
                    in_arm += 1;
                }
                if across.abs() < 0.2 && rel.z.abs() < 0.2 && along > -0.1 {
                    near_arm += 1;
                }
            }
            assert_eq!(in_arm, 0, "sleeve {i} has particles inside the arm");
            let n = drape.piece_positions(i).len();
            assert!(
                near_arm * 10 >= n * 9,
                "sleeve {i}: only {near_arm}/{n} near its arm"
            );
        }
    }

    /// How far a crease 6 cm above the hem turns the hem away from the body
    /// (metres; negative is towards it). No gravity: only the fold acts.
    fn folded_hem(back: bool, mirrored: bool, angle: f64) -> f32 {
        use crate::PatternCommand as C;
        let mut doc = crate::Document::default();
        let mut transform = oxy_math::Transform2::IDENTITY;
        transform.mirrored = mirrored;
        doc.execute(&C::CreateRectangle {
            name: "panel".into(),
            size: DVec2::new(0.2, 0.3),
            transform,
        })
        .unwrap();
        let id = doc.pattern().pieces().next().unwrap().0;
        let outwards = if back { -1.0 } else { 1.0 };
        doc.execute(&C::SetArrangement(
            id,
            oxy_pattern::Arrangement {
                angle: if back { std::f64::consts::PI } else { 0.0 },
                height: 1.0,
                radius: 0.2,
                offset: 0.0,
                axis: DVec2::ZERO,
                wrap: false,
                tilt: 0.0,
                orientation: Default::default(),
            },
        ))
        .unwrap();
        let crease = oxy_math::Curve2::line(DVec2::new(0.0, 0.06), DVec2::new(0.2, 0.06));
        doc.execute(&C::AddInternalLine(id, crease, oxy_pattern::LineKind::Fold))
            .unwrap();
        let line = doc.pattern().lines().next().unwrap().0;
        doc.execute(&C::SetLineFold(line, oxy_pattern::LineKind::Fold, angle))
            .unwrap();
        let mut d = build(
            doc.pattern(),
            SimSettings {
                gravity: Vec3::ZERO,
                floor: false,
                ..SimSettings::default()
            },
            None,
            &BTreeMap::new(),
        );
        let rest = d.pieces[0].mesh.positions.clone();
        for (i, q) in rest.iter().enumerate() {
            d.world.set_pinned(i as u32, q.y > 0.299);
        }
        for _ in 0..90 {
            d.world.step(1.0 / 60.0);
        }
        let mean = |y: f64| {
            let z: Vec<f32> = rest
                .iter()
                .zip(d.world.positions())
                .filter(|(q, _)| (q.y - y).abs() < 1e-6)
                .map(|(_, x)| x.z)
                .collect();
            z.iter().sum::<f32>() / z.len() as f32
        };
        (mean(0.0) - mean(0.06)) * outwards as f32
    }

    #[test]
    fn positive_folds_turn_outwards_on_front_back_and_mirrored_panels() {
        for (back, mirrored) in [(false, false), (true, false), (false, true), (true, true)] {
            let out = folded_hem(back, mirrored, 1.5);
            let inwards = folded_hem(back, mirrored, -1.5);
            assert!(
                out > 0.05 && inwards < -0.05,
                "back {back} mirrored {mirrored}: {out} {inwards}"
            );
        }
    }

    /// Turned-up cuffs: both sleeves folded outwards 4 cm above the hem, with
    /// the crease running through the sleeve seam.
    #[test]
    fn sleeve_cuffs_turn_up_on_the_arm() {
        use crate::PatternCommand as C;
        let mut doc = sample::t_shirt();
        let sleeves: Vec<_> = doc
            .pattern()
            .pieces()
            .filter(|(_, p)| p.name.contains("sleeve"))
            .map(|(id, _)| id)
            .collect();
        for &id in &sleeves {
            doc.execute(&C::SetParticleDistance(id, 0.012)).unwrap();
            let b = Aabb2::from_points(doc.pattern().outline_polygon_local(id, 1e-3));
            let crease =
                oxy_math::Curve2::line(DVec2::new(b.min.x, 0.04), DVec2::new(b.max.x, 0.04));
            doc.execute(&C::AddInternalLine(id, crease, oxy_pattern::LineKind::Fold))
                .unwrap();
            let line = doc.pattern().lines().last().unwrap().0;
            let angle = 165f64.to_radians();
            doc.execute(&C::SetLineFold(line, oxy_pattern::LineKind::Fold, angle))
                .unwrap();
        }
        let fig = oxy_mesh::primitives::placeholder_figure();
        let body = Some(TriangleBvh::new(&fig.positions, &fig.triangles));
        let mut d = build(
            doc.pattern(),
            SimSettings::default(),
            body,
            &BTreeMap::new(),
        );
        assert_eq!(d.skipped_seams, 0);
        let mut stats = d.world.step(1.0 / 60.0);
        for _ in 0..269 {
            stats = d.world.step(1.0 / 60.0);
        }
        for (i, dp) in d.pieces.iter().enumerate() {
            if !sleeves.contains(&dp.piece) {
                continue;
            }
            assert!(dp.mesh.skipped_lines.is_empty());
            // Height along the arm: the hem ends up above the crease.
            let mean = |y: f64| {
                let h: Vec<f32> = dp
                    .mesh
                    .positions
                    .iter()
                    .zip(d.piece_positions(i))
                    .filter(|(q, _)| (q.y - y).abs() < 1e-6)
                    .map(|(_, x)| x.y)
                    .collect();
                h.iter().sum::<f32>() / h.len() as f32
            };
            let rise = mean(0.0) - mean(0.04);
            println!("cuff rises {rise:.4} m, {stats:?}");
            assert!(rise > 0.02, "cuff {i} rises {rise}");
        }
        assert!(stats.max_seam_gap < 0.005, "{stats:?}");
    }

    /// Waist darts in a sewn hem close, both in a fresh build and when cut
    /// into a garment that is already draped.
    #[test]
    fn darts_close_in_a_fresh_and_in_a_live_drape() {
        let mut doc = sample::tank_top();
        let fig = oxy_mesh::primitives::placeholder_figure();
        let body = || Some(TriangleBvh::new(&fig.positions, &fig.triangles));
        let settings = SimSettings::default();
        let mut live = build(doc.pattern(), settings, body(), &BTreeMap::new());
        for _ in 0..120 {
            live.world.step(1.0 / 60.0);
        }
        let ids: Vec<_> = doc.pattern().pieces().map(|(id, _)| id).collect();
        for &id in &ids {
            let edge = doc.pattern().piece_edges(id)[0];
            let base = doc.pattern().point_on_edge(edge, 0.5).unwrap();
            doc.execute(&crate::PatternCommand::CreateDart(oxy_pattern::Dart {
                edge,
                u: 0.5,
                width: 0.04,
                apex: base + DVec2::new(0.0, 0.2),
            }))
            .unwrap();
        }
        let dirty = ids.into_iter().collect();
        let mut live = rebuild(doc.pattern(), settings, body(), &live, &dirty);
        let mut fresh = build(doc.pattern(), settings, body(), &BTreeMap::new());
        for d in [&mut live, &mut fresh] {
            assert!(d.skipped.is_empty() && d.skipped_seams == 0);
            let mut stats = d.world.step(1.0 / 60.0);
            for _ in 0..239 {
                stats = d.world.step(1.0 / 60.0);
                assert!(!stats.rolled_back);
            }
            println!("darted tank top: {stats:?}");
            assert!(stats.max_seam_gap < 0.005, "{stats:?}");
        }
    }

    #[test]
    fn export_matches_the_simulated_meshes() {
        let doc = sample::tank_top();
        let drape = build(
            doc.pattern(),
            SimSettings::default(),
            None,
            &BTreeMap::new(),
        );
        let pieces = drape.export_pieces(doc.pattern());
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].name, "Front");
        assert_eq!(pieces[0].material, "Cotton jersey");
        assert_eq!(pieces[0].positions, drape.piece_positions(0));
        assert_eq!(pieces[0].uvs.len(), pieces[0].positions.len());
        let mut out = Vec::new();
        oxy_io::obj_export::write_obj(&mut out, &pieces, None).unwrap();
        assert!(String::from_utf8(out).unwrap().contains("g Back"));
    }

    /// Starter-garment metrics with and without self-collision (run with
    /// `--release -- --ignored --nocapture`).
    #[test]
    #[ignore = "prints metrics; run on demand"]
    fn tank_top_metrics() {
        let fig = oxy_mesh::primitives::placeholder_figure();
        for self_collision in [false, true] {
            let doc = sample::tank_top();
            let body = TriangleBvh::new(&fig.positions, &fig.triangles);
            let settings = SimSettings {
                self_collision,
                ..SimSettings::default()
            };
            let mut drape = build(doc.pattern(), settings, Some(body), &BTreeMap::new());
            let t = std::time::Instant::now();
            let mut stats = drape.world.step(1.0 / 60.0);
            for _ in 0..239 {
                stats = drape.world.step(1.0 / 60.0);
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / 240.0;
            let p = drape.world.positions();
            let lowest = p.iter().map(|v| v.y).fold(f32::INFINITY, f32::min);
            let inside = p
                .iter()
                .filter(|v| (1.0..1.35).contains(&v.y) && v.x.abs() < 0.16 && v.z.abs() < 0.09)
                .count();
            println!(
                "self_collision={self_collision}: {ms:.1} ms/step, seam gap {:.2} mm, lowest {lowest:.3} m, \
                 {} self contacts, {inside} inside torso",
                stats.max_seam_gap * 1000.0,
                stats.self_contacts
            );
        }
    }
}
