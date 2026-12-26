# AGENTS.md — instructions for AI coding agents

This file tells AI agents (Claude Code, Codex, Copilot, Cursor and others) how
to work on OxyDesigner. Humans should start with
[CONTRIBUTING.md](CONTRIBUTING.md); the two agree, and where they differ,
CONTRIBUTING.md and the documents it links win. The structure follows the
sister project [OxyCharacter](https://github.com/crisprintsstuff/OxyCharacter)'s
AGENTS.md.

## Project in one paragraph

OxyDesigner is a clean-room, Rust-native **3D garment design and cloth
simulation** application (MIT OR Apache-2.0). You draft 2D sewing patterns,
sew their edges together, assign fabrics, arrange the pieces around an
avatar and drape them with an XPBD cloth solver. Plan and status:
[docs/ROADMAP.md](docs/ROADMAP.md) and
[docs/IMPLEMENTATION_PLAN.md](docs/IMPLEMENTATION_PLAN.md). Design:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md),
[docs/PATTERN_SYSTEM.md](docs/PATTERN_SYSTEM.md),
[docs/SIMULATION.md](docs/SIMULATION.md),
[docs/RENDERING_AND_UI.md](docs/RENDERING_AND_UI.md). Decisions:
[docs/adr/](docs/adr/).

## Repository layout

```
crates/
  oxy-math       glam re-exports, AABBs, rays, 2D curves, polygons, Transform2   (no GPU)
  oxy-pattern    pattern model, Recorder/Patch, edit ops, lint, snapping,
                 piece meshing, Arrangement (3D placement)                       (no GPU)
  oxy-mesh       TriMesh, constrained Delaunay + refinement, primitives          (no GPU)
  oxy-material   Fabric parameters in physical units, presets                    (no GPU)
  oxy-collision  triangle BVH, closest-point queries                             (no GPU)
  oxy-sim        XPBD cloth: membrane, bending, seams, pins, drag, body and
                 self contacts                                                   (no GPU)
  oxy-avatar     import corrections, landmarks, measurements, body-part anchors  (no GPU)
  oxy-doc        Document, commands, undo/redo, selection, .oxy projects,
                 drape builder (pattern → ClothWorld), fitting pieces to a body,
                 sample garments                                                 (no GPU)
  oxy-io         OBJ/glTF mesh import, glTF (.glb) and OBJ + MTL garment export  (no GPU)
  oxy-render     wgpu offscreen views: 3D viewport and 2D pattern canvas
  oxy-app        eframe + egui editor, binary `oxydesigner`
  oxy-cli        headless tool: `oxy-cli drape` (simulate, metrics, export)
assets/          fonts/ (Roboto) and PROVENANCE.md (the asset ledger)
docs/            design docs, adr/, release-notes/
tools/release/   packaging, verification, signing, installer, icon
tools/validate-gltf/  Khronos glTF validator harness (npm)
xtask/           `cargo xtask ci`
```

## Commands

Run these before every commit; CI runs the same checks:

```bash
cargo xtask ci        # fmt --check, clippy -D warnings, tests, rustdoc -D warnings
```

Run a chained check with `&&` or `set -e` so a failing step stops the commit.
Useful extras:

```bash
cargo run --release -p oxy-app                     # the editor
cargo run --release -p oxy-app -- shirt.oxy        # open a project
cargo run --release -p oxy-app -- --workspace simulate --simulate --frames 240 --screenshot out.png
cargo test -p oxy-doc --release --lib drapes       # the starter garments drape (slow in debug)
cargo run -p oxy-cli --release -- drape --sample=t-shirt   # headless drape metrics (ms/step, seam gap, contacts)
cargo test -p oxy-doc --release --lib tank_top_metrics -- --ignored --nocapture   # with/without self-collision
OXY_BODY=body.glb cargo test -p oxy-doc --release --test body   # fit and drape on a real exported body
UPDATE_GOLDEN=1 cargo test -p oxy-doc --test project   # accept an intentional pattern.json change
cargo run -p oxy-cli --release -- drape --sample=t-shirt --export /tmp/t.glb && \
  (cd tools/validate-gltf && npm install && node validate.mjs /tmp/t.glb)   # glTF validity
```

For rendering and UI changes, review a screenshot and run the affected
[desktop smoke checks](docs/TESTING_AND_VALIDATION.md#desktop-smoke-test). Release builds take a few minutes from
scratch; incremental builds are seconds.

## Architecture invariants (do not break)

1. **Headless core.** Only `oxy-render` and `oxy-app` depend on `wgpu`; only
   `oxy-app` depends on `egui`/`eframe`/`winit`. Lower crates never depend on
   higher ones (crate graph in ARCHITECTURE.md §2). `oxy-sim` does not depend
   on `oxy-pattern`; `oxy-doc::drape` connects them.
2. **The 2D pattern is the source of truth** (ADR-0006). Simulation meshes,
   seam links and the 3D drape are derived from it and may be rebuilt at any
   time. Anything that must be saved belongs in the pattern/document.
3. **Every edit is a command** (ADR-0005). Change a pattern only through a
   `PatternCommand` run by `Document::execute`, which records an exact
   undo/redo patch. Drags use `merge_key` and end with `end_interaction`.
4. **The project format is user data** (`oxy-doc::project`, FILE_FORMATS.md).
   Add fields with `#[serde(default)]` and bump the *minor* version; anything
   incompatible bumps the *major* version and adds a `migrate` step with a
   test that opens a file from the older version. Never regenerate
   `sample_v1_0.oxy` or older golden files; add a new golden file instead.
   Loading never panics on a damaged file.
5. **Units and axes.** Metres everywhere (`f64` in 2D pattern space, `f32` in
   3D). Y up, floor at y = 0, the avatar faces +Z and its left is +X (the
   same convention as OxyCharacter, so its exports drape without conversion).
6. **Solver changes come with numbers.** Constraint gradients need
   finite-difference tests; behaviour changes need scene metrics before and
   after (seam gap, strain, penetration, ms per step) in the commit or PR.
7. **The Oxy family design language** (ADR-0007). Colours, radii and widget
   painters live in `crates/oxy-app/src/theme.rs` and match OxyCharacter's;
   `palette_matches_the_oxy_family` pins them. Change tokens in both
   repositories or not at all. Icons are original geometry drawn in code.
8. **Colours for the wgpu views are display values** (`theme::render_rgba`);
   converting theme colours to linear first makes the views far too dark.
   glTF material colours, by contrast, are linear (`glb_export` converts).
9. **glTF output stays valid.** Garment `.glb` exports must pass the Khronos
   validator with 0 errors and 0 warnings (`tools/validate-gltf`, run in CI).

## Hard rules

- **Clean room.** Read [docs/CLEAN_ROOM_POLICY.md](docs/CLEAN_ROOM_POLICY.md).
  Never decompile or reverse-engineer commercial garment software, never use
  its assets, fabric presets, file formats, screenshots, icons, UI wording or
  distinctive feature names, and never describe OxyDesigner as a version of
  or replacement for a trademarked product. Work from public papers and our
  own specs; cite papers in comments.
- **Assets.** Only original, CC0 or compatibly licensed files, each with a row
  in [assets/PROVENANCE.md](assets/PROVENANCE.md) (author, method, licence,
  date). Fabric presets are authored by the project from published ranges.
- **Licences.** Dependencies must pass `cargo deny` (`deny.toml`). Never copy
  GPL/AGPL code.
- **`unsafe`** is denied workspace-wide. Only the crates CONTRIBUTING.md names
  may allow it, each block with a `// SAFETY:` comment.
- **No `unwrap()` in library code** outside tests; use `expect` with a reason
  for true invariants.
- **No network access from the editor or CLI.** Only release CI downloads
  packaging tools.
- **Never lose user data.** Saves are atomic; autosave writes a separate
  recovery file.

## Working with OxyCharacter

OxyCharacter is a separate repository with its own AGENTS.md. Interop is by
file format (glTF avatars) and shared conventions (units, axes, design
tokens). Don't change OxyCharacter from this repository's work; describe what
you need there as an issue.

## Workflow

- **Branch and pull request.** Never push to `main` directly. Work on a
  feature branch, open a pull request (template:
  `.github/pull_request_template.md`), and let a maintainer merge it. Don't
  merge or approve your own PRs unless the maintainer explicitly asks.
- **Releases.** Prepare and rehearse the release on a branch, then give the
  maintainer the PR, package results, and intended tag. The maintainer merges
  the PR and publishes the GitHub Release with the matching tag on the merged
  commit on `main`. Ask for explicit authorization before merging, tagging,
  or publishing on the maintainer's behalf. Follow [CONTRIBUTING.md](CONTRIBUTING.md#cutting-a-release).
- **Commits** are titled `<crate>: <imperative summary>` (or `docs:`,
  `ci:`, `release:`), explain *why* in the body, and are signed off
  (`git commit -s`, DCO).
- **Keep docs current in the same change:** [CHANGELOG.md](CHANGELOG.md)
  (*Unreleased*), [docs/ROADMAP.md](docs/ROADMAP.md) (status, "Last
  updated"), the checkboxes in IMPLEMENTATION_PLAN.md, the README for
  user-visible behaviour, the design doc you touched, and an ADR for
  decisions that constrain future work.
- **Tests with every change:** unit tests in the crate you changed; command
  and format tests in `oxy-doc`; GPU tests in `crates/oxy-render/tests/
  headless.rs` (they skip without an adapter unless `OXY_REQUIRE_GPU=1`).
- **Be honest in summaries and PR descriptions:** say what was verified and
  how (unit tests, scene metrics, headless screenshot, GPU tests on
  lavapipe), what wasn't, and known limitations. Never claim something works
  on a real GPU, on Windows/macOS or with a particular avatar unless it was
  run there.
- If CI fails because a new Rust release added lints, fix the code.
- **CI layout.** PRs run Linux and Windows tests plus a macOS *cross-check*
  (`clippy --target aarch64-apple-darwin` on Linux). Native macOS tests are
  in `.github/workflows/macos.yml` (push to `main`, nightly,
  `workflow_dispatch`); after a merge, check that run and fix a failure in
  the next PR. A job cancelled with "not acquired by Runner" is GitHub
  capacity, not the code: re-run it once at most.

## Environment notes for cloud agents

- Headless runs: `apt-get install libxkbcommon-x11-0 mesa-vulkan-drivers xvfb`,
  then `Xvfb :99 &`, `DISPLAY=:99`,
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`, and unset
  `WAYLAND_DISPLAY`. Software rendering gives 20–30 FPS; that's expected.
- GPU tests in CI: `OXY_REQUIRE_GPU=1 WGPU_BACKEND=vulkan cargo test --workspace`.
- The editor's scripted options (`--workspace pattern|sewing|fabric|simulate`,
  `--sample t-shirt|tank-top`, `--simulate`, `--select-first`, `--select NAME`,
  `--select-seam`, `--mesh-preview`,
  `--frames N`, `--screenshot out.png`, `--version`, `--help`) cover most UI
  states without clicking.
