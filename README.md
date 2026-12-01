# OxyDesigner

**OxyDesigner** is an open, clean-room, Rust-based 3D garment design and cloth
simulation application. You draft 2D sewing patterns, sew them together, drape
them on a 3D avatar with a physically based cloth solver, then render, animate
and export the result.

> **Status:** Pre-alpha. You can draft pieces in 2D, sew edges together,
> assign fabrics, arrange pieces around an avatar and drape them with the
> cloth solver (with cloth–cloth collision), grabbing and pinning cloth while
> it runs, and export the result as glTF or OBJ. 3D sewing, layering, trims
> and animation are not there yet. See
> [`docs/ROADMAP.md`](docs/ROADMAP.md).

> **Clean-room notice:** OxyDesigner is an independent project. It is not
> affiliated with, endorsed by, or derived from the source code, binaries,
> assets, documentation or file formats of any commercial garment-design
> product. Marvelous Designer and CLO are trademarks of CLO Virtual Fashion
> Inc. They are mentioned here only to describe the *category* of software. All
> contributors must follow [`docs/CLEAN_ROOM_POLICY.md`](docs/CLEAN_ROOM_POLICY.md).

---

## Goals

- **Pattern-first workflow.** Garments are built the way real tailors build
  them: flat 2D pattern pieces, seams, darts, pleats and notches, then sewing
  into 3D.
- **Physically plausible fabric.** An anisotropic, measurable cloth model
  (warp/weft stretch, shear, bending, density, friction, thickness) running on a
  robust solver with cloth-body and cloth-cloth (self) collision.
- **Interactive.** Drag, pin and edit while the simulation runs. Edits in 2D
  update the 3D garment live.
- **Open pipelines.** Import avatars and animation from OBJ / glTF / FBX(via
  conversion) / USD; export garments as OBJ, glTF, USD and point caches;
  patterns as SVG, PDF and DXF (AAMA/ASTM).
- **Fast and portable.** Pure Rust core, `wgpu` rendering (Vulkan / Metal /
  DX12), multi-core CPU solver with an optional GPU compute solver. Runs on
  Linux, Windows and macOS.
- **Scriptable and headless.** A CLI and a scripting API for batch draping,
  grading and automated pipelines.

## Non-goals

- Reading or writing proprietary file formats of other products (see the
  clean-room policy).
- Pixel-for-pixel replication of any other product's UI, icons, or wording.
- Being a general-purpose DCC / modelling tool.

## Feature overview (target for 1.0)

| Area | Features |
|------|----------|
| 2D Pattern | Polygon/rectangle/ellipse tools, Bézier & spline edges, internal lines & shapes, darts, notches, seam allowance, mirrored/linked pieces, trace from 3D, grainline, sizes & grading |
| Sewing | Segment-to-segment and free (multi-segment, N:M) sewing, seam types, seam reversal, auto-detect |
| 3D | Placement anchors on avatar, simulation, drag/pin/tack, freeze, layering, fold lines, strengthen, shrink, pressure, elastic |
| Fabric | Physical parameter sets, presets, PBR textures, UVs from pattern space, print placement, topstitching |
| Trims | Buttons & buttonholes, zippers, elastic bands, rigid trims, graphics |
| Avatar | Import rigged meshes, measurements, poses, motion import, collision layers |
| Animation | Record simulation over avatar motion, keyframed pins/wind, cache playback |
| Analysis | Strain, stress and pressure/fit maps |
| Output | Real-time PBR viewport, offline path-traced stills, OBJ/glTF/USD/point-cache export, quad remeshing, UV export, pattern export |
| Automation | CLI batch drape, scripting API, plugin API |

## Documentation

| Document | Contents |
|----------|----------|
| [`docs/ROADMAP.md`](docs/ROADMAP.md) | Phases, milestones, timeline, exit criteria |
| [`docs/IMPLEMENTATION_PLAN.md`](docs/IMPLEMENTATION_PLAN.md) | Work packages per phase, tasks, acceptance criteria |
| [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) | Crate layout, data flow, threading, dependency choices |
| [`docs/PATTERN_SYSTEM.md`](docs/PATTERN_SYSTEM.md) | 2D pattern data model, editing, meshing, grading |
| [`docs/SIMULATION.md`](docs/SIMULATION.md) | Cloth model, solver, sewing, collision, GPU path |
| [`docs/RENDERING_AND_UI.md`](docs/RENDERING_AND_UI.md) | Renderer, viewport, editor UX, tools, undo/redo |
| [`docs/FILE_FORMATS.md`](docs/FILE_FORMATS.md) | Native project format, import/export formats |
| [`docs/TESTING_AND_VALIDATION.md`](docs/TESTING_AND_VALIDATION.md) | Test strategy, physical validation, benchmarks, CI |
| [`docs/CLEAN_ROOM_POLICY.md`](docs/CLEAN_ROOM_POLICY.md) | Rules that keep the project legally clean |
| [`docs/GLOSSARY.md`](docs/GLOSSARY.md) | Garment and simulation terminology used in the codebase |
| [`docs/adr/`](docs/adr/) | Architecture Decision Records |
| [`CONTRIBUTING.md`](CONTRIBUTING.md) | How to contribute, code style, review rules |

## Planned workspace layout

```
OxyDesigner/
├── Cargo.toml              # workspace
├── crates/
│   ├── oxy-math/           # vectors, curves, 2D/3D geometry utilities
│   ├── oxy-pattern/        # 2D pattern model: pieces, edges, seams, grading
│   ├── oxy-mesh/           # triangulation, remeshing, half-edge mesh, UVs
│   ├── oxy-material/       # fabric parameters, presets, unit conversion
│   ├── oxy-collision/      # BVH, SDF, spatial hashing, CCD
│   ├── oxy-sim/            # cloth solver (CPU), constraints, sewing
│   ├── oxy-sim-gpu/        # wgpu compute solver (Phase 6, not yet created)
│   ├── oxy-avatar/         # skinned avatars, poses, measurements
│   ├── oxy-doc/            # document model, commands, undo/redo, project I/O
│   ├── oxy-io/             # OBJ/glTF/USD/DXF/SVG import/export
│   ├── oxy-render/         # wgpu renderer (viewport + 2D canvas)
│   ├── oxy-app/            # desktop application (winit + egui)
│   ├── oxy-cli/            # headless batch tool
│   └── oxy-script/         # scripting API (Phase 7, not yet created)
├── assets/                 # original, project-owned avatars, fabrics, icons
├── tests/scenes/           # regression scenes
├── docs/
└── xtask/                  # build/release tooling
```

## Building

```bash
rustup toolchain install stable
cargo xtask ci            # fmt + clippy + tests, same as CI
cargo test --workspace
cargo run -p oxy-app --release              # open the app (binary: oxydesigner)
cargo run -p oxy-app --release -- body.glb  # open with a mesh loaded
cargo run -p oxy-app --release -- shirt.oxy # open a project
# headless drape with metrics, exported as glTF (or .obj for OBJ + MTL):
cargo run -p oxy-cli --release -- drape shirt.oxy --avatar body.glb --seconds 4 --export shirt-draped.glb
cargo run -p oxy-cli --release -- drape --sample=t-shirt
# headless screenshot of a workspace after 240 simulated frames:
cargo run -p oxy-app --release -- --workspace simulate --simulate --frames 240 --screenshot out.png
```

The editor shares the Oxy family look with
[OxyCharacter](https://github.com/crisprintsstuff/OxyCharacter): workspace
tabs along the top (**Pattern**, **Sewing**, **Fabric**, **Simulate**), the
tool rail on the left, the 3D view and 2D pattern canvas in the middle, and an
inspector (a browser card above a properties card) on the right. It starts
with a short-sleeved T-shirt (front, back and two sleeves, eight seams) on a
placeholder figure: press **Space** to drape it.

- **Pattern:** draw and edit pieces; the inspector sets each piece's name,
  particle distance, grainline, seam allowance, layer, and hidden/frozen
  state, and lists pattern checks.
- **Sewing:** the sew tool (`S`) sews one edge to another: click an edge near
  where the seam starts, then the matching edge near the same end. To sew
  several edges to several edges (an armhole on the front and back to a
  sleeve cap), Shift-click to add edges to the side you are picking; a plain
  click or Enter ends the side. Seams are
  drawn in colour with matching marks; the inspector shows side lengths and
  reverses or deletes seams.
- **Fabric:** pick a preset (jersey, poplin, denim, silk, wool, chiffon,
  fleece, leather) and assign it to the selected or all pieces.
- **Simulate:** place each piece in front of, behind or beside the avatar
  (angle, tilt, height, distance, wrap or flat; *Left arm* / *Right arm* wrap
  a sleeve around the placeholder's arms), run and pause the simulation
  (`Space`), reset the drape, and tune substeps, sewing speed, damping,
  gravity, the floor and self-collision. In 3D, the **Grab** tool drags
  cloth while it simulates and the **Pin** tool pins or unpins cloth with a
  click. *File → Export garment…* saves the drape as glTF (`.glb`, the
  default) or OBJ + MTL, with one part per piece, UVs at real scale and
  fabric colours.

In the app: **3D view** — left-drag orbits, right/middle-drag or Shift+drag
pans, scroll zooms, `F` frames everything. **2D canvas** — a toolbar on the
canvas switches tools (hotkeys in brackets): **Select** (`V`) clicks to select
pieces or points (Shift/Ctrl adds), drags them, drags curve handles, and
box-selects on empty space; **Polygon** (`P`), **Rectangle** (`R`) and
**Ellipse** (`E`) draw new pieces; **Add point** (`A`) splits an edge;
**Bend** (`B`) curves an edge through the cursor. Points snap to corners,
edge midpoints, edges and a 10 mm grid (hold Alt to disable; Shift gives
15° steps). While drawing, type a length in mm (or `300x200` for a
rectangle) and press Enter. Right/middle-drag pans, scroll zooms at the
cursor, `F` frames, `Esc` cancels, `Delete` removes selected pieces; *Edit*
also rotates and flips them. *Edit* has undo/redo
(`Ctrl+Z`, `Ctrl+Shift+Z` or `Ctrl+Y`) and adds rectangle/ellipse pieces.
*File* creates, opens and saves `.oxy` projects (`Ctrl+N`, `Ctrl+O`, `Ctrl+S`,
`Ctrl+Shift+S`). Unsaved work is autosaved every two minutes and offered back
after a crash. Import meshes with *File → Import mesh…* or by dropping a file
on the window (dropping a `.oxy` file opens it as a project).

Release packages (Windows installer and zip, universal macOS disk image,
Linux AppImage and tar.gz) are built by `.github/workflows/release.yml`; see
[CONTRIBUTING.md](CONTRIBUTING.md#cutting-a-release). No release has been
published yet. Changes are listed in [CHANGELOG.md](CHANGELOG.md); AI coding
agents follow [AGENTS.md](AGENTS.md).

On Linux the app needs the usual desktop libraries at runtime (X11 or
Wayland, `libxkbcommon`, and a Vulkan driver).

## License

Licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions. See
[`docs/adr/0001-language-and-license.md`](docs/adr/0001-language-and-license.md).
