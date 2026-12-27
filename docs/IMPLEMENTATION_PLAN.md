# Implementation plan

The six delivery phases below implement the [roadmap](ROADMAP.md). Track
functional parity with CLO and Marvelous Designer separately. For each
workflow, link the relevant public manual entry, an independent specification,
an original test garment and the result for each reference application.
Record gaps even when one application has no corresponding task.

**How to read the plan**

M1–M6 are delivery milestones. P0–P7 are stable
engineering package groups used by existing code, design notes and issues.
For example, Phase 1 starts with P2.8 and P3.1. Package numbers no longer
specify sequence. Estimates in engineer-weeks (ew) describe the original
scope and include completed work. Re-estimate remaining tasks per issue.

## Phase 1 — Interactive 3D workspace

Open or reference a [spec issue](../CONTRIBUTING.md#ground-rules) for each
feature before implementation. Start with the following focused PRs in order.

1. [x] **[Baseline](TESTING_AND_VALIDATION.md#phase-1-starter-shirt-baseline) (P2.8, P3.1).** Use the starter shirt to record sleeve
   edits, pin loss, reload behaviour, particle and seam counts, step time
   and frame time. Capture reproducible inputs and separate expected fixes
   from invariants. Keep existing headless drape tests passing.
2. [x] **Shared selection (P1.2, P3.4).** Extend CPU picking in
   `oxy-app::garment` with piece ID, triangle and local coordinates. Reject
   stale revisions. Update document selection from either pane or object list.
   Highlight the same panel in both views and the inspector. Test left vs
   right sleeve, additive selection, deselection, grab and pin gestures.
3. [x] **View controls (P0.3, P0.4, P3.4).** Frame selected panels, switch
   between split and maximized views, preserve both cameras and add front,
   side and back orthographic views. Add wireframe, face colours and avatar
   opacity. Keep temporary visibility out of the drape builder. Preserve old
   hidden-piece exclusion on load and distinguish freeze from exclusion.
   Assert that isolation leaves simulation topology and pins unchanged.
4. [x] **Placement (P2.7, P3.4).** Add paused translation and rotation
   handles for one or more pieces. Store arrangement through document
   commands. Coalesce each drag into one undo step. Test cancel, undo,
   redo and save/reload separately from live cloth dragging.
5. [x] **[Seam inspection](TESTING_AND_VALIDATION.md#seam-inspection) (P1.6, P3.2).** Resolve boundary hits to edge and
   arc-length range. Highlight both sides with direction marks in 2D and
   3D. Test reversed and many-to-many seams. Reuse these hits in Phase 3.

**M1 evidence**

Run the roadmap sleeve demo and affected desktop smoke
checks. Attach split and maximized screenshots, tested platform and input
devices, and before/after counts. Profile CPU selection before adding GPU
picking. Scene persistence can start once selection references are defined.

## Phase 2 — Resume a fitting

- [x] **Scene data (P1.2, P1.3, P3.4).** Persist avatar reference or embedded
  asset, transform, settings and pins with piece-local pattern coordinates
  and world targets. Include dirty tracking, undo, autosave and relinking.
  Format 1.4 embeds the transformed surface. Reimport replaces the copy.
  The scene fixture and legacy projects cover both paths.
- [x] **Remesh (P2.9, P3.1).** Preserve unchanged pieces. Interpolate
  positions and velocities on old rest triangles using edit correspondence.
  Relax new regions, rebind pins and flag lost attachments for repair.
  Keep explicit rearrangement and reset available.
- [x] **Restore (P1.3, P2.9).** Validate optional snapshots against mesh,
  body and settings. Test M2 with a changed particle distance, a missing
  body and a corrupt cache. Fall back to authored data without losing pins.

## Phase 3 — Draft, sew and arrange (alpha)

- [x] **Partial sewing (P1.6, P2.6, P3.2).** Edit existing edge ranges with
  one command shared by 2D and 3D. Preview overlap, length and direction.
  [Curved opening tests](TESTING_AND_VALIDATION.md#partial-sewing) cover
  mandatory samples, seam links, reversal, splits, undo and fitting reload.
- [x] **[Direct partial seams](TESTING_AND_VALIDATION.md#direct-partial-seams)
  (P2.6, P3.2).** Drag ranges in either view, combine multiple edges per
  side and commit one seam with directed arc coordinates.
- [x] **[Notches and ease](TESTING_AND_VALIDATION.md#notches-and-ease)
  (P2.6, P3.2).** Match notches and specify ease while retaining warnings for
  unintended mismatches ([ADR-0013](adr/0013-notch-matching.md)).
- [x] **Internal lines and edge darts (P1.5, P5.2).** Draw, bend and move
  creases and guides, set fold angles, and cut and sew darts from an edge.
- [x] **Linked mirrors (P1.5).** Copy pieces and their seams to the other
  side, edit either side, and unlink. A mirrored darted bodice drapes.
- [ ] **Drafting (P1.5, P1.8).** Add internal
  (two-ended) darts and shapes, split by distance, cut, join, offset, slash
  and spread.
  Add reusable blocks and seam walking. Preserve references
  through edits. Exercise the mirrored bodice and partial opening.
- [ ] **Body setup (P2.7, P3.3, P7.5).** Check units, facing and floor.
  Add measurements and editable landmarks with saved torso and limb anchors.
  Verify placement on an original body, an OxyCharacter GLB and another OBJ.
  Done: import corrections, measurements, landmarks and part anchors
  ([ADR-0012](adr/0012-body-landmarks.md)), checked on the placeholder and
  OxyCharacter bodies as GLB and OBJ. Landmarks can be moved, measured again
  or placed by hand. Open: an original body and an OBJ from an unrelated
  source.
- [ ] **Alpha (P3.6).** Record M3 timings from a new tester, test recovery
  and document the blank-project workflow.

## Phase 4 — Reliable fit and fabric behaviour

- [ ] **Contact (P2.4, P2.5, P5.1).** Test crossing strips, folded hem,
  tight armhole and layered cuff. Implement edge contacts, continuous
  detection and ordered layers. Record penetration depth, duration, missed
  contacts and inversions alongside seam gaps and timings in P2.8.
- [ ] **Materials (P2.3, P3.5).** Edit and save density, directional stretch,
  shear, bend, friction and thickness with units and swatch tests.
- [ ] **Analysis (P4.3).** Show directional strain and body clearance with
  legends and point probes in both views. Check known extensions and loads
  before reporting pressure. Publish M4 results with hardware, resolution,
  particle counts, solver settings and before/after metrics.

## Phase 5 — Construction through complete garments (beta)

- [ ] Pleated skirt (P5.2–P5.3). Test rest angles and elastic gathering.
- [ ] Zip hoodie (P5.1, P5.4). Test internal attachments and moving slider.
- [ ] Dress shirt (P5.4–P5.5). Test functional closures and decorative stitches.
- [ ] Lined jacket (P5.1–P5.5). Test stiffening and layered lapels on reload.
- [ ] Fitted trousers (P1.5, P5.4). Check waistband, fly, pockets and ease.

For each M5 demo, record provenance, add a headless regression scene and
publish a tutorial. Model load-bearing closures as constraints and keep
decorative geometry out of collision meshes where possible.

## Phase 6 — Production delivery

- [ ] **Apparel (P1.7, P5.6, P7.3).** Start after Phase 3 with joined
  allowance corners, grain, notches, cut counts, labels and tiled PDF/SVG.
  Verify actual-size printing and sew a sample. Round-trip DXF-AAMA/ASTM,
  check measurements across five sizes, then verify colourways, nesting,
  fabric consumption and tech-pack quantities against the same garment.
- [ ] **Digital garment (P4.1–P4.6, P7.1).** Add real-scale repeats, graphic
  placement, PBR maps, shadows and UV editing/packing. Test separate and
  welded seams, thin and thick exports, baked textures, topology and LODs
  in Blender. Retain zero GLB validation errors and warnings.
- [ ] **Motion (P6.1–P6.4).** After stable body contacts, animate a skinned
  avatar with moving collision geometry. Record with fixed topology, scrub,
  reopen and compare exported frames at start, middle and end of the M6 walk.
- [ ] **Review (P7.6–P7.7).** Check both parity inventories against M6.
  Record outstanding tasks per application. Follow the release checklist
  separately. Profile before scheduling GPU acceleration (P6.5), offline
  rendering (P7.2) or automatic pattern extraction (P5.7).

## Engineering package catalogue

Conventions for every WP:
- Core logic lands with unit tests. Public APIs get rustdoc with examples.
- New dependencies get an ADR if they are architectural, otherwise a note in
  the PR. All must pass `cargo deny`.
- Hot-path code gets a benchmark before it is optimised.

---

## P0 — Foundations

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
- [x] [OxyPortal v1 worker and verified release assets](OXYPORTAL.md) (ADR-0014, #41)
- [x] Prepare v0.0.2-alpha.1 [release notes](release-notes/v0.0.2-alpha.1.md)
      and align the desktop and worker versions.
- [ ] Confirm catalog install and update after publication on all three platforms.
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
- **AC:** Open a mesh and navigate the 3D view alongside the pattern canvas.

### P0.5 Governance docs (1 ew)
- [ ] ADRs 0002–0006 accepted (0001 and licence files done); `CONTRIBUTING.md`,
      `SECURITY.md`, `assets/PROVENANCE.md`

---

## P1 — 2D Pattern Editor

### P1.1 Pattern model (3 ew) — deps: P0.2
- [x] Types from PATTERN_SYSTEM §2 with stable `u64` IDs (`Arena`), serde derive
- [x] Query API: piece outline as `Vec<Curve2>`, edge length, point at
      parameter, piece area/bbox, hit testing (vertex/edge/piece) with
      a tolerance in metres
- [x] Validation/linter (PATTERN_SYSTEM §10)
- [ ] Holes, grading data, clone links (mirror links are done; with P5.6)
- **AC:** 100% of public functions documented; proptest for outline validity
  after random valid edits.

### P1.2 Document & command system (3 ew) — deps: P1.1
- [x] `oxy-doc::Document` (pattern only for now; scene and materials come
      in P1.3 and P3.5), `Command` trait, `History` with merge/coalescing,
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
- [x] Embedded avatar surface, settings and pins in pattern.json
- [x] Optional fitting snapshots, format 1.5 ([ADR-0010](adr/0010-fitting-snapshot.md))
- [x] Avatar landmarks, format 1.8 ([ADR-0012](adr/0012-body-landmarks.md))
- [ ] Texture assets in Phase 6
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
- [x] Internal lines (folds and guides) and outline darts
- [x] Linked mirrors with live editing on either side
- [ ] Internal shapes, internal darts, cut/merge pieces, offset edge,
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

---

## P2 — Cloth Simulation Core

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
      [x] notches hold gathers in place; [ ] seam fold angle
- [ ] Mesh-time seam sampling hooks in `oxy-mesh`
- **AC:** sewn-tube-around-cylinder test (TESTING §2).

### P2.7 Arrangement (2 ew) — deps: P2.1
- [x] Plane & cylinder wrap placement (SIMULATION §7) as
      `oxy_pattern::Arrangement` on each piece (format 1.1), tilted axes for
      limbs (format 1.2)
- [x] Anchor data type in `oxy-avatar`
- **AC:** two panels wrapped around a cylinder at clearance 3 cm without intersection.

### P2.8 Headless tooling (3 ew) — deps: P2.2
- [x] `oxy-cli drape <project | --sample> [--avatar] [--seconds] [--export out.obj]`
      prints one line of metrics
- [ ] Scene description format (RON) for tests; `--metrics m.json`
- [ ] Deterministic mode; metrics (TESTING §4); `divan` benchmarks
- **AC:** nightly job running all scenes with metric thresholds.

### P2.9 State remapping (2 ew) — deps: P1.6, P2.1
- [x] `BaryMap` building & state transfer (SIMULATION §9)
- **AC:** re-meshing a draped sheet at a different resolution keeps
  positions within 2 mm of the original surface.

---

## P3 — Integration: Sew & Drape (Alpha)

### P3.1 Sim thread & app integration (3 ew)
- [x] Play/pause/reset UI (Space)
- [x] Background rebuilds and fixed-timestep simulation with bounded job and
      frame handoff
- [ ] Measure viewport frame rate at full simulation load
- [x] Rebuild dirty pieces on `DocEvent`s, transfer drape and motion
      (P2.9), rebind pins and report unbound targets
- **AC:** UI stays ≥ 60 fps while the sim runs at full load.

### P3.2 Sewing tools (4 ew)
- [x] Segment sew in 2D (sew tool, `S`), reverse and delete in the
      inspector and N:M sewing (Shift-click adds edges to a side)
- [x] Create partial seams in 2D and 3D, including mixed views and multi-edge sides
- [x] Edit seam endpoints in 2D and 3D with preview, Escape and undo
- [x] Seam rendering in 2D with matching marks; seam length difference in
      the inspector
- [x] Inspect directed seam ranges on the 2D pattern and live 3D cloth
- **AC:** sew a T-shirt (shoulders, sides, sleeves) in < 3 minutes.

### P3.3 Avatar (4 ew)
- [x] Static mesh import via `oxy-io` (P0.4)
- [x] `oxy-avatar`: anchors per body part and measurements
- [x] Landmark editing in the 3D view and by number
- [ ] `oxy-avatar`: collision settings
- [ ] Project-original base avatars (female, male, neutral) with
      provenance; default anchors
- **AC:** user places all T-shirt pieces with the anchor tool in < 1 minute.

### P3.4 3D interaction (4 ew)
- [x] Particle picking (CPU ray test), drag while simulating, pin by click,
      freeze, exclude, isolate in 3D, reset to arrangement;
      [ ] ID-buffer picking, box pin
- [x] Undo integration for 3D placement handles
- [x] Undo integration for pins
- **AC:** drag is stable (no explosion) at 10× gravity pull.

### P3.5 Fabric panel (2 ew)
- [x] Fabric library, assign to pieces, colour in 2D and 3D;
      [ ] parameter sliders with live update
- **AC:** changing bending stiffness visibly changes drape within 1 s.

### P3.6 Alpha hardening (3 ew)
- [ ] Bug bash on the Alpha script (ROADMAP M3), crash/autosave
      verification, first user docs (`docs/user/`)

---

## P4 — Materials, Rendering & Export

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

## P5 — Advanced Construction (Beta)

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

## P6 — Animation & GPU

| WP | Tasks | ew |
|----|-------|----|
| P6.1 Skeletal avatar | glTF skins, skinning (CPU for collision proxy, GPU for render), pose library, BVH motion import, retargeting to base avatars | 6 |
| P6.2 Animated collision | BVH refit per substep from interpolated poses, moving SDF (per-bone rigid SDFs + skinned mesh CCD) | 4 |
| P6.3 Recording & timeline | Timeline UI, record/playback, pre-roll from T-pose to first frame, keyframed pins & wind, `.oxc` cache | 5 |
| P6.4 Animation export | PC2/MDD, USD time samples, glTF morph/vertex-anim, optional Alembic bridge | 3 |
| P6.5 GPU solver | WGSL kernels (SIMULATION §11), GPU hash, buffer sharing with renderer, CPU/GPU equivalence tests, device selection & fallback | 12 |

**AC:** ROADMAP M6.

---

## P7 — Production & 1.0

| WP | Tasks | ew |
|----|-------|----|
| P7.1 Retopology | Quad-dominant remeshing of draped garments, UV transfer, LODs | 5 |
| P7.2 Path tracer | Progressive compute path tracer, environment importance sampling, denoise (optional OIDN bridge) | 6 |
| P7.3 Industry formats | DXF-AAMA/ASTM import/export, tech-pack PDF (BOM, measurements, views) | 5 |
| P7.4 Scripting & plugins | `oxy-script` (PyO3 module + embedded Rhai), command/query API, plugin manifest, examples | 6 |
| P7.5 Parametric avatar | Project-built statistical body model from CC0/own scans, measurement-driven sliders | 6 |
| P7.6 Hardening | Perf pass, memory caps, crash reporting (opt-in), localisation (2 languages), accessibility review | 6 |
| P7.7 Release | Installers & signing, docs site (mdBook), sample library, website, 1.0 release notes | 6 |
