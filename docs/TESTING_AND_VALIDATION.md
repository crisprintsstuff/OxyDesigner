# Testing and Validation

## Current checks

```sh
cargo xtask ci
cargo test -p oxy-doc --release --lib drapes
cargo run -p oxy-cli --release -- drape --sample=t-shirt --seconds 4 --export /tmp/t-shirt.glb
(cd tools/validate-gltf && npm install && node validate.mjs /tmp/t-shirt.glb)
```

Hosted CI also audits dependencies and runs a glTF export validation job.
On Linux with Vulkan, set `OXY_REQUIRE_GPU=1 WGPU_BACKEND=vulkan` when
running workspace tests to require a GPU adapter. Mesa's lavapipe works.

### Phase 1 starter-shirt baseline

Run the edit test on any machine. The timing test requires a wgpu adapter.

```sh
cargo test --workspace --bin oxydesigner shirt_sleeve_edit_and_reload -- --nocapture
cargo test --workspace --bin oxydesigner shirt_viewport_timing -- --ignored --nocapture
```

The edit test runs the worker synchronously with default settings, the
placeholder and 12 fixed steps. Pin the left cuff and front, extend the
cuff's right endpoint by 20 mm in local X, then rebuild without stepping.
Serialize to an in-memory `.oxy` and load into a fresh simulation. All four
pieces and eight seams must survive. Unchanged panels must keep their exact
positions and the front pin through the edit. Compare particle and seam-link
counts across reload. The original results below predate live transfer
and saved pins.

The timing test warms up for 120 steps and one render, then averages 30
samples. Each sample runs one 1/60 s worker step including the frame snapshot,
then uploads and renders the shirt and body at 800 × 600 and waits for GPU
completion. The timings exclude the 2D pane, GUI and presentation. Keep the
two costs separate since the interactive editor overlaps them. Record CPU,
adapter, build profile and settings when comparing runs. Hardware timings
are diagnostic and have no pass threshold.

#### Initial observations

Linux x86-64, Xeon Platinum 8573C, SwiftShader Vulkan software rendering,
workspace test profile with debug symbols disabled, default simulation settings.
The first manual run averaged 45.4 ms per worker step including snapshot and
104.7 ms per offscreen upload and render. These are software renderer results.

| Stage | Particles | Seam links | Pins |
|---|---:|---:|---:|
| Initial | 3,110 | 319 | 0 |
| Pinned | 3,110 | 319 | 2 |
| Cuff widened | 3,114 | 319 | 1 |
| Reopened | 3,114 | 319 | 0 |

The edited sleeve returned to its initial arrangement for the new shape.
The front pin survived the edit and disappeared on reload. Vertex positions
are compared within 1e-12 m because the JSON reader rounded the edited
coordinate from 0.19999999999999998 m to 0.2 m.

### Phase 2 fitting data

Run `cargo test --workspace --bin oxydesigner shirt_sleeve_edit_and_reload -- --nocapture`.
The Phase 1 table above records the original baseline. With format 1.4 both
pins should remain after widening the cuff and reopening the project.

Import a body, pin the cuff, change substeps and turn gravity off. Save and
move the source mesh. Reopen and confirm the same body, controls and pin.
Clear pins and undo. Start a new project and check the placeholder and
defaults return. Test recovery copies with
`cargo test -p oxy-doc --test project authored_scene`.

### Phase 2 live remeshing

Run `cargo test -p oxy-doc draped_sheet_keeps_surface -- --nocapture`.
After 36 steps change a 400 mm sheet from 20 to 13 mm spacing. The maximum
distance from a new vertex to the old triangle surface measured 0.00006 mm
against a 2 mm limit. Check motion, undo, redo and explicit placement.

Run `cargo test -p oxy-app --bin oxydesigner remesh_metrics -- --ignored --nocapture`.
Drape the starter shirt for 180 steps, widen the left cuff by 20 mm and
sample after 30 more steps. The same test ran on the scene data merge
(`3eca02c`) and with live transfer on Linux. Timings are single runs.

| Measure | Scene data | Live transfer |
|---|---:|---:|
| Rebuild (ms) | 12.34 | 7.13 |
| Mean step (ms) | 39.43 | 43.89 |
| Maximum seam gap (mm) | 0.210 | 0.168 |
| Mean absolute triangle edge strain (%) | 1.811 | 1.736 |
| Vertices inside the torso test box | 0 | 0 |

Pause a draped shirt and change the left sleeve spacing from 20 to 14 mm.
Undo and redo. Check the mesh density changes and the sleeve stays on the
arm. On a test panel with a distant pin and a valid pin, choose *Remove
unbound pins*. The valid pin should stay fixed. Undo restores the warning.

![Unbound pin warning in Simulate](images/pin-repair.png)

### Phase 2 snapshot restore

Run `cargo test -p oxy-app --bin oxydesigner fitting_survives` and
`cargo test -p oxy-doc --test project fitting_cache`. The M2 test pins a
cuff after 60 steps, widens it by 20 mm, changes spacing to 14 mm, undoes
and redoes, then opens the archive in a fresh worker state. Check positions,
velocities, seam lengths, clocks and one more step against the live world.

In a 30-step Linux comparison after the edit, both runs measured 0.175 mm
maximum seam gap, 1.849% mean absolute triangle edge strain and zero vertices
inside the torso test box. The uninterrupted run averaged 42.71 ms per step
and the restored run 40.64 ms. These are single runs.

Save a paused fitting with an embedded body. Quit, reopen and verify the
pose, pin count and time before resuming. Remove or truncate only
`sim/state.bin` in a copy and reopen. Verify the original pattern, controls,
body and pin targets survive and the cloth starts from arrangement.
Repeat recovery using a copy in the recovery directory. The recovered
document should be unsaved with no associated path.

### Desktop smoke test

1. Start the editor and press Space to drape the starter T-shirt. Save a copy
   as an `.oxy` project.
2. While simulation runs, create a new project. Check that the 2D canvas and
   3D drape clear and garment export is unavailable.
3. Reopen the saved shirt. Edit a sleeve in 2D and check the 3D mesh updates.
   In Sewing, remove and recreate its closing seam and check the seam count.
4. In the piece-name field, try Undo and Escape. Check that the pattern
   history is preserved until you leave the field and undo a document edit.
5. Run and pause the drape, export a GLB from the editor, and validate it as
   shown above. Check both views at normal size and 800 × 500. Include
   screenshots and identify the platforms and input devices exercised.

[Normal window](images/editor-simulate.png) · [Narrow window](images/editor-narrow.png)

#### Shared panel selection

1. In Pattern, click each sleeve in 3D. Check the named row, properties,
   tinted 2D piece and highlighted sleeve agree. Repeat from the list and
   the 2D Select tool. Shift-click both sleeves and Ctrl-click one to remove it.
2. Click empty space to clear. Drag to orbit without selecting. Play and
   drag the shirt hem in Grab. Verify the cloth moves without a selection
   change. Pin and unpin a different piece without selecting it.
3. Return to Pattern and check a click selects again. Repeat at 800 × 500,
   using F over the pattern canvas to reframe after resizing.

[Selected sleeve](images/shared-selection.png) · [Narrow view](images/shared-selection-narrow.png)

#### Seam inspection

1. Select Left sleeve on the starter shirt. In Sewing, choose Inspect and
   click the curved cap in 2D. Verify the Front + Back to Left sleeve row,
   both armholes and the cap. Click the closing seam in 3D, then select
   the armhole from the list. Confirm the sleeve selection remains intact.
2. Isolate the sleeve with I, frame with Shift+F and maximize 3D. Reverse
   the seam. The cap arrow changes direction. Undo, then switch to Simulate,
   move the sleeve and undo. Restore visibility and Split. Check both
   camera targets and the particle and seam counts.
3. Return to Inspect and play. Check that the lines follow the drape.
   At 800 × 500 check the Inspect and Sew controls remain accessible.

[Split inspection](images/seam-split.png) · [Isolated sleeve](images/seam-isolated.png)

Run `cargo test -p oxy-app --bin oxydesigner seam_inspection -- --nocapture`.
On Linux the starter shirt retained 3,110 particles, 319 seam links and
zero pins through selection and isolation. A run of 1,000 CPU picks at the
sleeve cap averaged 6.7 µs per pick in the optimized test profile. This
measures projection and hit testing only and is a local reference.

#### Partial sewing

1. Choose Sewing → Inspect on the starter shirt. Select the left sleeve
   armhole and drag the cap start inward on the 2D curve. Shorten the
   corresponding armhole in 3D. Check the arrows, lengths and mismatch
   warning in both views. Orbit by dragging away from the handles.
2. Escape during a drag. The original endpoints should return. Undo and
   redo the last committed drag, then play and check the seam follows the
   garment. Check the same controls at 800 × 500.
3. Run `cargo test -p oxy-doc --test partial_sewing` to verify a curved
   opening. Two runs leave the middle third unstitched. Check both boundary
   samples are linked and the intervening vertices are free. The test also
   checks reversal, splitting, undo, the cuff pin and stale snapshot rejection.

[Edited sleeve](images/partial-sewing.png)

#### Direct partial seams

1. Delete a side seam on a copy of the starter shirt. In Sewing → Partial,
   drag part of the front edge in 2D and the matching back interval in 3D.
   Verify orange and green directions, length difference and matching marks.
   Undo and redo once. Repeat using only 3D, then only 2D.
2. Delete the left armhole seam. Shift-drag part of the front armhole,
   drag the back armhole to complete the first side, then drag the cap
   from front to back. Check playback and reopen the saved project.
   [Sleeve preview](images/direct-partial-sewing.png)
3. Cancel after the first range and confirm no new seam. Check orbit off
   the garment and the toolbar and Properties at 800 × 500.

Run `cargo test -p oxy-app --bin oxydesigner partial_` for the multi-edge
armhole, endpoint links, direction, undo/redo, archive round trip, invalid
ranges and cancellation. The `seam_inspection` test covers isolated and
stale 3D boundaries.

#### Notches and ease

1. In **Sewing**, select *Front + Back – Left sleeve* and pick *Notch* (`N`).
   Point at the sleeve cap: a second ring shows the point sewn to it.
2. Shift-click. Both sides get a notch joined by a solid line, and Properties
   lists the lengths between them. Drag the cap's notch: the ease moves from
   one section to the other. Undo and redo once each.
3. Click the cap elsewhere. Properties and the pattern check report that the
   notches do not match. Press Delete.
4. Point near one end of an edge, type 40 and press Enter. The notch lies
   40 mm from that end.
5. Click the corner where the armhole meets the shoulder, then the middle of
   the cap. They are matched.
6. Set *Ease* to a value that is not the difference. A warning names both.
   *Use difference* clears it.
7. Simulate, pause, add a pair and save. The drape stays, and the save says
   *with fitting*.

[Notches on a puffed sleeve](images/notches.png)

`cargo test -p oxy-pattern --test notches` covers pairing, reversal, corners
and spacing. `cargo test -p oxy-doc --test notches` checks that notches are
sewn vertex to vertex and that mirrors and undo follow.

A T-shirt whose 579 mm sleeve cap is gathered into a 442 mm armhole, on the
placeholder for 4 s (`oxy-cli drape`, Linux, one run each):

| | Even | Notched 120 mm from the underarm |
|---|---|---|
| Widest seam gap | 0.45 mm | 1.35 mm |
| Cloth below the skin | 0 | 0 |
| Cloth contacts | 232 | 441 |
| Time per step | 59.5 ms | 57.1 ms |

The notched seam closes less tightly because all 137 mm of fullness is held in
202 mm of armhole. The starter T-shirt has no notches and gives the same
metrics as before the change (0.18 mm).

![Even gathers on the left, gathers held at the shoulder on the right](images/notched-gathers.png)

#### Internal lines and darts

1. Open the tank top. Press `D` and drag from the front hem up into the
   piece. Point at the hem elsewhere, type `30x100` and press Enter. Each dart
   shows its sewn legs. Undo and redo once each.
2. Press `L` and click both side edges of the back. Check the line snaps to
   the edges and is selected. Bend it with `B`, undo, drag one end with `V`,
   undo, delete it and undo.
3. On the starter shirt draw a line across each sleeve 4 cm above the hem.
   Set 165° and reset the drape. The cuffs start turned up. Play and check
   they stay up and the sleeve seams close.

[Turned-up cuffs](images/fold-cuffs.png) · [Darts](images/darts.png)

`cargo test -p oxy-doc --release --lib` drapes the darts and cuffs. Linux
results with 12 mm sleeves on the placeholder body after 5 s:

| Cuff angle | Widest seam gap | Layers in contact |
|---|---|---|
| 90° | 0.3 mm | 0 |
| 165° | 0.8 mm | 318 |
| −165° (inwards) | 0.1 mm | 672 |

Against the previous solver (`oxy-cli drape`, median of three runs), the
T-shirt sample keeps its 0.18 mm seam gap and 365 body contacts and goes from
25.9 to 29.3 ms/step. The tank top goes from 0.47 to 0.56 mm, 294 to 334 body
contacts and 20.7 to 22.0 ms/step, because layers now also collide while
seams close. In rare runs a particle at a sharp corner of the box-shaped
placeholder arm still jumps briefly, with or without folds.

#### Linked mirrors

1. On the starter shirt delete the right sleeve, select the left one and
   choose **Add linked mirror**. The copy appears on the other arm and beside
   the pattern, named *Right sleeve*, with its underarm seam. The status bar
   says one seam to an unmirrored piece still needs sewing.
2. Drag a hem corner of each sleeve in turn. The other follows, mirrored, and
   a ring marks the matching point. Drag a corner across its own mirror: it
   must not stick.
3. Add a dart, undo it, sew the open armhole and play.
4. Choose **Unlink mirror** and check that a drag changes only one side.

[Linked sleeves](images/linked-mirror.png)

`cargo test -p oxy-doc --test linked` mirrors a half bodice, darts it, sews
the centres and drapes it on the placeholder. After 3 s on Linux the widest
seam gap was below 0.01 mm and the sides matched within 2.5 mm. The random
undo test in `--test history` compares every linked pair after each edit.

#### Fitting an imported body

1. On the starter shirt drop a body exported from OxyCharacter onto the
   window. The panels move around its trunk and the sleeves onto its arms. The
   status bar gives its height and anything the import corrected.
2. Undo once: the placeholder and the old placement return together. Redo.
3. Select a sleeve in Simulate. *Left arm* or *Right arm* is lit. Click other
   parts under **Hang from**, undo, then play.
4. Clear the selection and compare the **Body** measurements with the source.
5. Choose *File → Use placeholder avatar*. The garment moves back.
6. Import a mesh that is not a body. The status bar says so and the pieces
   stay.

[Arranged and draped on an imported body](images/fit-body.png)

Bodies are not kept in this repository. `OXY_BODY=body.glb cargo test -p
oxy-doc --release --test body` fits and drapes the shirt on one you supply
and is skipped without it. Linux results after 4 s, `oxy-cli drape` with and
without `--no-fit`, on OxyCharacter exports 1.66 m tall. No run ended with
cloth below the skin.

| Body | Garment | Seam gap, not fitted | Seam gap, fitted |
|---|---|---:|---:|
| A-pose | T-shirt | 9.53 mm | 0.84 mm |
| A-pose, no skeleton | T-shirt | 3.13 mm | 1.09 mm |
| A-pose, heavier | T-shirt | 103.65 mm | 1.22 mm |
| T-pose | T-shirt | 0.47 mm | 0.62 mm |
| A-pose | Tank top | 0.96 mm | 1.05 mm |
| T-pose | Tank top | 0.23 mm | 0.28 mm |

A run repeats exactly, but the unfitted results are very sensitive: the first
two bodies differ only by rounding. The placeholder result is unchanged at
0.18 mm. The front neckline still has a few edges stretched by more than
100% where the seams meet.

#### Adjusting joints

1. Import a body, drape the starter shirt and pause. Pick *Joints* and drag a
   knee. The drape and the view stay as they are.
2. Drag an elbow. Both elbows move and only the sleeves return to their
   arrangement on the new line. The status bar says how many pieces followed.
   Undo and redo once each.
3. Turn *Both sides* off and drag again: one side moves. Press Escape before
   release: nothing changes and there is no undo entry.
4. Drag a hip below the knee. The lines turn yellow with a reason, and release
   puts it back.
5. Select a joint, type a value and press Enter. Save, reopen and check it.
   With a drape the save says *with fitting*.
6. Choose *Find from shape*, then undo.
7. Import a mesh that is not a body, choose *Place joints* and hang a piece
   from a part. On the placeholder *Joints* is disabled.

[Joints on a draped body](images/joints.png)

`cargo test -p oxy-avatar` measures the placeholder with random joints that
pass the check, and `cargo test -p oxy-doc --lib fitting` checks which pieces
follow, their pins and undo.

#### Paused placement

1. Select both starter sleeves in Simulate. Drag the green Move handle.
   Press Escape before release and check both return with no undo entry.
2. Repeat and release. Undo and redo once each. Both sleeves should move
   together and the torso should stay put.
3. Isolate one sleeve, switch to Rotate and drag a ring. Save and reopen
   the project. Check the sleeve orientation, then start playback and
   verify Grab is active. Placement resets the edited drape and pins.

[Group move](images/placement-move.png) · [Sleeve rotation](images/placement-rotate.png)

#### View controls and isolation

1. Pin the front and a sleeve. Select the sleeve, press I and Shift+F.
   Only the sleeve and its pin should remain visible on the body. Restore
   with I and check the other pin returns. Run `cargo test --workspace
   --bin oxydesigner isolation_keeps -- --nocapture` to compare counts.
2. Use View to compare front, side and back, toggle wireframe and face
   colours, fade the avatar and return to perspective.
3. Pan and zoom, switch from Split to 3D to 2D and back, and verify both
   cameras retain their settings. Play in 2D and check the drape advances.

[Isolated sleeve](images/viewport-isolation.png) · [Narrow 3D view](images/viewport-3d-narrow.png)

The numbered sections below describe the broader validation plan.

## 1. Test pyramid

| Level | What | Tools | Where |
|-------|------|-------|-------|
| Unit | Math, curves, constraints (gradients), commands apply/revert | `cargo test`, `approx` | each crate |
| Property | Command apply→revert = identity; meshing invariants; serialisation round-trip | `proptest` | `oxy-pattern`, `oxy-mesh`, `oxy-doc` |
| Golden / snapshot | Project files, migrations, SVG/OBJ export text | `insta` | `oxy-doc`, `oxy-io` |
| Scene regression | Headless sim scenes with metrics checks | `oxy-cli` + `tests/scenes/*.oxy` | CI nightly |
| Visual regression | Rendered viewport images vs. references (perceptual diff) | headless wgpu + `image-compare` | CI nightly (Linux, lavapipe/SwiftShader) |
| Physical validation | Compare to published fabric tests | §3 | manual + nightly |
| Performance | Microbenchmarks + scene timings, tracked over time | `divan`/`criterion`, custom JSON results | CI nightly |
| Fuzz | Project loader, importers (OBJ, glTF, DXF, SVG) | `cargo fuzz` | weekly |
| UI smoke | Launch, scripted tool sequences via the command API | `oxy-cli --script` | CI |

## 2. Solver correctness tests

- **Constraint gradients:** finite-difference check for every constraint type
  (tolerance 1e-3 relative).
- **Energy behaviour:** an undamped hanging pendulum chain conserves energy
  within bounds; with damping it decays monotonically.
- **Rest state:** a flat sheet with no forces stays bit-identical.
- **Resolution independence:** drape sag of a hanging sheet varies < 5% between
  particle distance 10 mm and 30 mm.
- **Determinism:** run each scene twice (and with 1 vs. N threads in
  deterministic mode) and require identical hashes.
- **Collision:** projectile cloth at high speed vs. a thin box. Zero
  penetrations at default settings. A twisted tube self-collision scene has
  zero intersecting triangle pairs after 5 s.
- **Seams:** two panels sewn around a cylinder close to residual < 1 mm in
  under 2 s of sim time.

## 3. Physical validation scenes

These are standard textile tests that are well documented in public literature:

| Test | Measures | Expected behaviour |
|------|----------|--------------------|
| Cantilever bending (ASTM D1388 style) | bending length vs. bending stiffness | Bending length within ±10% of the analytic value for the chosen stiffness/density |
| Cusick drape (BS 5058 / ISO 9073-9 style) | drape coefficient, node count | Drape coefficient within published ranges for preset classes |
| Uniaxial tensile strip | stretch stiffness incl. nonlinearity | Force–strain curve matches the input curve within ±5% |
| Bias extension | shear stiffness | Shear angle vs. force consistent with input |
| Hanging sheet sag | gravity + stretch | Sag vs. analytic catenary-like estimate |

These tests validate the *mapping from physical parameters to the solver*.
Presets are tuned so that their drape coefficients fall in ranges published
for their fabric class.

## 4. Benchmark scenes (`tests/scenes/`)

| Scene | Particles | Purpose |
|-------|-----------|---------|
| `sheet_hang_10k` | 10k | baseline throughput |
| `tshirt_avatar` | ~15k | typical interactive garment |
| `dress_walk` | ~40k | animation + self-collision |
| `jacket_layers` | ~60k | layering, trims |
| `gown_100k` | 100k | GPU target |

Metrics recorded per run: ms/step (mean, p95), contacts/step, max penetration,
intersecting pairs, final energy, memory. Regressions > 10% fail the nightly
job.

## 5. CI pipeline

- **Per PR (all OSes):** `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test --workspace`, `cargo deny check`, doc build, a fast subset of
  scene tests (< 2 min), clean-room checklist in the PR template.
- **Nightly (Linux + one GPU runner if available):** full scene regression,
  visual regression, benchmarks with history, fuzzing smoke.
- **Release:** signed builds, installers (MSI, DMG notarised, AppImage/Flatpak),
  SBOM (`cargo cyclonedx`), licence report.
