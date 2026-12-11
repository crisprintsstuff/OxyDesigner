# Implementation Plan

This is the task-level breakdown of [ROADMAP.md](ROADMAP.md). Work packages
(WP) are numbered `P<phase>.<n>`. Each WP lists tasks, its dependencies, an
estimate in engineer-weeks (ew) and acceptance criteria (AC). Turn WPs into
GitHub issues/epics; tasks become issue checklists.

Conventions for every WP:
- Core logic lands with unit tests. Public APIs get rustdoc with examples.
- New dependencies get an ADR if they are architectural, otherwise a note in
  the PR. All must pass `cargo deny`.
- Hot-path code gets a benchmark before it is optimised.

---

## Phase 0 — Foundations

### P0.1 Workspace & CI (1.5 ew)
- [x] Root `Cargo.toml` workspace with all crates from ARCHITECTURE §3 as
      empty libs/bins; shared `[workspace.package]`, `[workspace.dependencies]`,
      `[workspace.lints]` (clippy pedantic subset, `unsafe_code = "deny"` except
      in whitelisted crates)
- [x] `rust-toolchain.toml` (stable, pinned minor), `rustfmt.toml`,
      `clippy.toml`, `deny.toml`, `.editorconfig`
- [x] GitHub Actions: {ubuntu, windows} × {fmt, clippy, test} on every PR,
      macOS cross-checked on Linux per PR and tested natively in `macos.yml`
      (after merges, nightly, on demand),
      `cargo deny`, doc build, cache (`Swatinem/rust-cache`)
- [x] `xtask` crate: `cargo xtask ci`
- [ ] `cargo xtask scenes`, `cargo xtask dist`
- [x] Release workflow and packages (ADR-0008, `tools/release/`)
- [x] PR template with clean-room checkbox
- [ ] DCO check; `CODEOWNERS`
- **AC:** CI green on all OSes; `cargo xtask ci` reproduces CI locally.

### P0.2 `oxy-math` (1 ew)
- [x] Re-export `glam`; `Aabb2/3`, `Transform2` (f64)
- [x] `Ray3`, `Plane`
- [x] `Curve2` enum (Line, Quad, Cubic) over `kurbo`, with eval, tangent,
      arc length, `t_at_length`, split, flatten(tol), nearest point
- [x] Polygon utilities: signed area, orientation, point-in-polygon,
      self-intersection test; robust orientation predicates (`robust` crate)
- **AC:** property tests for arc-length inversion (`|len(t_at_length(s)) - s| < 1e-9`).

### P0.3 Renderer bootstrap (2.5 ew)
- [x] `oxy-render`: offscreen view targets (MSAA 4×, depth, resolve,
      pixel read-back), lit shader (key light + hemispheric ambient,
      two-sided)
- [ ] PBR shading and IBL (moved to P4.1/P4.2)
- [x] Mesh upload API, orbit/pan/zoom camera with framing, ground grid
- [ ] Wireframe overlay
- [x] 2D canvas skeleton: pan/zoom at cursor, adaptive procedural grid,
      `lyon` fill/stroke rendering with constant on-screen stroke width
- [x] Headless GPU tests (software Vulkan in CI on Linux)
- **AC:** 1M-triangle mesh orbits at 60 fps on mid-range hardware.

### P0.4 App shell (2 ew)
- [x] `oxy-app`: eframe (winit + egui + wgpu); side-by-side 3D and 2D
      panes with a resizable split; menu bar; status bar; `tracing` logs
- [x] Oxy family shell (ADR-0007): workspace tabs (Pattern, Sewing, Fabric,
      Simulate), tool rail, tool-options bar, inspector cards, status bar,
      Roboto and painted icons; scripted `--workspace/--simulate/--frames/
      --screenshot` options for headless screenshots
- [ ] Docking with `egui_dock` (waiting for an egui 0.37-compatible release)
- [ ] Preferences file; `tracy` feature
- [ ] Re-enable eframe's `accesskit` (screen readers) once its Linux D-Bus
      dependencies clear `cargo deny` advisories
- [x] OBJ/glTF/GLB import (static) via `oxy-io` and display, from the menu,
      drag and drop, or a command-line path; centimetre assets auto-scaled
- **AC:** M0 demo (see ROADMAP).

### P0.5 Governance docs (1 ew)
- [ ] ADRs 0002–0006 accepted (0001 and licence files done); `CONTRIBUTING.md`,
      `SECURITY.md`, `assets/PROVENANCE.md`

---

## Phase 1 — 2D Pattern Editor

### P1.1 Pattern model (3 ew) — deps: P0.2
- [x] Types from PATTERN_SYSTEM §2 with stable `u64` IDs (`Arena`), serde derive
- [x] Query API: piece outline as `Vec<Curve2>`, edge length, point at
      parameter, piece area/bbox, hit testing (vertex/edge/piece) with
      a tolerance in metres
- [x] Validation/linter (PATTERN_SYSTEM §10)
- [ ] Holes, grading data, mirror/clone links (with P1.5 and P5.6)
- **AC:** 100% of public functions documented; proptest for outline validity
  after random valid edits.

### P1.2 Document & command system (3 ew) — deps: P1.1
- [x] `oxy-doc::Document` (pattern only for now; scene and materials come
      with Phases 2–3), `Command` trait, `History` with merge/coalescing,
      `ChangeSet` and `DocEvent` bus
- [x] Selection model (pieces, vertices, edges, seams, internal lines)
- [x] Commands: create shapes, move/transform, set edge shape, split edge,
      delete, set grain, set seam allowance, add notch, internal lines, seams
- [x] App: canvas draws the document; select, drag pieces and points,
      delete, add rectangle/ellipse, undo/redo (menu and shortcuts)
- **AC:** proptest: random command sequence then undo-all yields the initial
  document (structural equality); redo-all yields the final one.

### P1.3 Project I/O (2 ew) — deps: P1.2
- [x] `.oxy` container (FILE_FORMATS §1): manifest, pattern.json
- [ ] Asset entries (textures, avatars) — with Phases 3–4
- [x] Versioning + migration scaffold, golden files
- [x] Autosave + recovery
- [x] App: New/Open/Save/Save As, unsaved-changes prompt, title with
      unsaved marker, open `.oxy` from the command line or by drag and drop
- **AC:** round-trip equality; loading a corrupted file returns an error, never panics (fuzzed).

### P1.4 2D canvas interaction (6 ew) — deps: P0.3, P1.2
- [x] Tool framework (tool state machine, toolbar with hotkeys, overlay
      painter, per-tool hints)
- [x] Tools: Select (move pieces and points, box select, rotate 90°/flip via
      Edit menu, drag curve handles), Polygon, Rectangle, Ellipse, Add Point,
      Bend Edge
- [ ] Scale, lasso select, free rotation
- [x] Snapping engine (`oxy_pattern::snap`: vertex, midpoint, on-edge, grid;
      Shift for 15° steps; Alt disables) with visual indicators
- [x] Numeric entry (typed lengths in mm; `W x H` for rectangles and
      ellipses); live length/angle labels; hovered edge length
- [ ] Rulers & guides
- [x] Piece rendering: fill, outline, dashed seam allowance, notches, grain
      arrows, labels
- **AC:** draft a T-shirt block using only these tools; all edits undoable.

### P1.5 Advanced drafting (5 ew) — deps: P1.4
- [ ] Internal lines/shapes, dart tool (outline & internal), cut/merge
      pieces, mirror/clone links with live linked editing, offset edge,
      slash-and-spread
- **AC:** create a dart-shaped bodice and mirrored half pieces; editing one
  side updates the mirror.

### P1.6 Pattern meshing (5 ew) — deps: P1.1
- [x] `oxy-mesh::region`: CDT via `spade`, refinement, smoothing, segment
      mapping of boundary vertices
- [x] `oxy-pattern::mesh`: boundary sampling with mandatory points (corners,
      notches, seam-range ends), `PieceMesh` with `(edge, u)` boundary map,
      UVs
- [x] Internal lines as constrained edges; holes supported in `oxy-mesh`
      (pieces have no holes yet)
- [ ] Seam-matching samples across pieces (with P2.6)
- [x] Mesh preview overlay in 2D (View → Show simulation mesh)
- [x] Timing check: 1 m² piece at 10 mm meshes in ~25–28 ms (release,
      ignored test `one_square_metre_at_10mm_is_fast`)
- **AC:** min angle ≥ 25° (except at sharp input corners); proptest:
  watertight boundary, no inverted triangles, all mandatory points present.

### P1.7 Pattern export (2 ew) — deps: P1.4
- [ ] SVG and PDF (1:1, tiled A4/Letter with registration marks)
- **AC:** printed test square measures 100 mm ± 0.5 mm.

### P1.8 SVG import (1 ew)
- [ ] Closed paths → pieces, open paths → internal lines (user-selected)

**Phase 1 total ≈ 27–30 ew**

---

## Phase 2 — Cloth Simulation Core (parallel with Phase 1)

### P2.1 Sim data model & mesh builder (3 ew) — deps: P0.2
- [x] `oxy_sim::ClothWorld` (AoS for now, not the SoA of SIMULATION §2.1);
      `oxy_doc::drape::build` meshes pieces and places them by their arrangement
- [x] Lumped masses, rest matrices with grain rotation, bend pairs
- [ ] Graph colouring for membrane & bend constraints (solver is serial
      Gauss–Seidel today)
- **AC:** colouring validity test (no two constraints in a colour share a particle).

### P2.2 XPBD integrator (4 ew) — deps: P2.1
- [x] Substep loop (SIMULATION §3), gravity, damping, velocity update
- [x] Membrane constraint (anisotropic weft/warp stretch + shear rows in the
      grain frame, buckling ratio)
- [x] Bending constraint: dihedral with rest angle (FD-checked gradient);
      the quadratic isometric variant is not done
- [x] Pins and drag; [ ] attach constraints; [ ] parallel per-colour solving
- [x] NaN guard + rollback (ARCHITECTURE §6)
- **AC:** gradient FD tests; hanging sheet & resolution-independence tests
  (TESTING §2).

### P2.3 Fabric model (2 ew) — deps: P2.2
- [x] `oxy-material::Fabric` with units; 8 project-authored presets
- [ ] UI mapping curves; nonlinear stretch table; 12 presets
- [ ] Cantilever & tensile validation scenes
- **AC:** TESTING §3 cantilever within ±10%, tensile within ±5%.

### P2.4 Body collision (6 ew) — deps: P2.2
- [x] `oxy-collision::TriangleBvh` (median split, closest-point queries);
      [ ] SAH build, refit, ray and CCD queries
- [ ] Narrow-band SDF bake (sparse bricks), trilinear sampling + gradient
- [x] Particle–body contacts with thickness & friction, floor plane;
      [ ] triangle–body-vertex contacts; [ ] CCD fallback
- **AC:** projectile and sheet-on-sphere/box scenes: zero penetrations; 10k
  particle contact step < 3 ms.

### P2.5 Self-collision (8 ew) — deps: P2.4
- [x] Spatial hash (sorted keys, serial) with vertex–face proximity
      candidates and topology exclusion (two hops over mesh edges and seam
      links); [ ] parallel counting-sort build; [ ] edge–edge candidates
- [x] Contact constraints with side determination (substep start);
      [ ] layer ordering
- [ ] Edge–edge & vertex–face CCD (cubic root solving, robust)
- [ ] Intersection detection + recovery pass
- **AC:** twisted-tube and folded-sheet scenes: zero intersecting pairs after
  5 s; performance budget 40% of step time at 15k particles.

### P2.6 Sewing (4 ew) — deps: P2.2, P1.6 (seam sampling)
- [x] Seam parameter matching by rest arc length (N:M sides);
      vertex-to-point seam links (`oxy_sim::pair_sides`)
- [x] Sewing phase (progressive closure; gravity held until seams close);
      [ ] seam fold angle, gather ratio
- [ ] Mesh-time seam sampling hooks in `oxy-mesh`
- **AC:** sewn-tube-around-cylinder test (TESTING §2).

### P2.7 Arrangement (2 ew) — deps: P2.1
- [x] Plane & cylinder wrap placement (SIMULATION §7) as
      `oxy_pattern::Arrangement` on each piece (format 1.1), tilted axes for
      limbs (format 1.2)
- [ ] Anchor data type in `oxy-avatar`
- **AC:** two panels wrapped around a cylinder at clearance 3 cm without intersection.

### P2.8 Headless tooling (3 ew) — deps: P2.2
- [x] `oxy-cli drape <project | --sample> [--avatar] [--seconds] [--export out.obj]`
      prints one line of metrics
- [ ] Scene description format (RON) for tests; `--metrics m.json`
- [ ] Deterministic mode; metrics (TESTING §4); `divan` benchmarks
- **AC:** nightly job running all scenes with metric thresholds.

### P2.9 State remapping (2 ew) — deps: P1.6, P2.1
- [ ] `BaryMap` building & state transfer (SIMULATION §9)
- **AC:** re-meshing a draped sheet at a different resolution keeps
  positions within 2 mm of the original surface.

**Phase 2 total ≈ 34–36 ew**

---

## Phase 3 — Integration: Sew & Drape (Alpha)

### P3.1 Sim thread & app integration (3 ew)
- [x] Play/pause/reset UI (Space)
- [x] Background rebuilds and fixed-timestep simulation with bounded job and
      frame handoff
- [ ] Measure viewport frame rate at full simulation load
- [x] Dirty-piece rebuild on `DocEvent`s: unchanged pieces keep their drape
      and pins, changed pieces restart from their arrangement; [ ] remap (P2.9)
- **AC:** UI stays ≥ 60 fps while the sim runs at full load.

### P3.2 Sewing tools (4 ew)
- [x] Segment sew in 2D (sew tool, `S`), reverse and delete in the
      inspector; N:M sewing (Shift-click adds edges to a side);
      [ ] edit seam, 3D sewing
- [x] Seam rendering in 2D with matching marks; seam length difference in
      the inspector; [ ] seams in 3D
- **AC:** sew a T-shirt (shoulders, sides, sleeves) in < 3 minutes.

### P3.3 Avatar (4 ew)
- [ ] `oxy-avatar`: load mesh (OBJ/glTF), collision settings, anchor
      authoring tool, anchor sets per body part
- [ ] Project-original base avatars (female, male, neutral) with
      provenance; default anchors
- **AC:** user places all T-shirt pieces with the anchor tool in < 1 minute.

### P3.4 3D interaction (4 ew)
- [x] Particle picking (CPU ray test), drag while simulating, pin by click,
      freeze/unfreeze, hide/show pieces, reset to arrangement;
      [ ] ID-buffer picking, box pin
- [ ] Undo integration for pins & 3D placement commands
- **AC:** drag is stable (no explosion) at 10× gravity pull.

### P3.5 Fabric panel (2 ew)
- [x] Fabric library, assign to pieces, colour in 2D and 3D;
      [ ] parameter sliders with live update
- **AC:** changing bending stiffness visibly changes drape within 1 s.

### P3.6 Alpha hardening (3 ew)
- [ ] Bug bash on the Alpha script (ROADMAP M3), crash/autosave
      verification, first user docs (`docs/user/`)

**Phase 3 total ≈ 20 ew**

---

## Phase 4 — Materials, Rendering & Export

| WP | Tasks | ew |
|----|-------|----|
| P4.1 Fabric rendering | Sheen BRDF, double-sided, normal/roughness maps, opacity, texture transform per piece, print/graphic placement (decals in UV space) | 4 |
| P4.2 Viewport quality | Cascaded shadows, SSAO, TAA/MSAA option, tonemapping, HDR environment, thickness extrusion, topstitch instancing | 5 |
| P4.3 Analysis maps | Strain (per axis), stress, contact pressure, fit map colour scales + legend | 2 |
| P4.4 Exporters | ~~OBJ+MTL~~ and ~~glTF/GLB~~ (done: per-piece groups/meshes, UVs in metres, fabric colours; File → Export garment and `oxy-cli drape --export`; GLB checked by the Khronos validator in CI); still open: textures in glTF, avatar in the export (materials, textures, optional avatar), USDA; options (FILE_FORMATS §3.1); UV atlas packing | 6 |
| P4.5 Captures | Screenshot at N× resolution, transparent background, turntable PNG sequence | 1 |
| P4.6 Visual regression CI | Headless render tests on Linux | 2 |

**AC:** glTF/USD exports validated with `gltf-validator`/`usdchecker` and
opened in Blender with correct materials and UVs.

---

## Phase 5 — Advanced Construction (Beta)

| WP | Tasks | ew |
|----|-------|----|
| P5.1 Layering | Layer index UI, layer-ordered contacts, garment-on-garment, inner/outer auto-assign by arrangement depth | 4 |
| P5.2 Folds & pleats | Fold-angle internal lines, fold tool in 3D, pleat generator (knife/box/inverted), gathering & elastic seams | 5 |
| P5.3 Material effects | Strengthen/fusible, shrinkage, pressure, per-piece particle distance overrides, adaptive sizing field | 4 |
| P5.4 Trims | Rigid trim framework (shape matching), buttons/buttonholes (attach & fasten), zipper (tape pieces + slider rigid + open/close), elastic bands | 7 |
| P5.5 Topstitch & piping | Stitch styles library, piping as tube trim along seams | 2 |
| P5.6 Grading | Size table, grade rules, grade tool, size switch with remap, graded nest export | 5 |
| P5.7 Trace from 3D | Patch selection on surfaces, LSCM/ARAP flattening, piece creation | 3 |

**AC:** ROADMAP M5 garments built from the sample instructions in `docs/user/`.

---

## Phase 6 — Animation & GPU

| WP | Tasks | ew |
|----|-------|----|
| P6.1 Skeletal avatar | glTF skins, skinning (CPU for collision proxy, GPU for render), pose library, BVH motion import, retargeting to base avatars | 6 |
| P6.2 Animated collision | BVH refit per substep from interpolated poses, moving SDF (per-bone rigid SDFs + skinned mesh CCD) | 4 |
| P6.3 Recording & timeline | Timeline UI, record/playback, pre-roll from T-pose to first frame, keyframed pins & wind, `.oxc` cache | 5 |
| P6.4 Animation export | PC2/MDD, USD time samples, glTF morph/vertex-anim, optional Alembic bridge | 3 |
| P6.5 GPU solver | WGSL kernels (SIMULATION §11), GPU hash, buffer sharing with renderer, CPU/GPU equivalence tests, device selection & fallback | 12 |

**AC:** ROADMAP M6.

---

## Phase 7 — Production & 1.0

| WP | Tasks | ew |
|----|-------|----|
| P7.1 Retopology | Quad-dominant remeshing of draped garments, UV transfer, LODs | 5 |
| P7.2 Path tracer | Progressive compute path tracer, environment importance sampling, denoise (optional OIDN bridge) | 6 |
| P7.3 Industry formats | DXF-AAMA/ASTM import/export, tech-pack PDF (BOM, measurements, views) | 5 |
| P7.4 Scripting & plugins | `oxy-script` (PyO3 module + embedded Rhai), command/query API, plugin manifest, examples | 6 |
| P7.5 Parametric avatar | Project-built statistical body model from CC0/own scans, measurement-driven sliders | 6 |
| P7.6 Hardening | Perf pass, memory caps, crash reporting (opt-in), localisation (2 languages), accessibility review | 6 |
| P7.7 Release | Installers & signing, docs site (mdBook), sample library, website, 1.0 release notes | 6 |

---

## Effort summary

| Phase | ew | Cumulative |
|-------|----|-----------|
| 0 Foundations | 8 | 8 |
| 1 Pattern editor | 28 | 36 |
| 2 Simulation core | 34 | 70 |
| 3 Integration (Alpha) | 20 | 90 |
| 4 Materials/render/export | 20 | 110 |
| 5 Advanced construction (Beta) | 30 | 140 |
| 6 Animation & GPU | 30 | 170 |
| 7 Production 1.0 | 40 | 210 |

≈ 210 engineer-weeks ≈ 18 months for a team of three, including ~15%
buffer for integration and bug fixing inside each phase.

## Critical path

`P0.2 → P1.1 → P1.6 → P2.6 → P3.1 → P3.2 → (Alpha)`, together with
`P2.2 → P2.4 → P2.5`. Self-collision (P2.5) is the highest-risk WP. Start it
as early as P2.2 allows, and staff it with the most experienced
physics engineer.

## First 10 issues to open

1. P0.1 Workspace skeleton + CI matrix
2. P0.1 `deny.toml` + licence decision (ADR-0001)
3. P0.2 `Curve2` with arc-length parameterisation
4. P0.3 wgpu offscreen viewport + orbit camera
5. P0.4 App shell with docked 2D/3D panes
6. P1.1 Pattern model types + serde
7. P1.2 Command/History with proptest
8. P2.1 Cloth topology builder + graph colouring
9. P2.2 XPBD membrane + bending with FD gradient tests
10. P2.8 Scene RON format + `oxy-cli simulate`
