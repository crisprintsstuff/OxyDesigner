//! XPBD cloth solver: membrane, bending, sewing, pins, drag and body contacts.
//!
//! See `docs/SIMULATION.md` and ADR-0003. The method is Extended
//! Position-Based Dynamics (Macklin, Müller, Chentanez 2016) with many small
//! substeps and one constraint iteration each (Macklin et al., *Small Steps
//! in Physics Simulation*, 2019).
//!
//! - **Membrane:** per triangle, three constraints in the grain frame: weft
//!   stretch `|f₁| − 1`, warp stretch `|f₂| − 1` and shear `f₁·f₂`, where `F =
//!   Ds·Dm⁻¹`. Compression uses `buckling_ratio × stiffness` so cloth buckles.
//! - **Bending:** dihedral angle per interior edge, with the gradient from
//!   Bridson, Marino, Fedkiw, *Simulation of Clothing with Folds and
//!   Wrinkles* (SCA 2003), and stiffness scaled by `|e|²/(A₁+A₂)` (discrete
//!   shells) so it is resolution independent.
//! - **Sewing:** particle-to-point links between the two sides of a seam.
//!   Their rest length starts at the arranged gap and shrinks to zero
//!   (the "sewing phase", §6), then they stay as stiff links.
//! - **Contacts:** particles against a static body ([`TriangleBvh`]) and the
//!   floor (y = 0), with thickness and position-based Coulomb friction.
//!
//! - **Self-collision:** particles against nearby cloth triangles (any
//!   piece), keeping each particle on the side it started the substep on
//!   (`self_collision.rs`). Off while seams are still closing.
//!
//! Not yet: edge–edge self-contacts, CCD, graph-coloured parallel solving,
//! state remapping after edits (P2.9).

mod self_collision;

use oxy_collision::TriangleBvh;
use oxy_math::{Mat2, Vec2, Vec3};
use self_collision::SelfPair;

/// Solver-level material, in SI units. `oxy-doc` maps fabrics onto it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialParams {
    /// kg/m².
    pub density: f32,
    /// N/m, across the grain.
    pub stretch_weft: f32,
    /// N/m, along the grain.
    pub stretch_warp: f32,
    /// N/m.
    pub shear: f32,
    /// N·m, rigidity when the warp yarns bend (hinge along the weft).
    pub bend_warp: f32,
    /// N·m, rigidity when the weft yarns bend (hinge along the warp).
    pub bend_weft: f32,
    /// 0–1.
    pub buckling_ratio: f32,
    pub friction: f32,
    /// Metres.
    pub thickness: f32,
}

impl Default for MaterialParams {
    fn default() -> Self {
        Self {
            density: 0.18,
            stretch_weft: 60.0,
            stretch_warp: 140.0,
            shear: 12.0,
            bend_warp: 4e-6,
            bend_weft: 3e-6,
            buckling_ratio: 0.15,
            friction: 0.35,
            thickness: 0.002,
        }
    }
}

/// One flat piece of cloth to add to a [`ClothWorld`].
#[derive(Clone, Debug)]
pub struct PatchDesc {
    /// Rest positions (piece-local, metres).
    pub rest: Vec<Vec2>,
    /// Warp direction in rest space, radians from +Y.
    pub grain_angle: f32,
    /// Initial 3D positions (same length as `rest`).
    pub positions: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub material: MaterialParams,
    /// Frozen patches do not move (they still hold seams in place).
    pub frozen: bool,
    /// Creases: mesh edges (patch indices) and the angle in radians the cloth
    /// folds to there. Positive folds towards rest-space +Z, i.e. the side
    /// from which `rest` is seen with x right and y up. Keep within ±170°.
    pub folds: Vec<([u32; 2], f32)>,
}

/// Particles and triangles of one patch inside the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatchRange {
    pub first_particle: u32,
    pub particle_count: u32,
    pub first_triangle: u32,
    pub triangle_count: u32,
}

/// A point along one side of a seam: a particle and its normalised
/// position `s ∈ [0, 1]` along that side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidePoint {
    pub particle: u32,
    pub s: f32,
}

/// Particle `a` sewn to the point `(1 − t)·b + t·c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeamLink {
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub t: f32,
}

/// Pair two seam sides (each sorted by `s`): every point on one side links
/// to the matching point on the other. Works for unequal sample counts (N:M
/// and gathered seams). With `reversed`, side `b` runs backwards.
pub fn pair_sides(a: &[SidePoint], b: &[SidePoint], reversed: bool) -> Vec<SeamLink> {
    let flip = |side: &[SidePoint]| -> Vec<SidePoint> {
        side.iter()
            .rev()
            .map(|p| SidePoint {
                particle: p.particle,
                s: 1.0 - p.s,
            })
            .collect()
    };
    let b: Vec<SidePoint> = if reversed { flip(b) } else { b.to_vec() };
    let mut out = Vec::with_capacity(a.len() + b.len());
    link_onto(a, &b, &mut out);
    link_onto(&b, a, &mut out);
    out
}

fn link_onto(from: &[SidePoint], onto: &[SidePoint], out: &mut Vec<SeamLink>) {
    if onto.is_empty() {
        return;
    }
    for p in from {
        let k = onto.partition_point(|q| q.s <= p.s);
        let link = if k == 0 {
            SeamLink {
                a: p.particle,
                b: onto[0].particle,
                c: onto[0].particle,
                t: 0.0,
            }
        } else if k >= onto.len() {
            let last = onto[onto.len() - 1].particle;
            SeamLink {
                a: p.particle,
                b: last,
                c: last,
                t: 0.0,
            }
        } else {
            let (q0, q1) = (onto[k - 1], onto[k]);
            let span = q1.s - q0.s;
            let t = if span > 1e-9 {
                ((p.s - q0.s) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            SeamLink {
                a: p.particle,
                b: q0.particle,
                c: q1.particle,
                t,
            }
        };
        if link.a != link.b || link.a != link.c {
            out.push(link);
        }
    }
}

/// Global solver settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimSettings {
    pub gravity: Vec3,
    pub substeps: u32,
    /// Velocity damping per second (air and internal friction), 1/s.
    pub damping: f32,
    /// Speed at which seam gaps close during sewing, m/s.
    pub sewing_speed: f32,
    /// Compliance of closed seam links (m/N).
    pub seam_compliance: f32,
    /// Extra distance kept from the body surface, metres (skin offset).
    pub body_offset: f32,
    /// Collide with the floor plane y = 0.
    pub floor: bool,
    /// Hold gravity while seams are still closing, then ramp it in over
    /// this many seconds, so arranged pieces are sewn before they fall.
    pub gravity_ramp: f32,
    /// Speed limit per particle, m/s (a stability guard).
    pub max_speed: f32,
    /// Keep cloth from passing through cloth.
    pub self_collision: bool,
    /// Distance cloth keeps from other cloth, metres.
    pub self_distance: f32,
}

impl Default for SimSettings {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -9.81, 0.0),
            substeps: 10,
            damping: 0.8,
            sewing_speed: 0.6,
            seam_compliance: 1e-8,
            body_offset: 0.003,
            floor: true,
            gravity_ramp: 0.4,
            max_speed: 12.0,
            self_collision: true,
            self_distance: 0.004,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Tri {
    v: [u32; 3],
    dm_inv: Mat2,
    area: f32,
    material: u16,
}

#[derive(Clone, Copy, Debug)]
struct Bend {
    /// Opposite vertices `x1`, `x2`, then the shared edge `x3 → x4`.
    v: [u32; 4],
    /// Current rest angle; moves to `target` at [`FOLD_SPEED`].
    rest_angle: f32,
    /// Authored crease angle, 0 for ordinary cloth.
    target: f32,
    /// Compliance (1 / stiffness), rad²/J.
    compliance: f32,
}

#[derive(Clone, Copy, Debug)]
struct Seam {
    link: SeamLink,
    /// Current rest length; shrinks to zero while sewing.
    rest: f32,
}

/// Counters from the last [`ClothWorld::step`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepStats {
    pub contacts: usize,
    /// Cloth–cloth contacts resolved in the last substep.
    pub self_contacts: usize,
    /// Largest remaining seam gap, metres.
    pub max_seam_gap: f32,
    pub max_speed: f32,
    /// The step produced non-finite values and was rolled back.
    pub rolled_back: bool,
}

/// The simulated cloth: particles, constraints and the body it collides with.
#[derive(Clone, Debug, Default)]
pub struct ClothWorld {
    x: Vec<Vec3>,
    v: Vec<Vec3>,
    x_prev: Vec<Vec3>,
    inv_mass: Vec<f32>,
    /// Inverse mass before pinning/freezing, to restore on unpin.
    free_inv_mass: Vec<f32>,
    pinned: Vec<bool>,
    particle_material: Vec<u16>,
    tris: Vec<Tri>,
    bends: Vec<Bend>,
    seams: Vec<Seam>,
    materials: Vec<MaterialParams>,
    patches: Vec<PatchRange>,
    body: Option<TriangleBvh>,
    drag: Option<(u32, Vec3)>,
    /// Body triangle nearest to each particle at the last full query
    /// (`u32::MAX`: none in range).
    contact_tri: Vec<u32>,
    /// Self-collision neighbourhoods (nearby cloth over mesh edges and seam
    /// links); rebuilt lazily after patches or seams are added.
    rings: Vec<Vec<u32>>,
    rings_stale: bool,
    /// Self-collision candidates from the last refresh.
    self_pairs: Vec<SelfPair>,
    pub settings: SimSettings,
    time: f32,
    /// Seconds since every seam finished closing.
    sewn_for: f32,
    last: StepStats,
}

impl ClothWorld {
    pub fn new(settings: SimSettings) -> Self {
        Self {
            settings,
            ..Self::default()
        }
    }

    /// Add a patch. Returns its index. Triangles with no rest area are skipped.
    pub fn add_patch(&mut self, desc: &PatchDesc) -> usize {
        assert_eq!(desc.rest.len(), desc.positions.len());
        self.rings_stale = true;
        let base = self.x.len() as u32;
        let first_triangle = self.tris.len() as u32;
        let material = self.materials.len() as u16;
        self.materials.push(desc.material);
        let n = desc.rest.len();

        // Rest positions in the grain frame: warp along +Y, weft along +X.
        let rot = Mat2::from_angle(-desc.grain_angle);
        let rest: Vec<Vec2> = desc.rest.iter().map(|p| rot * *p).collect();

        let mut mass = vec![0.0f32; n];
        // Edge (sorted) -> opposite vertex of the first triangle seen on it.
        let mut adjacency: std::collections::HashMap<(u32, u32), u32> =
            std::collections::HashMap::new();
        let folds: std::collections::HashMap<(u32, u32), f32> = desc
            .folds
            .iter()
            .map(|&([a, b], angle)| ((a.min(b), a.max(b)), angle))
            .collect();
        for t in &desc.triangles {
            let [a, b, c] = t.map(|i| rest[i as usize]);
            let dm = Mat2::from_cols(b - a, c - a);
            let det = dm.determinant();
            let area = 0.5 * det.abs();
            if area < 1e-12 {
                continue;
            }
            for &i in t {
                mass[i as usize] += desc.material.density * area / 3.0;
            }
            self.tris.push(Tri {
                v: t.map(|i| i + base),
                dm_inv: dm.inverse(),
                area,
                material,
            });
            for k in 0..3 {
                let (i, j, o) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let key = (i.min(j), i.max(j));
                match adjacency.get(&key) {
                    Some(&other) if other != o => {
                        // Second triangle on this edge: make a hinge.
                        let (e0, e1) = key;
                        let len = (rest[e1 as usize] - rest[e0 as usize]).length();
                        let dir = (rest[e1 as usize] - rest[e0 as usize]) / len.max(1e-9);
                        // Hinge along the weft (x) bends the warp yarns.
                        let kb = desc.material.bend_warp * dir.x * dir.x
                            + desc.material.bend_weft * dir.y * dir.y;
                        let area_o = triangle_area(&rest, other, e0, e1);
                        let area_n = area;
                        let v = [other, o, e0, e1];
                        let fold = folds.get(&key).copied().unwrap_or(0.0);
                        let (mut kb, mut rest_angle, mut target) = (kb, 0.0, 0.0);
                        if fold != 0.0 {
                            kb = kb.max(FOLD_RIGIDITY);
                            target = fold * fold_side(v.map(|i| rest[i as usize]));
                            // Start from the current shape, so a new crease
                            // (or a resumed drape) does not snap.
                            rest_angle = dihedral(v.map(|i| desc.positions[i as usize]))
                                .map_or(0.0, |(angle, _)| angle);
                        }
                        let k_hinge = 6.0 * kb * len * len / (area_o + area_n).max(1e-12);
                        self.bends.push(Bend {
                            v: v.map(|i| i + base),
                            rest_angle,
                            target,
                            compliance: 1.0 / k_hinge.max(1e-12),
                        });
                    }
                    Some(_) => {}
                    None => {
                        adjacency.insert(key, o);
                    }
                }
            }
        }

        for (&m, &p) in mass.iter().zip(&desc.positions) {
            let w = if desc.frozen || m <= 0.0 {
                0.0
            } else {
                1.0 / m
            };
            self.x.push(p);
            self.v.push(Vec3::ZERO);
            self.x_prev.push(p);
            self.inv_mass.push(w);
            self.free_inv_mass.push(w);
            self.pinned.push(false);
            self.particle_material.push(material);
        }
        self.patches.push(PatchRange {
            first_particle: base,
            particle_count: n as u32,
            first_triangle,
            triangle_count: self.tris.len() as u32 - first_triangle,
        });
        self.patches.len() - 1
    }

    /// Sew with the given links (see [`pair_sides`]). Particle indices are
    /// world indices (patch offset added).
    pub fn add_seam_links(&mut self, links: &[SeamLink]) {
        self.rings_stale = true;
        for &link in links {
            let target = self.x[link.b as usize].lerp(self.x[link.c as usize], link.t);
            let gap = (self.x[link.a as usize] - target).length();
            self.seams.push(Seam { link, rest: gap });
        }
    }

    /// Body to collide with (static).
    pub fn set_body(&mut self, body: Option<TriangleBvh>) {
        self.body = body;
    }

    pub fn particle_count(&self) -> usize {
        self.x.len()
    }

    pub fn patches(&self) -> &[PatchRange] {
        &self.patches
    }

    /// Particle velocities in world metres per second.
    pub fn velocities(&self) -> &[Vec3] {
        &self.v
    }

    /// Restore a remeshed patch's velocities (m/s). Fixed particles remain still.
    pub fn restore_motion(&mut self, patch: usize, velocities: &[Vec3]) {
        let range = self.patches[patch];
        assert_eq!(range.particle_count as usize, velocities.len());
        for (i, &v) in velocities.iter().enumerate() {
            let j = range.first_particle as usize + i;
            if self.inv_mass[j] > 0. && v.is_finite() {
                self.v[j] = v;
            }
        }
    }

    /// Seconds since the last seam closed, for restoring the gravity ramp.
    pub fn sewn_for(&self) -> f32 {
        self.sewn_for
    }

    /// Ordered seam links and their remaining closing distances in metres.
    pub fn seam_state(&self) -> impl Iterator<Item = (&SeamLink, f32)> {
        self.seams.iter().map(|s| (&s.link, s.rest))
    }

    /// Resume a freshly built world from positions (m), velocities (m/s),
    /// seam lengths (m) and clocks (s). Validate before changing any particle.
    pub fn restore_state(
        &mut self,
        x: &[Vec3],
        v: &[Vec3],
        rests: &[f32],
        time: f32,
        sewn: f32,
    ) -> bool {
        if x.len() != self.x.len()
            || v.len() != self.v.len()
            || rests.len() != self.seams.len()
            || !(0.0..=1e8).contains(&time)
            || !(0.0..=time).contains(&sewn)
            || rests.iter().any(|r| !(0.0..=1e4).contains(r))
            || x.iter()
                .chain(v)
                .any(|p| !p.is_finite() || p.abs().max_element() > 1e4)
        {
            return false;
        }
        for i in 0..x.len() {
            if !self.pinned[i] {
                self.x[i] = x[i];
            }
            self.v[i] = if self.inv_mass[i] > 0. {
                v[i]
            } else {
                Vec3::ZERO
            };
        }
        self.x_prev.clone_from(&self.x);
        for b in self.bends.iter_mut().filter(|b| b.target != 0.0) {
            if let Some((angle, _)) = dihedral(b.v.map(|i| self.x[i as usize])) {
                b.rest_angle = angle;
            }
        }
        for (s, &rest) in self.seams.iter_mut().zip(rests) {
            s.rest = rest;
        }
        self.time = time;
        self.sewn_for = sewn;
        self.last = StepStats {
            max_seam_gap: self.widest_seam_link().map_or(0., |(_, gap)| gap),
            max_speed: self.v.iter().map(|v| v.length()).fold(0., f32::max),
            ..Default::default()
        };
        true
    }

    /// Keep elapsed time and the gravity ramp across a live rebuild.
    pub fn resume_clock(&mut self, previous: &Self) {
        self.time = previous.time;
        self.sewn_for = previous.sewn_for;
    }

    pub fn positions(&self) -> &[Vec3] {
        &self.x
    }

    /// Triangles of a patch in patch-local indices.
    pub fn patch_triangles(&self, patch: usize) -> Vec<[u32; 3]> {
        let r = self.patches[patch];
        self.tris[r.first_triangle as usize..(r.first_triangle + r.triangle_count) as usize]
            .iter()
            .map(|t| t.v.map(|i| i - r.first_particle))
            .collect()
    }

    pub fn seam_link_count(&self) -> usize {
        self.seams.len()
    }

    pub fn bend_count(&self) -> usize {
        self.bends.len()
    }

    /// Simulated time, seconds.
    pub fn time(&self) -> f32 {
        self.time
    }

    /// The seam link with the largest gap, and the gap in metres.
    pub fn widest_seam_link(&self) -> Option<(SeamLink, f32)> {
        self.seams
            .iter()
            .map(|s| (s.link, self.seam_gap(&s.link)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// `true` while seams are still closing.
    pub fn is_sewing(&self) -> bool {
        self.seams.iter().any(|s| s.rest > 0.0)
    }

    pub fn last_stats(&self) -> StepStats {
        self.last
    }

    /// Hold particle `i` at its current position (or release it).
    pub fn set_pinned(&mut self, i: u32, pinned: bool) {
        let i = i as usize;
        if i < self.x.len() {
            self.pinned[i] = pinned;
            self.inv_mass[i] = if pinned { 0.0 } else { self.free_inv_mass[i] };
            self.v[i] = Vec3::ZERO;
        }
    }

    /// Fix a particle at a world-space target (metres) without residual velocity.
    pub fn pin_at(&mut self, i: u32, target: Vec3) {
        if (i as usize) < self.x.len() && target.is_finite() {
            self.set_pinned(i, true);
            self.x[i as usize] = target;
            self.x_prev[i as usize] = target;
        }
    }

    pub fn is_pinned(&self, i: u32) -> bool {
        self.pinned.get(i as usize).copied().unwrap_or(false)
    }

    pub fn pinned_count(&self) -> usize {
        self.pinned.iter().filter(|p| **p).count()
    }

    /// Pull particle `i` towards `target` (a grab in the viewport), or stop.
    pub fn set_drag(&mut self, drag: Option<(u32, Vec3)>) {
        self.drag = drag.filter(|(i, _)| (*i as usize) < self.x.len());
    }

    /// Nearest particle within `radius` of the ray, by distance along the ray.
    pub fn pick(&self, origin: Vec3, dir: Vec3, radius: f32) -> Option<u32> {
        let dir = dir.normalize_or_zero();
        let mut best: Option<(f32, u32)> = None;
        for (i, p) in self.x.iter().enumerate() {
            let t = (*p - origin).dot(dir);
            if t <= 0.0 {
                continue;
            }
            let d = (*p - (origin + dir * t)).length();
            if d <= radius && best.is_none_or(|(bt, _)| t < bt) {
                best = Some((t, i as u32));
            }
        }
        best.map(|(_, i)| i)
    }

    /// Area-weighted vertex normals of one patch (patch-local order).
    pub fn patch_normals(&self, patch: usize) -> Vec<Vec3> {
        let r = self.patches[patch];
        let base = r.first_particle;
        let mut n = vec![Vec3::ZERO; r.particle_count as usize];
        for t in
            &self.tris[r.first_triangle as usize..(r.first_triangle + r.triangle_count) as usize]
        {
            let [a, b, c] = t.v.map(|i| self.x[i as usize]);
            let fn_ = (b - a).cross(c - a);
            for i in t.v {
                n[(i - base) as usize] += fn_;
            }
        }
        n.into_iter().map(|v| v.normalize_or(Vec3::Y)).collect()
    }

    /// Advance by `dt` seconds.
    pub fn step(&mut self, dt: f32) -> StepStats {
        let substeps = self.settings.substeps.max(1);
        let h = dt / substeps as f32;
        let backup = (self.x.clone(), self.v.clone());
        let mut stats = StepStats::default();

        self.turn_creases(dt);
        // Sewing: close seam gaps at a fixed speed.
        let shrink = self.settings.sewing_speed * dt;
        let mut sewing = false;
        for s in &mut self.seams {
            s.rest = (s.rest - shrink).max(0.0);
            sewing |= s.rest > 0.0;
        }
        self.sewn_for = if sewing { 0.0 } else { self.sewn_for + dt };
        let ramp = self.settings.gravity_ramp;
        let gravity_scale = if ramp > 0.0 {
            (self.sewn_for / ramp).min(1.0)
        } else {
            1.0
        };

        for sub in 0..substeps {
            self.predict(h, gravity_scale);
            if sub % CONTACT_REFRESH == 0 {
                self.refresh_contacts();
            }
            if sub % SELF_REFRESH == 0 {
                self.refresh_self_pairs();
            }
            self.solve_membrane(h);
            self.solve_bending(h);
            self.solve_seams(h);
            self.solve_drag();
            stats.contacts = self.solve_contacts(true);
            // A second seam pass so friction cannot hold a seam open, then a
            // projection-only contact pass so it cannot pull cloth inside.
            self.solve_seams(h);
            stats.self_contacts = self.solve_self(h);
            self.solve_contacts(false);
            self.update_velocities(h);
        }
        self.time += dt;

        let finite = self.x.iter().all(|p| p.is_finite());
        if !finite {
            self.x = backup.0;
            self.v = backup.1.iter().map(|_| Vec3::ZERO).collect();
            self.x_prev.clone_from(&self.x);
            stats.rolled_back = true;
        }
        stats.max_speed = self.v.iter().map(|v| v.length()).fold(0.0, f32::max);
        stats.max_seam_gap = self
            .seams
            .iter()
            .map(|s| self.seam_gap(&s.link))
            .fold(0.0, f32::max);
        self.last = stats;
        stats
    }

    /// Move crease rest angles towards their targets.
    fn turn_creases(&mut self, dt: f32) {
        let turn = FOLD_SPEED * dt;
        for bi in 0..self.bends.len() {
            let b = self.bends[bi];
            if b.target == 0.0 {
                continue;
            }
            let Some((angle, _)) = dihedral(b.v.map(|i| self.x[i as usize])) else {
                continue;
            };
            let next = b.rest_angle + (b.target - b.rest_angle).clamp(-turn, turn);
            // Stay near the actual angle, which bounds the torque.
            self.bends[bi].rest_angle = next.clamp(angle - FOLD_LAG, angle + FOLD_LAG);
        }
    }

    fn seam_gap(&self, l: &SeamLink) -> f32 {
        let target = self.x[l.b as usize].lerp(self.x[l.c as usize], l.t);
        (self.x[l.a as usize] - target).length()
    }

    fn predict(&mut self, h: f32, gravity_scale: f32) {
        let g = self.settings.gravity * gravity_scale;
        let damp = 1.0 / (1.0 + self.settings.damping * h);
        for i in 0..self.x.len() {
            self.x_prev[i] = self.x[i];
            if self.inv_mass[i] == 0.0 {
                continue;
            }
            self.v[i] = (self.v[i] + g * h) * damp;
            self.x[i] += self.v[i] * h;
        }
    }

    fn update_velocities(&mut self, h: f32) {
        let max = self.settings.max_speed;
        for i in 0..self.x.len() {
            if self.inv_mass[i] == 0.0 {
                self.v[i] = Vec3::ZERO;
                continue;
            }
            let v = (self.x[i] - self.x_prev[i]) / h;
            self.v[i] = v.clamp_length_max(max);
        }
    }

    /// Apply one XPBD constraint with gradients `g` on particles `idx`.
    fn apply<const N: usize>(&mut self, idx: [u32; N], c: f32, g: [Vec3; N], alpha: f32) {
        let mut denom = alpha;
        for k in 0..N {
            denom += self.inv_mass[idx[k] as usize] * g[k].length_squared();
        }
        if denom <= 1e-20 {
            return;
        }
        let dl = -c / denom;
        for k in 0..N {
            let i = idx[k] as usize;
            self.x[i] += g[k] * (self.inv_mass[i] * dl);
        }
    }

    fn solve_membrane(&mut self, h: f32) {
        let h2 = h * h;
        for ti in 0..self.tris.len() {
            let t = self.tris[ti];
            let m = self.materials[t.material as usize];
            let [i0, i1, i2] = t.v;
            let d = t.dm_inv;
            // Stretch rows: weft (column 0 of F), then warp (column 1).
            for (col, k) in [(0usize, m.stretch_weft), (1, m.stretch_warp)] {
                let (x0, x1, x2) = (
                    self.x[i0 as usize],
                    self.x[i1 as usize],
                    self.x[i2 as usize],
                );
                let (a, b) = (d.col(col).x, d.col(col).y);
                let f = (x1 - x0) * a + (x2 - x0) * b;
                let len = f.length();
                if len < 1e-9 {
                    continue;
                }
                let c = len - 1.0;
                let stiff = if c < 0.0 { k * m.buckling_ratio } else { k };
                let n = f / len;
                let alpha = 1.0 / (stiff * t.area).max(1e-12) / h2;
                self.apply(t.v, c, [-n * (a + b), n * a, n * b], alpha);
            }
            // Shear: f1 · f2.
            let (x0, x1, x2) = (
                self.x[i0 as usize],
                self.x[i1 as usize],
                self.x[i2 as usize],
            );
            let (e1, e2) = (x1 - x0, x2 - x0);
            let f1 = e1 * d.x_axis.x + e2 * d.x_axis.y;
            let f2 = e1 * d.y_axis.x + e2 * d.y_axis.y;
            let c = f1.dot(f2);
            let g1 = f2 * d.x_axis.x + f1 * d.y_axis.x;
            let g2 = f2 * d.x_axis.y + f1 * d.y_axis.y;
            let alpha = 1.0 / (m.shear * t.area).max(1e-12) / h2;
            self.apply(t.v, c, [-(g1 + g2), g1, g2], alpha);
        }
    }

    fn solve_bending(&mut self, h: f32) {
        let h2 = h * h;
        for bi in 0..self.bends.len() {
            let b = self.bends[bi];
            let p = b.v.map(|i| self.x[i as usize]);
            let Some((theta, g)) = dihedral(p) else {
                continue;
            };
            let mut c = theta - b.rest_angle;
            // Keep the error in (−π, π].
            if c > std::f32::consts::PI {
                c -= std::f32::consts::TAU;
            } else if c < -std::f32::consts::PI {
                c += std::f32::consts::TAU;
            }
            self.apply(b.v, c, g, b.compliance / h2);
        }
    }

    fn solve_seams(&mut self, h: f32) {
        let alpha = self.settings.seam_compliance / (h * h);
        for si in 0..self.seams.len() {
            let Seam { link: l, rest } = self.seams[si];
            let target = self.x[l.b as usize].lerp(self.x[l.c as usize], l.t);
            let d = self.x[l.a as usize] - target;
            let len = d.length();
            if len <= rest || len < 1e-9 {
                continue;
            }
            let n = d / len;
            let c = len - rest;
            if l.b == l.c {
                self.apply([l.a, l.b], c, [n, -n], alpha);
            } else {
                self.apply([l.a, l.b, l.c], c, [n, -n * (1.0 - l.t), -n * l.t], alpha);
            }
        }
    }

    fn solve_drag(&mut self) {
        if let Some((i, target)) = self.drag {
            let i = i as usize;
            if self.inv_mass[i] > 0.0 {
                self.x[i] = self.x[i].lerp(target, 0.35);
            }
        }
    }

    /// Cloth–cloth candidates near each particle. Also while sewing: panels
    /// placed folded have layers that would otherwise slip through each other
    /// as their seams close.
    fn refresh_self_pairs(&mut self) {
        self.self_pairs.clear();
        if !self.settings.self_collision || self.tris.is_empty() {
            return;
        }
        let tris: Vec<[u32; 3]> = self.tris.iter().map(|t| t.v).collect();
        if self.rings_stale || self.rings.len() != self.x.len() {
            let mut edges: Vec<(u32, u32, f32)> =
                Vec::with_capacity(tris.len() * 3 + self.seams.len() * 2);
            for t in &self.tris {
                let rest = t.dm_inv.inverse();
                let (ab, ac) = (rest.x_axis, rest.y_axis);
                let [a, b, c] = t.v;
                edges.extend([
                    (a, b, ab.length()),
                    (b, c, (ac - ab).length()),
                    (c, a, ac.length()),
                ]);
            }
            for s in &self.seams {
                edges.extend([(s.link.a, s.link.b, 0.0), (s.link.a, s.link.c, 0.0)]);
            }
            self.rings = self_collision::neighbourhoods(
                self.x.len(),
                &edges,
                SELF_RING_DEPTH,
                SELF_NEAR * self.settings.self_distance,
            );
            self.rings_stale = false;
        }
        let active: Vec<bool> = self.inv_mass.iter().map(|w| *w > 0.0).collect();
        // Reach covers the contact distance plus motion until the next refresh
        // (see SELF_REFRESH).
        let reach = 2.0 * self.settings.self_distance + 0.004;
        self.self_pairs =
            self_collision::find_pairs(&self.x, &self.x_prev, &tris, &active, &self.rings, reach);
    }

    /// Push particles out to `self_distance` on their side of nearby triangles.
    ///
    /// Motion of this substep into the gap is undone in full. Cloth that was
    /// already too close when the substep began separates at no more than
    /// [`SELF_SEPARATION`]: closing the whole overlap at once would throw the
    /// layers apart at several m/s, which folded cloth never recovers from.
    fn solve_self(&mut self, h: f32) -> usize {
        let d0 = self.settings.self_distance;
        let mut count = 0;
        for k in 0..self.self_pairs.len() {
            let SelfPair {
                particle,
                triangle,
                side,
            } = self.self_pairs[k];
            let t = self.tris[triangle as usize].v;
            let p = particle as usize;
            let [a, b, c] = t.map(|i| self.x[i as usize]);
            let n = (b - a).cross(c - a);
            let len = n.length();
            if len < 1e-12 {
                continue;
            }
            let n = n / len * side;
            let q = oxy_collision::closest_point_on_triangle(self.x[p], a, b, c);
            let dist = (self.x[p] - q).dot(n);
            if dist >= d0 {
                continue;
            }
            let w = self_collision::barycentric(q, a, b, c);
            let wp = self.inv_mass[p];
            let wt = t.map(|i| self.inv_mass[i as usize]);
            let denom = wp + (0..3).map(|j| wt[j] * w[j] * w[j]).sum::<f32>();
            if denom <= 1e-12 {
                continue;
            }
            let start = {
                let [a, b, c] = t.map(|i| self.x_prev[i as usize]);
                (self.x_prev[p] - (a * w[0] + b * w[1] + c * w[2])).dot(n)
            };
            let close = (d0 - start).clamp(0.0, d0 - dist);
            let ease = close.min(SELF_SEPARATION * h);
            let delta = (d0 - dist - close + ease) / denom;
            self.x[p] += n * (delta * wp);
            for j in 0..3 {
                let i = t[j] as usize;
                self.x[i] -= n * (delta * wt[j] * w[j]);
            }
            count += 1;
        }
        count
    }

    /// Find the nearest body triangle of every particle (broad + narrow phase).
    fn refresh_contacts(&mut self) {
        self.contact_tri.resize(self.x.len(), u32::MAX);
        let Some(body) = &self.body else {
            self.contact_tri.fill(u32::MAX);
            return;
        };
        for i in 0..self.x.len() {
            let m = self.materials[self.particle_material[i] as usize];
            let radius = m.thickness + self.settings.body_offset + CONTACT_SEARCH;
            self.contact_tri[i] = body
                .closest_point(self.x[i], radius)
                .map_or(u32::MAX, |c| c.triangle);
        }
    }

    fn solve_contacts(&mut self, friction: bool) -> usize {
        let mut contacts = 0;
        let offset = self.settings.body_offset;
        for i in 0..self.x.len() {
            if self.inv_mass[i] == 0.0 {
                continue;
            }
            let m = self.materials[self.particle_material[i] as usize];
            let gap = m.thickness + offset;
            let mut p = self.x[i];
            let mut touched = None;
            let cached = self.contact_tri.get(i).copied().unwrap_or(u32::MAX);
            if let (Some(body), true) = (&self.body, cached != u32::MAX) {
                // The cached triangle was found by a search beyond the gap, so
                // particles that crossed the surface (or were pulled in by a
                // seam) are pushed back out through the nearest face.
                let hit = body
                    .closest_on_triangle(cached, p)
                    // Off the cached face (past an edge or corner) its normal
                    // says nothing about inside/outside: search again.
                    .filter(|c| (p - c.point).dot(c.face_normal).abs() >= 0.995 * c.distance)
                    .or_else(|| body.closest_point(p, gap + CONTACT_SEARCH));
                if let Some(hit) = hit {
                    let sd = hit.signed_distance(p);
                    if sd < gap {
                        let n = hit.push_direction(p);
                        let depth = gap - sd;
                        p = hit.point + n * gap;
                        touched = Some((n, depth));
                    }
                }
            }
            if self.settings.floor && p.y < m.thickness {
                let depth = m.thickness - p.y;
                p.y = m.thickness;
                touched = Some((Vec3::Y, depth));
            }
            if let Some((n, depth)) = touched {
                contacts += 1;
                if !friction {
                    self.x[i] = p;
                    continue;
                }
                // Position-based Coulomb friction on the substep displacement.
                let dx = p - self.x_prev[i];
                let tangential = dx - n * dx.dot(n);
                let tl = tangential.length();
                let limit = m.friction * depth;
                if tl <= limit {
                    p -= tangential;
                } else if tl > 1e-12 {
                    p -= tangential * (limit / tl);
                }
                self.x[i] = p;
            }
        }
        contacts
    }
}

/// How far inside or outside the body (beyond the contact gap) particles are
/// looked for, metres.
const CONTACT_SEARCH: f32 = 0.06;
/// Substeps between full contact queries; in between, each particle is
/// tested against its cached nearest triangle.
const CONTACT_REFRESH: u32 = 3;
/// Substeps between self-collision searches. The search reach covers the
/// contact distance plus about 8 mm of motion (1 m/s over 5 substeps of a
/// 1/60 s step).
const SELF_REFRESH: u32 = 5;
/// Hops over mesh edges and seam links within which cloth does not
/// self-collide (see `self_collision::neighbourhoods`).
const SELF_RING_DEPTH: usize = 2;
/// Cloth within this many `self_distance`s along the surface does not
/// self-collide either: the two sides of a 165° crease are closer than
/// `self_distance` for 1 / sin(7.5°) = 7.7 times that length.
const SELF_NEAR: f32 = 8.0;
/// How fast cloth that already overlaps separates, m/s.
const SELF_SEPARATION: f32 = 0.2;

/// How fast creases turn to their angle, rad/s.
const FOLD_SPEED: f32 = 3.0;
/// A crease pulls at most as if it were this far (radians) from its angle, so
/// one that cannot turn gives way instead of tearing seams open.
const FOLD_LAG: f32 = 0.5;
/// Bending rigidity of a crease, N·m. Stiff enough that a pressed fold keeps
/// its angle within 4% under a 12 cm jersey flap (see the crease test).
const FOLD_RIGIDITY: f32 = 5e-4;

/// Sign of [`dihedral`] when both wings `[x1, x2]` of the hinge
/// `[x1, x2, x3, x4]` lift towards rest-space +Z.
fn fold_side(rest: [Vec2; 4]) -> f32 {
    let lift = 0.1 * (rest[3] - rest[2]).length();
    let p = [lift, lift, 0.0, 0.0];
    let hinge = std::array::from_fn(|i| rest[i].extend(p[i]));
    dihedral(hinge).map_or(1.0, |(angle, _)| angle.signum())
}

fn triangle_area(rest: &[Vec2], a: u32, b: u32, c: u32) -> f32 {
    let (a, b, c) = (rest[a as usize], rest[b as usize], rest[c as usize]);
    0.5 * (b - a).perp_dot(c - a).abs()
}

/// Dihedral angle of the hinge `[x1, x2, x3, x4]` (opposite vertices, then
/// the shared edge) and its gradient (Bridson, Marino, Fedkiw 2003). Flat is
/// 0. `None` for degenerate triangles.
pub fn dihedral(p: [Vec3; 4]) -> Option<(f32, [Vec3; 4])> {
    let [x1, x2, x3, x4] = p;
    let e = x4 - x3;
    let el = e.length();
    let n1 = (x1 - x3).cross(x1 - x4);
    let n2 = (x2 - x4).cross(x2 - x3);
    let (l1, l2) = (n1.length_squared(), n2.length_squared());
    if el < 1e-9 || l1 < 1e-18 || l2 < 1e-18 {
        return None;
    }
    let (nh1, nh2) = (n1 / l1.sqrt(), n2 / l2.sqrt());
    let eh = e / el;
    let sin = nh1.cross(nh2).dot(eh);
    let cos = nh1.dot(nh2);
    let theta = sin.atan2(cos);
    let (a1, a2) = (n1 / l1, n2 / l2);
    let u1 = a1 * el;
    let u2 = a2 * el;
    let u3 = a1 * ((x1 - x4).dot(eh)) + a2 * ((x2 - x4).dot(eh));
    let u4 = -(a1 * ((x1 - x3).dot(eh))) - a2 * ((x2 - x3).dot(eh));
    // With this angle convention the gradient is −u (checked by finite
    // differences in the tests).
    Some((theta, [-u1, -u2, -u3, -u4]))
}

#[cfg(test)]
mod tests;
