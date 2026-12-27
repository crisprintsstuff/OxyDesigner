# Changelog

All notable changes to OxyDesigner are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) (pre-1.0, so minor versions may
break things). Release steps: [CONTRIBUTING.md](CONTRIBUTING.md#cutting-a-release).

## [Unreleased]

## [0.0.2-alpha.1] — 2026-12-27

### Added
- OxyPortal v1 worker with the desktop editor, separate recovery and verified
  Linux, Windows and universal macOS packages for stable and prerelease builds.
- *Notch* (`N`) marks points on piece edges. Shift-click a sewn edge to mark
  both sides at once, drag a notch along its edge, or type its position.
  When both sides of a seam have equally many notches they are sewn notch to
  notch, so gathers stay where you put them.
- Seams have an *ease*: how much longer one side is meant to be. Only other
  differences are reported. Properties lists the ease between notches.
- Project format 1.9 saves the ease.
- *Joints* in Simulate moves the joints of an imported avatar: drag them in 3D
  or type positions, on one side or both. Pieces on that part follow, the rest
  keep their drape and pins, and each move is one undo step. *Find from shape*
  measures the joints again, and *Place joints* adds them to a mesh in which
  no body was found.
- Garments fit imported bodies. Importing an avatar finds its joints, from
  its skeleton or its shape, and moves the pieces onto it in one undo step.
  Pins on moved pieces are cleared. *Hang from* in Simulate places a piece on
  the torso, waist, or either arm, forearm, leg or shin.
- Simulate shows the body's height, chest, waist, hips and arm length.
- Avatar import stands up Z-up bodies, turns them to face forwards, converts
  centimetres and decimetres, moves them onto the origin and says what it
  changed. Skinned glTF bodies import in the pose the file shows.
- `oxy-cli drape` moves the garment onto `--avatar` (`--no-fit` leaves it) and
  reports cloth below the skin.
- Project format 1.8 saves the avatar's landmarks.
- Linked mirrors: *Add linked mirror* copies the selected pieces to the other
  side of the body with their seams. Shape, line, dart, notch and sewing edits
  on either side then change both in one undo step. *Unlink mirror* makes them
  independent. Project format 1.7 saves the link.
- Internal line tool (`L`) for creases and drawing guides. Select a line to
  move, bend or delete it. Set a fold angle up to 170° outwards or inwards.
  Panels with straight creases, such as cuffs and hems, start already folded.
- Dart tool (`D`): drag from an edge to the tip, or type `30x100`. The dart
  is cut and its legs sewn together in one undo step. Existing seams keep the
  rest of the edge.
- Project format 1.6 saves fold angles.
- Sewing → Partial creates a seam directly from ranges dragged in 2D,
  3D or both. Preview lengths, direction and overlap before committing
  both sides in one undo step.
- Partial sewing in both views. In Sewing → Inspect, drag an endpoint
  along a straight or curved edge. Preview the length difference and
  overlapping stitches, then release to commit one undoable change.
- Format 1.5 saves an optional fitting snapshot in projects and recovery
  copies. Reopen to continue from the saved drape, motion and seam closure.
  Incompatible snapshots fall back to arrangement with authored pins intact.
- Editing a panel or changing its particle distance keeps the live drape
  and motion. Boundary pins follow edited edges. Simulate flags pins that
  could not bind and lets you remove them in one undoable step.
- Project format 1.4 saves the imported avatar surface, simulation controls
  and pins in projects and recovery copies. Each edit supports undo and redo.
  The CLI uses the same fitting data.
- Sewing now lets you inspect a seam from either view. Direction arrows
  follow the selected ranges on the 2D pattern and moving 3D cloth.
- Paused Move and Rotate handles for single panels and groups in Simulate.
  Each drag is undoable. Project format 1.3 saves the panel orientation.
- Split and single-pane layouts, selection framing, 3D isolation, orthographic
  views, cloth wireframe, face colours and adjustable avatar opacity.
- Shared panel selection across the 3D view, 2D patterns and piece list.
  Click a panel in Grab to inspect it, or Shift-click to toggle it.
- Starter-shirt regression test for sleeve edits and project reloads, plus
  an optional offscreen 3D timing test for Phase 1.

### Changed
- The tool rail scrolls in short windows, and measurements beside the cursor
  stay inside the pattern view.
- Self-collision stays on while seams close, ignores cloth next to a crease
  at any mesh size, and separates layers that already overlap gently instead
  of throwing them apart.
- Drawing guides no longer change the simulation mesh.
- The Pattern inspector calls the saved Hidden setting Exclude to clarify
  that it removes panels from simulation. Existing projects behave as before.
- Reorganized the roadmap and implementation plan into six phases, starting
  with interactive 3D editing and tracking apparel and digital garment
  workflows separately.
- Moving joints keeps the 3D view and shares the body's mesh between undo
  steps.
- New logo: a split teal ring in the menu bar, the window icon and the package
  icons. The README opens with the matching banner.

### Fixed
- `--screenshot` runs quit even when the project has unsaved changes.
- The offscreen rendering tests run one at a time. Starting several software
  Vulkan drivers at once is the likely cause of a rare CI crash.

## [0.0.1] — 2026-12-10

### Added
- Cloth simulation: XPBD solver with weft/warp stretch and shear in the
  grain frame, dihedral bending, progressive sewing, pins, grab-dragging,
  and avatar and floor contacts with friction (`oxy-sim`, `oxy-collision`).
- Sewing: a sew tool (`S`) that sews one edge to another; seams drawn in
  colour with matching marks; seam lengths, reverse and delete in the
  inspector.
- Cloth–cloth (self) collision: vertex–triangle contacts that keep cloth on
  the side it started on; off while seams close; toggle in Simulate.
- Export the draped garment as OBJ + MTL (File → Export garment).
- glTF binary (`.glb`) garment export: one mesh, node and double-sided PBR
  material per piece, UVs at real scale; the default in File → Export
  garment and chosen by extension in `oxy-cli drape --export`. CI checks
  every export with the Khronos validator.
- `oxy-cli drape` simulates a project (or the starter garment) on an avatar
  headlessly, prints metrics and can export the result.
- Multi-edge (N:M) sewing in the sew tool: Shift-click adds edges to the
  side being picked, Enter ends a side.
- Arrangement tilt (format 1.2) and *Left arm* / *Right arm* presets, so
  sleeves wrap around limbs held away from the body.
- A short-sleeved T-shirt starter (now the default; `--sample tank-top` in
  the editor, `--sample=t-shirt` in `oxy-cli drape`), with armhole seams
  sewn N:M to the sleeve caps.
- Editor `--select NAME` scripted option.
- Fabric library with eight project-authored presets, assignable to pieces.
- Per-piece 3D arrangement around the avatar (wrapped or flat).
- A starter sleeveless top sewn at the sides and shoulders.
- Workspaces (Pattern, Sewing, Fabric, Simulate) in the Oxy family design
  language shared with OxyCharacter: tool rail, tool-options bar, inspector
  cards, status bar, Roboto type and original icons.
- Scripted options for headless screenshots, plus `--version` and `--help`.
- Release packaging: Linux tar.gz and AppImage, Windows zip and installer,
  universal macOS disk image, built and checked by
  `.github/workflows/release.yml`.

### Changed
- CI: pull requests no longer wait for a hosted macOS runner. They get a
  macOS-target clippy cross-check on Linux; native macOS tests run after
  merges, nightly and on demand (`macos.yml`).
- Project format 1.1: pieces gain optional `arrangement` and `fabric`
  fields; format 1.2 adds the optional arrangement `tilt`. Files from 1.0
  and 1.1 still open.
- The editor binary is now `oxydesigner` (was `oxy-app`).
- The placeholder figure stands in an A-pose with touching parts.
- `tools/release/package.sh` uses installed `linuxdeploy`/`appimagetool`
  (or `LINUXDEPLOY`/`APPIMAGETOOL`) when present and downloads them otherwise.

### Fixed
- Rebuild the 3D garment on project switches and prevent export of a previous
  project's drape.
- Run cloth simulation and drape rebuilds on a background worker with a fixed
  timestep independent of viewport redraws.
- Keep undo, redo, and canvas shortcuts separate from text edits. Cancel a
  piece rename with Escape and display platform-specific menu shortcuts.
- Keep the current project name beside the workspace tabs and give icon
  buttons accessible names and visible focus. Keep both views visible in
  narrow windows.
