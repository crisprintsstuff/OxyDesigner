# Cloth Simulation Design

This document specifies the `oxy-sim`, `oxy-collision` and `oxy-sim-gpu` design.
All methods come from publicly available academic literature, listed in §13.

**Implemented so far** (`oxy-sim`, `oxy-collision`, `oxy_doc::drape`):
§3 substepped XPBD (serial, one iteration), §4.1 membrane rows with
buckling, §4.2 dihedral bending, §6 sewing with progressive closure,
§7 cylinder/plane arrangement (with a tilted axis for limbs), §8.1 particle–body contacts against a
triangle BVH plus the floor, §8.2 vertex–face self-collision (spatial hash,
side kept from the substep start, two-hop topology exclusion across seams,
off while sewing), pins and drag. Gravity is held while seams close and
then ramps in. Not yet: edge–edge self-contacts, layer ordering, CCD,
intersection recovery, SDFs, graph colouring, nonlinear stretch,
attach/tack, remapping (§9).

## 1. Requirements

| Requirement | Target |
|-------------|--------|
| Interactive draping | 10k–30k particles at ≥ 30 steps/s on CPU (8 cores) |
| Final-quality draping | 100k+ particles, GPU path ≥ 5× CPU |
| Stability | No explosions at default settings; graceful recovery |
| Collision | No visible tunnelling through the avatar or through itself at default settings |
| Anisotropy | Independent warp, weft and shear (bias) behaviour |
| Controllability | Pins, drag, freeze, fold angles, shrinkage, pressure, sewing |
| Determinism | Bit-identical replay in deterministic mode |

## 2. Discretisation

- Each pattern piece is triangulated in its **2D rest space**
  ([PATTERN_SYSTEM.md](PATTERN_SYSTEM.md) §6). Rest-space coordinates give us
  the reference shape, the warp/weft axes (from the grainline) and the UVs.
- Particles = mesh vertices. Mass = fabric areal density × ⅓ of incident
  triangle areas (lumped).
- Seam lines are resampled so both sides have matching vertex
  parameterisations wherever possible (§6).
- Internal lines are embedded as constrained edges (needed for folds).

### 2.1 State layout (SoA)

```rust
pub struct ClothState {
    pub x: Vec<Vec3A>,        // positions
    pub v: Vec<Vec3A>,        // velocities
    pub x_prev: Vec<Vec3A>,   // substep start positions
    pub inv_mass: Vec<f32>,   // 0 = pinned / frozen
    pub piece: Vec<u16>,      // owning piece index
    pub layer: Vec<u8>,       // collision layer
}

pub struct ClothTopology {
    pub tris: Vec<[u32; 3]>,
    pub tri_rest: Vec<Mat2>,            // inverse rest-shape matrix Dm^-1 (2D)
    pub tri_area: Vec<f32>,
    pub tri_material: Vec<u16>,
    pub bend_pairs: Vec<[u32; 4]>,      // edge-adjacent triangle pairs
    pub bend_rest_angle: Vec<f32>,      // fold angles, 0 for flat
    pub edges: Vec<[u32; 2]>,
}
```

## 3. Solver: XPBD with substepping

Choice: **Extended Position-Based Dynamics (XPBD)** with many small substeps
and a single constraint iteration per substep ("small steps"). See ADR-0003.
Reasons: unconditionally stable, stiffness independent of iteration count,
simple to parallelise and to port to the GPU, and it handles hard
constraints (seams, pins, contacts) uniformly.

```
for each frame (dt_frame):
    for s in 0..substeps:                  // default 10–20
        h = dt_frame / substeps
        apply external forces (gravity, wind, pressure, drag)   -> v
        x_prev = x; x += h * v             // predict
        refresh collision candidates every k substeps (broad phase)
        reset lambdas
        for it in 0..iterations:           // default 1
            solve membrane constraints     (graph-coloured, parallel)
            solve bending constraints      (graph-coloured, parallel)
            solve seam / attachment constraints
            solve contact constraints (body, then self)
        v = (x - x_prev) / h
        apply friction & damping (velocity pass)
```

### 3.1 Parallelisation

- Constraints are **graph-coloured** at build time (greedy colouring over
  shared particles). Each colour is solved with `rayon::par_iter` and no
  atomics. Colour order is fixed, so results are deterministic.
- Contacts change every step. They are solved Jacobi-style with averaging
  (accumulate Δx and counts, then apply), which is deterministic because the
  accumulation order is fixed per particle.

### 3.2 Alternative solvers (kept behind a trait)

```rust
pub trait Integrator: Send {
    fn step(&mut self, world: &mut ClothWorld, dt: f32);
}
```

Phase 7 may add a **Projective Dynamics** or **implicit Newton (Baraff–Witkin
style)** integrator for very stiff materials such as leather and denim, if XPBD
quality is not good enough. The trait keeps this an internal swap.

## 4. Material model

### 4.1 Membrane (in-plane)

We use a triangle-based anisotropic **StVK / orthotropic** energy expressed in
the warp/weft frame. For each triangle the deformation gradient is
`F = Ds · Dm⁻¹` (3×2), where `Ds` holds the current edge vectors. The Green
strain is `E = ½(FᵀF − I)` (2×2):

- `E_uu`: weft strain, stiffness `k_weft`
- `E_vv`: warp strain, stiffness `k_warp`
- `E_uv`: shear strain, stiffness `k_shear`

In XPBD each triangle contributes three scalar constraints `C_uu, C_vv, C_uv`
with compliance `α = 1 / (k · area)`. Rest frames are rotated by the piece's
grainline angle, so bias-cut pieces behave correctly.

**Buckling / compression:** real fabric buckles out of plane rather than
compressing. Compressive strain uses a reduced stiffness (`k · buckling_ratio`),
so fine wrinkles form through bending instead of in-plane compression.

**Nonlinear stretch:** optional piecewise-linear stress–strain curve per axis
(a "stiffening" curve that captures yarn straightening, then locking).

### 4.2 Bending

Dihedral-angle constraint per interior edge, with an optional rest angle:

- `C = θ − θ_rest`, compliance from the bending stiffness scaled by
  `|e|² / (A₁ + A₂)` so behaviour is consistent across mesh resolutions.
- Anisotropic bending: stiffness interpolated between `bend_warp` and
  `bend_weft` from the edge direction in rest space.
- Fold lines set `θ_rest` (signed fold angle, positive outwards, at most
  170°) and raise the bending rigidity to at least 5·10⁻⁴ N·m, which holds a
  12 cm jersey flap within 4% of its angle. `θ_rest` turns at 3 rad/s and stays
  within 0.5 rad of the actual angle: a crease that is held up pulls with a
  bounded torque instead of tearing seams open.
- For robustness on near-flat configurations we use a quadratic isometric
  bending formulation for flat rest states and the dihedral form only when
  `θ_rest ≠ 0`.

### 4.3 Damping, friction, air

- Rayleigh-like internal damping on relative velocities along edges
  (`internal_damping`).
- Coulomb friction at contacts (static/dynamic) applied in the velocity pass.
- Simple aerodynamic drag/lift per triangle (normal-direction drag
  coefficient), used for wind.

### 4.4 Fabric parameter set (`oxy-material`)

| Parameter | Unit | Solver use |
|-----------|------|-----------|
| `density` | g/m² | mass |
| `stretch_weft`, `stretch_warp` | N/m | membrane compliance |
| `shear` | N/m | membrane compliance |
| `bend_weft`, `bend_warp` | μN·m | bending compliance |
| `buckling_ratio` | 0–1 | compressive stiffness scaling |
| `buckling_stiffness` | 0–1 | bending boost near buckling |
| `internal_damping` | 0–1 | damping |
| `friction` | coefficient | contacts |
| `thickness` | mm | collision offset & render thickness |
| `shrink_weft`, `shrink_warp` | % | rest-shape scale |
| `pressure` | Pa | inflation force |
| `stretch_curve_*` | strain → stress table | optional nonlinearity |

User-facing sliders (0–100) map to these physical values through documented
curves in `oxy-material::ui_map`. Presets (cotton jersey, denim, silk charmeuse,
leather, wool suiting, ...) are **authored by the project** from literature
ranges (e.g. KES-F/FAST measurement studies), not copied from any product.

## 5. Constraints catalogue

| Constraint | Purpose |
|-----------|---------|
| `Membrane` (3 rows / tri) | stretch & shear |
| `Bend` | bending & folds |
| `Seam` | sewing, zero rest length between paired particles/points (§6) |
| `Pin` | particle → world position (with optional compliance) |
| `Attach` | particle → avatar surface point (barycentric, follows animation) |
| `Tack` | particle → particle (any pieces) |
| `Drag` | particle → cursor ray target (soft, temporary) |
| `Contact` | non-penetration with body / self |
| `Rigid` | trims: particle group shape matching (buttons, zipper pulls) |
| `Volume` (optional) | pressure / stuffed items |

## 6. Sewing

1. **Seam definition** (pattern level): ordered pairs of edge segments
   `(A[t0..t1], B[s0..s1])`, possibly N:M (several segments per side).
   Direction flag for reversed seams.
2. **Parameter matching:** each side is parameterised by normalised arc length,
   shifted so that matched notches get equal parameters. Notches are mesh
   vertices, so they are sewn vertex to vertex.
   Mesh generation inserts vertices on both sides at matching parameters
   (union of both samplings, within particle-distance tolerance), so seams
   become vertex-to-vertex pairs. Where counts cannot match (N:M or
   gathering), a vertex pairs with a point on the opposite polyline
   (vertex-to-edge, barycentric).
3. **Sewing phase:** seam constraints start with rest length equal to the
   initial 3D gap and shrink to 0 over a configurable time (or use high
   compliance that decreases), with an elevated damping during closing. This
   pulls arranged pieces together smoothly instead of violently.
4. **Merged state:** once a seam is closed, we keep it as a stiff
   constraint (not a topological merge). This keeps 2D↔3D mapping trivial and
   allows seam angle / seam stiffness settings and re-opening on edit.
5. **Seam properties:** fold angle across the seam (e.g. turned seams,
   piping), seam stiffness, seam allowance thickness (rendering), gathering
   ratio (one side length / other side length).

## 7. Arrangement (initial placement)

- Avatars define **placement anchors** (named points with a local frame and a
  body-part bounding shape: cylinder for limbs/torso, plane for flat
  placement).
- Placing a piece on an anchor maps its 2D outline onto the anchor shape:
  - plane: rigid transform plus offset along normal
  - cylinder: wrap 2D x-coordinate around the cylinder (arc length preserving)
    at a radius = body radius + clearance
- Anchors are derived from the body (`oxy_avatar::Body`). Joint landmarks give
  each part an axis; slicing the mesh across it gives the part's radius and
  the body's girths. A girth is the length of the slice's convex hull, as a
  tape spans hollows. The chest is the widest girth up to the armpits; in a
  T-pose the raised arms pull the outline out: it read 9 cm more than in an
  A-pose on the body we tested.
- A new body moves each piece from its nearest part on the old body to the
  same part on the new one, keeping clearance and distance from the part's
  top (`oxy_doc::fitting`). *Hang from* places a piece at the top of a part.
  Sleeves and one-piece legs face outwards and close at the underarm or
  inseam.
- Pieces start with `x = wrapped rest positions`, `v = 0`.
- Panels with straight creases that split them start folded
  (`oxy_doc::fold`): each flat region hinges rigidly on its neighbour, starting
  from the largest. Turning up a cuff that is already a closed tube would have
  to stretch its rim, so an angle changed on a live drape turns only as far as
  the cloth allows until the drape is reset. Curved creases and creases that
  end inside the panel are bent by the solver.
- Self-collision is on during sewing, so folded layers cannot slip through
  each other as their seams close.

## 8. Collision

### 8.1 Bodies (avatar, rigid props)

- **Broad phase:** BVH over body triangles (SAH build; refit per frame for
  skinned bodies). For static poses we also bake a narrow-band **SDF** (sparse
  grid, ~3–5 mm voxels) for O(1) queries.
- **Narrow phase:** for each cloth particle, closest point on the body within
  `thickness + margin`. A contact constraint pushes the particle to
  `surface + thickness` along the surface normal. Cloth triangles vs. body
  vertices are also tested (catches sharp features like fingers).
- **Robustness:** a CCD fallback (vertex-triangle and edge-edge
  continuous tests between `x_prev` and `x`) runs on particles flagged by
  large motion or by a failed discrete test.
- Collision-mesh options: offset (skin thickness), friction, per-body-part
  enable.

### 8.2 Self & cloth-cloth collision

- **Broad phase:** uniform spatial hash (cell = 2 × thickness) rebuilt every
  `k` substeps with parallel counting sort. Candidate pairs: vertex–triangle
  and edge–edge within the query radius, excluding topological neighbours.
- **Narrow phase:** proximity constraints keep a minimum distance
  (`thickness`) with the side determined from the pre-step configuration
  (or the layer order), so cloth does not get stuck inside.
- **Neighbours:** a particle ignores triangles within two mesh edges or
  8 × `self_distance` along the cloth (seam links count as zero length). The
  sides of a 165° crease are closer than `self_distance` for 7.7 times that
  length, so contacts there would fight the fold.
- **Overlaps** present at the start of a substep separate at no more than
  0.2 m/s; motion into contact is undone in full.
- **Layering:** each piece has a layer index. On contact between different
  layers, the higher layer is always pushed outward relative to the lower
  one. This resolves inner/outer garments robustly.
- **Intersection recovery:** a periodic global intersection analysis (in the
  spirit of "untangling cloth" techniques) detects intersecting regions and
  applies a corrective force toward a consistent side.

## 9. Live edits and state remapping

The worker rebuilds from its last complete world. It reuses unchanged
piece meshes and resamples both sides after sewing edits. A piece with the
same placement and rest vertices keeps its positions and velocities exactly.
A different placement or orientation starts that piece from arrangement.
Reset drape starts a fresh world. Live rebuilds retain the simulation clock.

For a changed mesh, `oxy_mesh::BaryMap` indexes the previous triangles of
that piece in a 2D bounding box tree. Each new material point samples 3D
position and velocity using barycentric weights in the old rest triangle.
For added fabric, the nearest boundary supplies velocity. Extend position
along the triangle tangent by at most the added rest distance. Four passes
relax edge lengths, moving only the new material. Rebuild seam links from
the authored edges and apply pin targets after transfer.

Moving vertices or reshaping an edge carries its boundary pins by fractional
arc length in the same undo step. Interior pins retain local coordinates.
A pin binds to the nearest rest vertex within 1.5 particle spacings, holds
its world target and zeros velocity. A distant pin, a second pin on an
occupied vertex or a pin on an unmeshable panel stays in the document and
is reported for repair. Excluded panels keep their pins dormant. Pin-only
edits update the running world directly.

## 10. Special effects

| Feature | Implementation |
|---------|---------------|
| Freeze | `inv_mass = 0` for the piece; it still acts as a collider |
| Strengthen / fusible | material override with higher bending/stretch |
| Shrinkage | scale rest shape (`Dm`) by `(1 − shrink)` per axis |
| Pressure | per-triangle normal force `p · area`; volume constraint for closed shapes |
| Elastic | seam or line with rest length × ratio and lower stiffness |
| Gathering | seam with length ratio > 1 → distributed vertex-to-edge pairing |
| Wind | global/field force with turbulence noise, aerodynamic model §4.3 |

## 11. GPU solver (`oxy-sim-gpu`, Phase 6)

- Same data model uploaded into storage buffers. WGSL kernels: predict,
  membrane (per colour), bending (per colour), seams, spatial hash build
  (counting sort/prefix sum), contacts (Jacobi with atomic float emulation via
  fixed-point `atomicAdd` on i32 for determinism), velocity update, normals.
- Body SDF stored in a 3D texture (sparse brick map later).
- Positions buffer shared with the renderer (no read-back in interactive mode).
- Validation: a CPU/GPU equivalence test suite checks trajectories within
  tolerance on standard scenes.

## 12. Diagnostics

- Per-step timing breakdown (`tracing` spans), constraint residuals, energy,
  max velocity, contact counts.
- Debug views: strain map (per axis), stress, contact points, colouring,
  seam residuals, intersection highlights.

## 13. References (public literature)

- Baraff, Witkin — *Large Steps in Cloth Simulation*, SIGGRAPH 1998.
- Bridson, Fedkiw, Anderson — *Robust Treatment of Collisions, Contact and
  Friction for Cloth Animation*, SIGGRAPH 2002.
- Bridson, Marino, Fedkiw — *Simulation of Clothing with Folds and Wrinkles*,
  SCA 2003.
- Volino, Magnenat-Thalmann et al. — *A Simple Approach to Nonlinear Tensile
  Stiffness for Accurate Cloth Simulation*, ACM TOG 2009.
- Bergou, Wardetzky, Harmon, Zorin, Grinspun — *A Quadratic Bending Model for
  Inextensible Surfaces*, SGP 2006.
- Müller, Heidelberger, Hennix, Ratcliff — *Position Based Dynamics*, 2007.
- Macklin, Müller, Chentanez — *XPBD: Position-Based Simulation of Compliant
  Constrained Dynamics*, MIG 2016.
- Macklin, Storey, Lu, Terdiman, Chentanez, Jeschke, Müller — *Small Steps in
  Physics Simulation*, SCA 2019.
- Bouaziz, Martin, Liu, Kavan, Pauly — *Projective Dynamics*, SIGGRAPH 2014.
- Baraff, Witkin, Kass — *Untangling Cloth*, SIGGRAPH 2003.
- Narain, Samii, O'Brien — *Adaptive Anisotropic Remeshing for Cloth
  Simulation*, SIGGRAPH Asia 2012.
- Harmon, Vouga, Tamstorf, Grinspun — *Robust Treatment of Simultaneous
  Collisions*, SIGGRAPH 2008.
- Teschner et al. — *Optimized Spatial Hashing for Collision Detection of
  Deformable Objects*, VMV 2003.
- Wang, et al. — *Data-Driven Elastic Models for Cloth*, SIGGRAPH 2011
  (material measurement).
- Kawabata — *The Standardization and Analysis of Hand Evaluation* (KES-F),
  1980 (fabric parameter ranges).
