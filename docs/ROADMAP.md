# OxyDesigner roadmap

*Last updated 2026-12-27 · v0.0.2-alpha.1*

Our goal is **functional feature parity with both CLO and Marvelous Designer**.
A pattern maker should be able to produce a graded, sewable pattern. A character
artist should be able to deliver the same design as a textured, animated garment.
Both outcomes matter. Success in one cannot stand in for the other.

Use the public [CLO](https://support.clo3d.com/hc/en-us/categories/115000064648-Manual)
and [Marvelous Designer](https://support.marvelousdesigner.com/hc/en-us/categories/51985515993625-Manual)
manuals to identify user tasks. Specify behaviour independently under our
[clean-room policy](CLEAN_ROOM_POLICY.md). Keep Oxy controls, original assets
and open exchange formats. Proprietary formats and vendor-specific services
are outside scope.

## Current status

[OxyPortal integration](OXYPORTAL.md) shares the editor with a v1 worker.
Package verification covers stable and prerelease versions. Catalog listing
and native release rehearsals are separate distribution checks.

The editor already has a resizable 3D and 2D split, camera navigation, cloth
grabbing and pinning, static avatar import, placement on body parts and a
placeholder body. The 2D editor supports curves, snapping, numeric drafting, undo, meshing
and many-to-many sewing. Create and edit partial seams on straight or
curved edges in either view. A seam can combine 2D and 3D picks.

A background XPBD solver handles directional stretch, bending, progressive
sewing, body contact and vertex–face self-contact. Eight fabric presets,
headless metrics, GLB and OBJ/MTL export and desktop packaging are in place.
Live pattern edits transfer drape and motion to the new mesh. Explicit
placement restarts the moved panels. Isolation affects only the 3D display.
Exclude removes a panel from simulation. [Version 0.0.2-alpha.1](release-notes/v0.0.2-alpha.1.md) writes project
format 1.9. It saves the body and landmarks, pins, simulation controls, fold
angles, linked mirrors, seam ease and an optional snapshot of the drape.

All five Phase 1 workspace items are implemented. The [starter-shirt baseline](TESTING_AND_VALIDATION.md#phase-1-starter-shirt-baseline)
covers edits, reload and offscreen timing. Selection now links the
3D garment, 2D patterns and piece list. Split and single-pane layouts,
orthographic views, selection framing, wireframe, face colours, avatar
opacity and temporary isolation are in place. Paused Move and Rotate
handles place visible panels together in one undo step. [Seam inspection](TESTING_AND_VALIDATION.md#seam-inspection)
links edge ranges and sewing directions across both views and the seam list.
Phase 2 includes [authored scene data](adr/0009-fitting-scene.md) and
[live remeshing](TESTING_AND_VALIDATION.md#phase-2-live-remeshing).
[Save and resume](TESTING_AND_VALIDATION.md#phase-2-snapshot-restore) passes
the M2 cuff workflow. Phase 3 now includes [partial sewing](TESTING_AND_VALIDATION.md#partial-sewing).
[Internal lines and darts](TESTING_AND_VALIDATION.md#internal-lines-and-darts)
cover creases, turned-up cuffs and hems, and darts cut from an edge.
[Linked mirrors](TESTING_AND_VALIDATION.md#linked-mirrors) keep both sides of a
garment in step. [Imported bodies](TESTING_AND_VALIDATION.md#fitting-an-imported-body)
are measured and the garment moves onto them. Their joints can be
[adjusted by hand](TESTING_AND_VALIDATION.md#adjusting-joints). [Notches and ease](TESTING_AND_VALIDATION.md#notches-and-ease)
control where fullness goes in a seam. Cutting and joining pieces is next for
drafting.

## Delivery sequence

The [implementation plan](IMPLEMENTATION_PLAN.md) maps these six phases to
existing engineering packages. Older phase numbers in design notes refer to
the original package groups P0–P7. Milestones describe demonstrations and
do not assign dates, tags or release versions.

### Phase 1 — Interactive 3D workspace

Select panels and seams across the 3D view, pattern canvas, object list and
inspector. Add placement handles, orthographic views, frame selection,
single-pane layouts, face orientation, wireframe, avatar transparency and
seam direction overlays. Separate temporary isolation from freeze and
simulation exclusion. Start recording performance and fitting baselines here.

**M1** Select the left sleeve on the body, isolate it, inspect its armhole
in both views, move it while paused and undo. Restore the split without
losing camera state. Isolation must leave particle and seam counts unchanged.

### Phase 2 — Resume a fitting

Keep authored attachments stable across remeshing. Transfer the drape and
velocity of edited panels. Persist the body, constraints and settings with
an optional validated snapshot. Support missing assets, recovery and older files.

**M2** Pin a cuff, widen the sleeve by 20 mm, change particle spacing, undo
and redo, save, quit and reopen. The pin stays on the cuff, the torso stays
draped and the same body returns. Reject a stale snapshot without losing edits.

### Phase 3 — Draft, sew and arrange (alpha)

Complete internal darts, cutting, notches and seam walking. Edit partial
seams and ease in either view. Add measured bodies, landmarks and reusable placement anchors. Test OxyCharacter and unrelated
mesh imports. Start printable output once cutting contours are reliable.

**M3** A new tester drafts and drapes a T-shirt from a blank project in under
30 minutes, including under three minutes sewing and one minute arranging.
Repeat the workflow on a mirrored darted bodice with a partial opening.

### Phase 4 — Reliable fit and fabric behaviour

Complete edge–edge and continuous collision handling, layer ordering, editable
physical fabrics and fit analysis. Validate pressure before showing physical
units. Track simulation speed and interactive frame time independently.

**M4** A controlled 10% extension reads correctly along the loaded axis.
A tight armhole reveals directional strain. A two-layer cuff settles without
persistent crossing. Target 30 simulation steps/s at 10,000 particles on an
eight-core desktop and 60 UI frames/s under load. Publish hardware and results.

### Phase 5 — Construction through complete garments (beta)

Build original examples in order. Each becomes a regression test and a tutorial.

| Garment | M5 demonstration |
|---|---|
| Pleated skirt | Resize an elastic waistband and retain the direction of folds and gathers |
| Zip hoodie | Open the zip halfway, re-drape and keep pockets, ribbing and hood lining attached |
| Dress shirt | Fasten and undo buttons at the placket and cuffs without distorting the collar |
| Lined jacket | Reopen with lapels, interfacing, fasteners, piping and topstitch intact and lining inside |
| Fitted trousers | Fit darts, waistband, fly and pockets, then check dimensions against the pattern |

### Phase 6 — Production delivery

Start each track as soon as its dependencies allow. Use one shared garment
to verify that a pattern change reaches every output.

| Track | M6 demonstration |
|---|---|
| Apparel | Print an actual-size 100 mm square, sew a sample, verify five graded sizes, exchange DXF and check consumption and the tech pack |
| Digital garment | Open textured GLB and USD in Blender, verify scale, seam treatment, graphics, UVs and normals, then check baked detail on a lower-resolution mesh |
| Motion | Record a 30-second walk on a skinned body, reopen the cache and compare sampled frames in a second tool |

## Measuring parity

For each reference application, record the public workflow, review date,
OxyDesigner package, sample, expected result and evidence in the tracking
issue. Mark each task missing, partial, verified or explicitly out of scope
with a reason. Revisit gaps at each milestone. The examples above establish
minimum coverage. Claim parity only after reviewing both inventories and
verifying every in-scope workflow independently.

### Initial comparison cases

These cases link public descriptions of user tasks to tests we can run on
our own assets. Status reflects OxyDesigner v0.0.2-alpha.1.

| Reference workflow | Status | Evidence needed |
|---|---|---|
| [CLO · sewing in 3D](https://support.clo3d.com/hc/en-us/articles/360007863993-3D-Sewing) | Partial | M3 create, inspect and edit on the body. Testers still need to time the full shirt workflow |
| [Marvelous Designer · partial sewing](https://support.marvelousdesigner.com/hc/en-us/articles/47358239854361-Free-Sewing-2D) | Partial | M3 direct curved ranges and an unsewn opening tested. Notches match both sides and hold ease in place |
| [Marvelous Designer · arrangement](https://support.marvelousdesigner.com/hc/en-us/sections/51986702397337-Arrangement) | Partial | M3 both sleeves move onto an imported body's arms. joints can be adjusted by hand. Timings remain open |
| [CLO · fit analysis](https://support.clo3d.com/hc/en-us/articles/360052622933-CLO-Garment-Fit-Maps-Guide) | Missing | M4 compare the displayed result with the measured swatch |
| [CLO · grading](https://support.clo3d.com/hc/en-us/sections/115003621087-Grading) | Missing | M6 verify the size table against five exported outlines |
| [Marvelous Designer · retopology](https://support.marvelousdesigner.com/hc/en-us/sections/51986971947033-Retopology) | Missing | M6 compare silhouette and UV landmarks before and after mesh reduction |

### Release readiness

Track release readiness separately. Resolve critical defects, document
supported workflows and check accessibility and packaging across platforms.
Follow [Contributing](../CONTRIBUTING.md#cutting-a-release) for release PRs,
rehearsal, maintainer approval and publication.

## Post-1.0 directions

- Fabric parameter estimation from physical tests (photo-based drape fitting)
- Machine-learned fast drape previews
- Collaborative/cloud editing, web build (wgpu → WebGPU)
- Knitwear/yarn-level simulation
- VR fitting view

## Risk register

| Risk | Impact | Mitigation |
|------|--------|-----------|
| Solver instability / tunnelling in self-collision | High | Start with proven, published methods (XPBD + substeps + repulsion + CCD fallback); dedicated regression scenes; start baselines in Phase 1 and validate in Phase 4 |
| Performance below interactive rates | High | Profile from day 1 (`tracy`), data-oriented SoA layouts, rayon, GPU path in Phase 6 |
| Re-meshing during live edits breaks simulation state | Medium | Barycentric remapping of state from old to new mesh ([SIMULATION.md](SIMULATION.md) §9) |
| Clean-room contamination | High | Written policy, contributor attestation, original assets only, review checklist |
| UI complexity / scope creep | Medium | Strict milestone exit criteria; features gated by the roadmap |
| FBX / Alembic ecosystem gaps in Rust | Low | Prefer glTF/USD; optional C/C++ bridges behind cargo features |
| Avatar assets licensing | Medium | Build our own base meshes or use CC0 assets with recorded provenance |
