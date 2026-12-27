![OxyDesigner: open-source garment design and cloth simulation](docs/images/banner.jpg)

# OxyDesigner

An open-source garment design and cloth simulation app in Rust. Draft 2D
sewing patterns, sew and drape them on a 3D avatar, and export the garment as
glTF or OBJ.

![OxyDesigner showing a draped T-shirt beside its four sewing pattern pieces](docs/images/editor-simulate.png)

- [Roadmap](docs/ROADMAP.md) for current status and milestones
- [Contributor guide](CONTRIBUTING.md), [agent instructions](AGENTS.md), and
  [clean-room policy](docs/CLEAN_ROOM_POLICY.md)
- [Changelog](CHANGELOG.md) and [testing guide](docs/TESTING_AND_VALIDATION.md)

## Download

OxyDesigner v0.0.2-alpha.1 is a prerelease. See the
[release notes](docs/release-notes/v0.0.2-alpha.1.md) for changes, OxyPortal
packages and project compatibility. Choose the matching prerelease under
[GitHub Releases](https://github.com/crisprintsstuff/OxyDesigner/releases)
or build from source using the quick start below.

| Platform | Package |
| --- | --- |
| Windows x86-64 | Installer or portable ZIP |
| macOS, Apple Silicon and Intel | Universal DMG |
| Linux x86-64 | AppImage or portable tar.gz |

Check standalone downloads against `SHA256SUMS.txt` on the release.

For [OxyPortal](docs/OXYPORTAL.md) 0.0.1-alpha.1 or later, choose the
`oxydesigner-<version>-<target>.portalapp` for your platform. Once OxyDesigner
is listed, refresh the catalog and install from the Library. The worker runs
the editor in a tab with separate preferences and crash recovery.

## Quick start

Rustup uses the toolchain from `rust-toolchain.toml`. Linux needs X11 or
Wayland, `libxkbcommon`, and a Vulkan driver.

```sh
cargo run --release -p oxy-app
```

The editor opens a starter T-shirt with four pattern pieces and eight seams.
Press **Space** to drape it on the placeholder avatar. Press **Space** again
to pause. Use **File → Save As** to save a copy as an `.oxy` project, and
**File → Export garment** to save the draped mesh.

## Editor

The project name sits beside the workspace tabs. The 3D view and 2D pattern
canvas share the center, with tools on the left and an inspector on the right.

- **Pattern:** draw and edit pieces; the inspector sets each piece's name,
  particle distance, grainline, seam allowance, layer, and excluded/frozen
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
  (angle, tilt, height, distance, wrap or flat), or hang it from a body part
  such as the torso, an arm or a leg. Check the body's measurements, run and pause the simulation
  (`Space`), reset the drape, and tune substeps, sewing speed, damping,
  gravity, the floor and self-collision. In 3D, the **Grab** tool drags
  cloth while it simulates and the **Pin** tool pins or unpins cloth with a
  click. *File → Export garment…* saves the drape as glTF (`.glb`, the
  default) or OBJ + MTL, with one part per piece, UVs at real scale and
  fabric colours.

## Controls and projects

**Shared selection** — In **Grab**, click a garment panel in 3D to select
the same piece on the 2D canvas and in the Pattern inspector. Selection
also works from the piece list or the 2D Select tool. Shift-click or
Ctrl-click (Command-click on macOS) toggles a piece. Click empty space
to clear. **Pin** clicks only change pins. Leaving Simulate restores Grab.

**Sew part of an edge** — Choose **Sewing → Partial**. Drag along a
straight or curved edge from the start of the stitches to their end.
The first range appears in orange. Drag the matching range in green,
starting at the corresponding end. You can start on the 2D pattern and
finish on the 3D garment, or use one view for both. Check the arrows,
matching marks and lengths before releasing the second drag to sew.

For a side spanning several edges, Shift-drag each range in sewing order
and press Enter to finish that side. A plain drag also ends the side.
Each drag stays on one edge. Use each edge once per seam. Escape cancels
the draft. Undo removes the completed seam in one step.

![Partial sleeve cap matched to front and back armholes](docs/images/direct-partial-sewing.png)

**Inspect a seam** — In **Sewing**, choose **Inspect** and click a coloured
line in either view, or select a row in the Seams list. The filled start handle and
white arrow on each segment show how the two sides sew together. The status
bar reports the clicked range as a percentage of the pattern edge. The 3D
lines show through the garment and avatar. Isolate a panel or use the list
when lines overlap. Click empty space to clear the seam. Choose **Sew** for
whole edges or **Partial** for ranges.

**Match points and ease** — Pick **Notch** (`N`) and Shift-click a sewn edge
to mark the points on both sides that must meet. When both sides have equally
many notches, they are sewn notch to notch and any extra length stays between
them: gather a puffed sleeve at the shoulder and keep it smooth underneath.
Drag a notch to move the fullness. If one side is meant to be longer, set the
seam's **Ease** in Properties and only other differences are reported.

![Notches holding the fullness of a sleeve cap between them](docs/images/notches.png)

**Leave an opening** — In **Sewing → Inspect**, select a seam and drag a
round handle along its edge in either view. The filled handle marks the
start and the hollow one marks the end. The arrows and matching marks move
as you drag. Watch the two lengths in Properties. Release to commit once,
or press Escape to cancel. Drag back toward the corner to extend a seam.

For a side slit on the starter shirt, shorten the front and back side seam
from the hem by the same amount. For a gap in the middle, use
**Partial** to create two separate runs on the same pair of edges. Stop
the first run before the opening and start the second run after it.

![Partial left sleeve seam in both views](docs/images/partial-sewing.png)

**Place panels** — Pause in **Simulate**, select one or more panels and
choose **Move** or **Rotate**. Drag a handle along a world axis or around
the shared centre (red X, green Y, blue Z). Orbit to reveal an edge-on
ring. Only visible selected panels move. Press Escape to cancel or release
to commit one undo step. Placement restarts those panels from their arranged
shape and clears their pins. Undo restores placement and pins. Settled cloth
is rebuilt.
Starting playback switches either tool to Grab.

**Inspect a panel** — Select a sleeve, press `I` to isolate it in 3D and
`Shift+F` to frame the selection in the visible panes. Press `I` again to
restore all panels. Isolation keeps the full simulation and export intact.
**Exclude** removes a piece and its seams from simulation. **Frozen** holds
it still with the seams attached.

**View** switches between Split, 3D and 2D while keeping both cameras.
Choose Front, Side or Back for orthographic inspection, or Perspective to
return to perspective at the current angle. Toggle cloth wireframe and
face colours or adjust avatar opacity. Below full opacity you can select
cloth through the body.

**3D view** — left-drag orbits, right/middle-drag or Shift+drag
pans, scroll zooms, `F` frames everything. **2D canvas** — a toolbar on the
canvas switches tools (hotkeys in brackets): **Select** (`V`) clicks to select
pieces or points (Shift/Ctrl adds), drags them, drags curve handles, and
box-selects on empty space; **Polygon** (`P`), **Rectangle** (`R`) and
**Ellipse** (`E`) draw new pieces; **Add point** (`A`) splits an edge;
**Bend** (`B`) curves an edge or internal line through the cursor;
**Internal line** (`L`) places a line inside a piece with two clicks;
**Dart** (`D`) cuts a dart from an edge to where you release and sews it shut
(type `30x100` over an edge for an exact width and depth); **Notch** (`N`)
marks a point on an edge for sewing. Select an internal
line to set its fold angle, or make it a guide that leaves the cloth alone.
For a cuff or hem, draw the line from edge to edge, set the angle, then reset
the drape so the panel starts folded. Points snap to corners, line ends,
edge midpoints, edges and a 10 mm grid (hold Alt to disable; Shift gives
15° steps). While drawing, type a length in mm (or `300x200` for a
rectangle) and press Enter. Right/middle-drag pans, scroll zooms at the
cursor, `F` frames, `Esc` cancels, `Delete` removes selected pieces; *Edit*
also rotates and flips them. **Add linked mirror** in Properties or *Edit* copies the selected pieces to the
other side of the body; later shape, line, dart and sewing edits change both
sides, until you choose **Unlink mirror**. Fabric, layer and placement stay
separate. *Edit* has undo/redo
(`Ctrl+Z`, `Ctrl+Shift+Z` or `Ctrl+Y`) and adds rectangle/ellipse pieces.
*File* creates, opens and saves `.oxy` projects (`Ctrl+N`, `Ctrl+O`, `Ctrl+S`,
`Ctrl+Shift+S`). Use Command in place of Ctrl on macOS. Unsaved work is autosaved
every two minutes and offered back after a crash. Import meshes with *File → Import avatar mesh…* or by dropping a file
on the window (dropping a `.oxy` file opens it as a project).

**Edit a draped panel** — Pause the starter shirt, select the left sleeve
in Pattern and reduce Particle distance. Turn on Sim mesh to see the finer
triangles. The sleeve keeps its shape and motion when you resume. Pins on
an edited edge follow it and keep their world targets. If Simulate reports
unbound pins, undo the edit or choose *Remove unbound pins* and pin again.
This leaves the other pins in place.

![Draped starter shirt with a finer left sleeve](docs/images/remesh-sleeve.png)

**Save a fitting** — Projects and recovery copies include the imported
avatar surface, simulation controls and pins. You can move the original
mesh file. Import it again to replace the embedded copy. Only share the
project if you can redistribute that surface. Undo works for avatar changes,
settings, pin toggles and Clear pins. Reset drape keeps the pins.

Pause and press `Ctrl+S` to keep the current drape, even if you only ran
the simulation. Playback alone leaves the project marked clean. Look for
**with fitting** in the save confirmation. If it says **from arrangement**,
wait for the mesh to finish rebuilding and save again.

Reopening restores the saved shape, motion and sewing progress. Press Space
to continue. A missing, damaged or outdated snapshot starts from arrangement
with the project pins. Older builds discard snapshots on save. The CLI
resumes the fitting unless you pass `--avatar` or `--no-self-collision` to
start from arrangement with an override.

## Working with the Oxy suite

Use OBJ or glTF to bring in an avatar from another app, including
[OxyCharacter](https://github.com/crisprintsstuff/OxyCharacter). OxyDesigner
finds the body's joints, corrects its size and facing if needed, and moves
your garment onto it. Undo restores the previous body and placement. Works
best with a standing A- or T-pose. If a joint is off, pick *Joints* in
Simulate and drag it into the middle of the limb. See the
[format guide](docs/FILE_FORMATS.md) for project, import, and export details.

![Starter shirt arranged and draped on an imported body](docs/images/fit-body.png)

## Command line

```sh
cargo run --release -p oxy-cli -- drape --sample=t-shirt --seconds 4 --export shirt.glb
cargo run --release -p oxy-cli -- drape shirt.oxy --avatar body.glb --seconds 4 --export shirt-draped.glb
```

`--avatar` moves the garment onto the body; add `--no-fit` to keep its placement.
The CLI prints cloth metrics and chooses glTF or OBJ from the output extension.
The editor binary is `oxydesigner`. Pass an `.oxy` project or avatar mesh to
open it when the editor starts.

## Roadmap

The [roadmap](docs/ROADMAP.md) and [implementation plan](docs/IMPLEMENTATION_PLAN.md)
track the alpha workflow and planned features, including cutting and joining
pieces, layering, grading, pattern export and animation.

## For developers

```sh
cargo xtask ci
```

This runs formatting, Clippy, workspace tests, and rustdoc. Hosted CI also
validates a glTF export and audits dependencies. See
[architecture](docs/ARCHITECTURE.md) for the crate map and
[testing and validation](docs/TESTING_AND_VALIDATION.md) for targeted checks.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) for the development and release workflow.
Use a feature branch, sign off commits with `git commit -s`, and include the
checks you ran in the pull request. The
[clean-room policy](docs/CLEAN_ROOM_POLICY.md) covers external references,
assets, and compatibility work.

## License

Licensed under either of

- Apache License, Version 2.0 ([`LICENSE-APACHE`](LICENSE-APACHE))
- MIT license ([`LICENSE-MIT`](LICENSE-MIT))

at your option. Unless you explicitly state otherwise, any contribution
intentionally submitted for inclusion in this project, as defined in the
Apache-2.0 license, shall be dual licensed as above, without any additional
terms or conditions. See
[`docs/adr/0001-language-and-license.md`](docs/adr/0001-language-and-license.md).
