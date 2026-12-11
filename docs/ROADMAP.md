# OxyDesigner Roadmap

This roadmap splits the project into eight phases. Each phase ends at a
milestone with exit criteria you can demo. The detailed task breakdown lives in
[`IMPLEMENTATION_PLAN.md`](IMPLEMENTATION_PLAN.md).

## Current status

*Last updated: 2026-12-10 (background drape and project switching).*

- **Phase 0:** done except docking, preferences and the `tracy` feature.
- **Phase 1:** model, commands, project I/O, drafting tools, snapping and
  meshing are in; advanced drafting (P1.5) and pattern export (P1.7/P1.8)
  are open.
- **Phase 2 (started):** an XPBD solver with anisotropic membrane, dihedral
  bending, progressive sewing, pins, drag and body/floor contacts with
  friction, vertex–face self-collision, fabric presets, cylinder/plane
  arrangement, and `oxy-cli drape` for headless runs. Missing: edge–edge
  self-contacts and layer ordering, CCD, SDFs, parallel solving, scene
  files, state remapping.
- **Phase 3 (started):** the app sews (2D sew tool, including N:M seams),
  arranges (around the body or a tilted limb), simulates and lets you grab
  and pin cloth; fabrics can be assigned. Drape rebuilds and fixed-timestep
  simulation run on a background worker. The starter T-shirt (sleeves set
  into armholes) drapes on the placeholder. Missing: 3D sewing, free (N:M)
  sewing tool, anchors on the avatar, and bundled project avatars.
- The editor shares the Oxy family design language with OxyCharacter
  (ADR-0007).
- **Phase 4 (started):** the draped garment exports as glTF (`.glb`,
  validated in CI) or OBJ + MTL.
- Release packaging for Linux, Windows and macOS is in place (ADR-0008) and
  passed a manual dry run on all three platforms; no release has been tagged.

## Planning assumptions

- **Team:** 2–4 experienced Rust engineers. At least one has a graphics/physics
  background. One part-time UX/design contributor.
- **Estimates** are in *engineer-weeks (ew)* and calendar months for a team of
  three. Halve the calendar time for 6 people. Double it for 1.
- **Principle:** the headless core (`oxy-pattern`, `oxy-mesh`, `oxy-sim`) is
  always usable without the GUI. Every GUI feature is a thin layer over a tested
  core API.
- **Vertical slices over horizontal layers.** By the end of Phase 3 the app can
  drape a real garment end to end, even if crudely.

## Timeline at a glance

```
Month:     1   2   3   4   5   6   7   8   9  10  11  12  13  14  15  16  17  18
Phase 0  ███
Phase 1      ██████████
Phase 2      ██████████████
Phase 3                  ██████████
Phase 4                          ██████████
Phase 5                                  ██████████████
Phase 6                                          ██████████████
Phase 7                                                      ████████████████
Milestones: M0(1)  M1(4)  M2(5)  M3 Alpha(7)  M4(9)  M5 Beta(12)  M6(14)  M7 1.0(18)
```

Phases 1 and 2 run in parallel: they share no code beyond `oxy-math`.

---

## Phase 0 — Foundations (≈1 month, 8 ew)

**Goal:** a workspace that builds, tests and draws a lit, orbitable 3D viewport
next to a 2D canvas.

- Cargo workspace, crate skeletons, CI (fmt, clippy, test, deny, on Linux/Win/macOS)
- `oxy-math` primitives, `oxy-render` bootstrap with `wgpu`, `oxy-app` window
  (winit + egui) with docked 2D and 3D panes
- Camera controls, grid, OBJ/glTF mesh display
- ADRs 0001–0006 accepted, licence chosen, clean-room policy signed by contributors

**M0 exit criteria:** `cargo run -p oxy-app` opens a window with a 2D canvas and
a 3D viewport showing an imported mesh. CI is green on all three OSes.

## Phase 1 — 2D Pattern Editor (≈3 months, 30 ew)

**Goal:** draft complete garment patterns in 2D.

- Pattern data model: pieces, edges (line/quadratic/cubic/spline), vertices,
  internal lines, notches, grainline, seam allowance
- Tools: select/transform, polygon, rectangle, ellipse, add/edit points, curve
  handles, split/merge edges, internal lines, darts, mirrored/linked pieces
- Snapping, measurements, dimension display, numeric entry
- Command-based undo/redo; native project save/load (`.oxy`)
- Pattern meshing: constrained Delaunay with quality refinement and per-piece
  particle spacing
- SVG/PDF export of patterns

**M1 exit criteria:** draft a basic T-shirt and trousers block in under 15
minutes. Save, reload and undo/redo every operation. Pieces mesh into quality
triangles (min angle ≥ 25°).

## Phase 2 — Cloth Simulation Core (≈4 months, 36 ew, parallel with Phase 1)

**Goal:** a robust, headless cloth solver.

- Particle/triangle cloth representation built from pattern meshes
- XPBD solver with substepping: anisotropic membrane (warp/weft/shear),
  dihedral bending with rest angles, pins, attachments
- Fabric parameter model with physical units and presets
- Collision: static and kinematic bodies (BVH + SDF), cloth-body friction and
  thickness, self-collision (spatial hash, vertex-face + edge-edge), CCD fallback
- Seam constraints with progressive closing ("sewing phase")
- Deterministic mode, scene files, CLI runner, benchmark harness

**M2 exit criteria:** headless scenes pass: hanging sheet, sheet on sphere,
twisted cylinder (self-collision), a two-panel tube sewn around a cylinder.
No tunnelling at default settings. 10k-particle garment runs at ≥ 30 sim
steps/second on an 8-core desktop.

## Phase 3 — Integration: Sew & Drape (≈2 months, 20 ew) → **Alpha**

**Goal:** the core loop works end to end in the app.

- Sewing tools in 2D and 3D (segment sewing, free sewing, N:M), seam display
- Avatar import (OBJ/glTF), collision mesh generation, placement anchors
- Arrangement: place pieces on anchors and wrap them around avatar body parts
- Live sim in the viewport: play/pause/step, drag particles, pin, freeze
- Live 2D→3D sync: editing a pattern re-meshes and remaps the simulated state
- Simple fabric UI (presets, colour)

**M3 Alpha exit criteria:** a user builds a T-shirt from scratch, sews it,
places it on the bundled avatar and drapes it convincingly in under 30 minutes.
Editing a sleeve in 2D updates the 3D garment without a restart.

## Phase 4 — Materials, Rendering & Export (≈2 months, 20 ew)

- PBR fabric materials (base colour, normal, roughness, sheen, opacity), UVs in
  pattern space with per-piece offset/rotation/scale, graphics/print placement
- Viewport quality: shadows, SSAO, MSAA, seam/topstitch rendering, thickness
  rendering
- Strain/stress/fit-map visualisation
- Export: OBJ (+MTL), glTF 2.0 (binary), USD (ASCII/crate via usda first),
  single- or multi-UV, thickened or single-layer meshes
- Screenshot/turntable output

**M4 exit criteria:** export a draped garment to glTF and USD that opens
correctly in Blender with correct UVs and materials.

## Phase 5 — Advanced Garment Construction (≈3 months, 30 ew) → **Beta**

- Layering (inner/outer garments, collision layer order), garment-on-garment
- Fold lines and fold angles, pleats tool, gathering/shirring, elastic seams
- Fusible/strengthen, shrinkage (warp/weft), pressure (inflation), pin-tacking
- Trims: buttons/buttonholes, zippers (slider + tape), rigid trims, elastic
  bands
- Topstitching (procedural geometry + normal maps), piping
- Sizes & grading (graded rules per point), size switching in 3D
- Trace from 3D (create patterns from avatar/garment surfaces)
- Adaptive particle distance (fine for final, coarse for draft)

**M5 Beta exit criteria:** a lined jacket with buttons, a zip hoodie and a
pleated skirt can be built and draped. Grade a garment across 5 sizes.

## Phase 6 — Animation & GPU Solver (≈3 months, 30 ew)

- Avatar skeletal animation (glTF skins), pose library, motion import
- Simulation recording over animation, cache playback/scrubbing, keyframed
  pins and wind fields
- Point-cache export (PC2/MDD), USD time samples, Alembic via optional bridge
- `oxy-sim-gpu`: wgpu compute XPBD with graph colouring/Jacobi, GPU spatial
  hash for self-collision, shared buffers with the renderer
- Avatar collision for animated bodies (moving SDF/BVH refit, CCD)

**M6 exit criteria:** a 30-second walk cycle with a dress records stably.
The GPU solver is ≥ 5× faster than CPU on a 100k-particle garment and gives
visually equivalent results.

## Phase 7 — Production Hardening & 1.0 (≈4 months, 40 ew)

- Quad retopology export, UV packing, LOD output
- Offline path-traced render of stills (optional `oxy-render` path-tracer
  backend)
- DXF-AAMA/ASTM pattern import/export, tech-pack PDF export
- Scripting (`oxy-script`: Python via PyO3 and/or Rhai), plugin API, CLI
  batch pipelines
- Avatar measurement editing (parametric avatar from measurements, with an
  original body model built for the project)
- Performance pass, crash reporting, autosave/recovery, localisation,
  accessibility, docs site, sample library, installers and signing

**M7 1.0 exit criteria:** feature table in the README complete. No P0/P1 bugs.
Documented scripting API. Signed installers for all three OSes.

---

## Post-1.0 directions

- Fabric parameter estimation from physical tests (photo-based drape fitting)
- Machine-learned fast drape previews
- Collaborative/cloud editing, web build (wgpu → WebGPU)
- Knitwear/yarn-level simulation
- VR fitting view

## Risk register

| Risk | Impact | Mitigation |
|------|--------|-----------|
| Solver instability / tunnelling in self-collision | High | Start with proven, published methods (XPBD + substeps + repulsion + CCD fallback); dedicated regression scenes; invest early in Phase 2 |
| Performance below interactive rates | High | Profile from day 1 (`tracy`), data-oriented SoA layouts, rayon, GPU path in Phase 6 |
| Re-meshing during live edits breaks simulation state | Medium | Barycentric remapping of state from old to new mesh ([SIMULATION.md](SIMULATION.md) §9) |
| Clean-room contamination | High | Written policy, contributor attestation, original assets only, review checklist |
| UI complexity / scope creep | Medium | Strict milestone exit criteria; features gated by the roadmap |
| FBX / Alembic ecosystem gaps in Rust | Low | Prefer glTF/USD; optional C/C++ bridges behind cargo features |
| Avatar assets licensing | Medium | Build our own base meshes or use CC0 assets with recorded provenance |
