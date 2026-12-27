# Rendering and User Interface

## 1. Application layout

**Implemented (ADR-0007):** the Oxy family shell shared with OxyCharacter.

```
┌─ brand · File Edit View Simulation Help ──────────────────────────────┐
├─ project · [Pattern] [Sewing] [Fabric] [Simulate] ──────── ← → ⟲ ▶ ──┤
├─ tool options: active tool, snapping, hints (per workspace) ──────────┤
│rail│        3D viewport         │     2D pattern canvas   │ Browser   │
│ 2D │ (avatar, garment, pins)    │ (pieces, seams, marks)  │ card      │
│ 3D │                            │                         ├───────────┤
│    │                            │                         │Properties │
├────┴────────────────────────────┴─────────────────────────┴───────────┤
│ status: counts · message · ● Simulating · workspace · FPS             │
└───────────────────────────────────────────────────────────────────────┘
```

Tokens (colours, radii, type) and widget painters live in
`crates/oxy-app/src/theme.rs` and match OxyCharacter's. Icons are original
geometry drawn in code. The views keep OxyCharacter's viewport colour and
edge vignette. The project name stays beside the workspace tabs, with its
full text available on hover. The split limits the 2D canvas width at narrow
window sizes so it leaves room for the 3D view.

The original plan below (docked panels with `egui_dock`, a library panel and
a timeline) remains the direction for later phases. The layout is our own
design. It does not copy any existing product's layout, iconography or
wording.

```
┌───────────────────────────────────────────────────────────────────────┐
│ Menu bar  │ Mode switch: Design / Animate / Render │ Sim ▶ ❚❚ ⟲ │ Size ▾ │
├───────────┬───────────────────────────────┬───────────────────────────┤
│ Library   │                               │                           │
│ (garments,│        3D Viewport            │       2D Pattern Canvas   │
│ fabrics,  │   (avatar, garment, gizmos)   │  (pieces, seams, notches) │
│ avatars,  │                               │                           │
│ trims)    │  3D toolbar (floating)        │  2D toolbar (floating)    │
├───────────┴───────────────────────────────┴───────────────────────────┤
│ Inspector (context properties) │ Object browser (pieces/fabrics/seams)│
│ Timeline (Animate mode)                                               │
└───────────────────────────────────────────────────────────────────────┘
```

## 2. Tools

Tools implement a shared trait and are registered per view:

```rust
pub trait Tool {
    fn id(&self) -> ToolId;
    fn on_activate(&mut self, ctx: &mut ToolCtx) {}
    fn on_input(&mut self, ctx: &mut ToolCtx, ev: &InputEvent) -> ToolResult; // may emit Commands
    fn draw_overlay(&self, ctx: &ToolCtx, painter: &mut OverlayPainter) {}
    fn status_hint(&self) -> &str { "" }
}
```

### 2D tools
Select/Transform (pieces, points, edges), Polygon, Rectangle, Ellipse, Add
Point/Split, Curve Point, Bend Edge, Internal Line, Internal Shape, Dart,
Pleat, Notch, Seam Allowance, Grainline, Segment Sew, Free Sew, Edit Seam,
Measure, Ruler/Guides, Trace (from 3D), Grade.

### 3D tools

**Implemented panel selection (P1.2, P3.4)**

A Grab click tests both faces of current drape triangles on the CPU. The
nearest hit maps to a stable piece ID, triangle index and local rest point
in metres using barycentric weights. The avatar BVH rejects occluded hits.
Hidden garments and stale revisions ignore clicks. Pin clicks and live
cloth drags remain separate from selection. Leaving Simulate resets Pin
to Grab so the hidden tool cannot change pins.

All views use document selection. Display highlights leave fabric data,
export colours, undo and the drape unchanged. A plain miss clears selection,
while an additive miss preserves it.

**Joints** (Simulate, paused, imported avatars) drags a joint on the plane
through it that faces the camera, so its depth changes only when the view
does. Where joints overlap the selected one wins, then the nearest. Release
commits one `SetLandmarks`; Escape, losing focus or an impossible position
leaves the document alone.

**Inspection controls**

Split and single-pane modes retain both cameras. The hidden canvas still
processes document changes and the worker continues in 2D-only mode.
Orthographic presets retain target and zoom. The wireframe draws indexed
triangle edges from the live cloth vertices. Face colours use mint for
fronts, orange for selected fronts and gold for backs. A translucent avatar
uses a depth pass after opaque cloth and allows panel selection through it.

Isolation captures piece IDs until restored. It filters 3D rendering,
picking and pin markers without changing the document or solver. The saved
`hidden` flag still means simulation exclusion and is labelled Exclude.

While paused, Move and Rotate project world axes at the centre of the
visible selection bounds. A drag uses the original arrangements throughout.
The preview maps the rest mesh through the same placement function as the
drape builder. Escape or focus loss discards the preview. Release submits
one `SetArrangements` command. The document stores the resulting origins and
orientations, so reopening does not depend on the camera or selection.

In Sewing, Inspect uses the seam list's selection independently of panel
selection. The drape builder shares a sorted map of normalised edge arc
lengths to particle indices across frames of one topology. Each pane picks
the nearest drawn seam segment within seven screen points. The 3D overlay
uses the current particle positions and skips stale frames and isolated-out
panels. It draws through surfaces so the far side stays inspectable.
Reversing side B reverses its segment order and swaps each range's ends.
Inspect draws a filled start and hollow end on each selected segment.
A primary drag within nine screen points of a handle previews the range
in both panes. The canvas projects onto the original curve and converts
its parameter to arc length. The viewport interpolates the nearest projected
boundary interval. Both use the full edge so a trimmed seam can grow again.
Properties compares the preview lengths and warns on shared edge intervals.
Escape drops the preview. Release submits one `SetSeamRange` command and
invalidates mesh samples on both sides.

In Partial mode, a primary drag starts within eight screen points of a
projected edge. The drag stays on that edge. Empty space in 3D still
orbits. The tool uses the same curve and boundary projections as Inspect,
including its see-through overlay and isolation rules. The first side is
orange and the second green. Matching marks on the pattern and lengths
in Properties include the pending range. Shift holds the side open for
another edge. Enter or a plain drag completes it. The final side issues
one `AddSeam` command. Escape, a tool switch or a document revision change
discards the pending ranges.

**Notches** use the same boundary snapping as drawing. A click on a corner
marks the edge whose seam passes that corner. The preview shows the point sewn
to the cursor, and Shift adds both as one `AddNotches`. A drag issues merged
`MoveNotch` commands and stops beside neighbouring notches. Solid guides join
matched notches in 2D; both sides show dots in 3D.

**Further tools**

Select/Move (drag particles while simulating), Pin (box/brush), Tack,
Arrange (anchor placement), Fold (rotate around a fold line), Freeze toggle,
Measure (circumference/length on garment/avatar), Button/Buttonhole, Zipper,
Topstitch, Texture transform, Trace patch, Pressure brush.

### Shortcuts
A default keymap with our own bindings, fully remappable via
`preferences.toml`.

## 3. Renderer (`oxy-render`)

The desktop registers each resolved view directly with eframe. The
[OxyPortal worker](OXYPORTAL.md) uses a headless device and reads the
resolved RGBA pixels into managed egui textures for v1 transport. It caps
each dimension at the host and device limits. Both paths share the editor's
layout, event handling, simulation and render passes.

### 3.1 Architecture
- `wgpu` device shared by egui and our views. Each view renders into its own
  offscreen texture, which egui displays as an image (ID buffers are
  planned for picking if CPU profiling warrants them).
- A render graph-lite: an ordered list of passes with explicit resource
  declarations (no general graph in v1).

### 3.2 3D viewport passes
1. Shadow map (cascaded for the key light, 2–3 cascades)
2. Depth pre-pass + object/particle ID buffer (picking)
3. Opaque PBR forward pass. The fabric BRDF uses GGX + a sheen lobe
   (Charlie/Estevez-Kulla style) + optional subsurface wrap. Double-sided
   with separate front/back materials.
4. Transparent pass (sheer fabrics, sorted per piece)
5. SSAO (GTAO-lite)
6. Overlays: seams, notches, pins, gizmos, strain map, contacts, wireframe
7. Tonemapping (ACES-fitted / AgX), MSAA 4× or TAA, sRGB output

Garment geometry: positions/normals updated per frame from the sim triple
buffer (or directly from the GPU solver buffer in Phase 6). Normals are
recomputed on the GPU (compute pass).

Thickness rendering: optional extrusion along normals in a geometry
compute pass, with seam-edge closing.

Topstitch rendering: instanced stitch quads along polylines with a small
alpha-tested texture plus normal map; the pattern repeat is set in mm.

### 3.3 2D pattern canvas
- Pieces tessellated with `lyon` (fill + stroke) into cached vertex buffers per
  piece revision.
- Pan/zoom in mm space, with a grid that adapts to zoom.
- Overlays: seams colour-coded with paired lines, notches, grain arrows, seam
  allowance, measurements, snapping indicators.
- Optional fabric texture fill on pieces (same UVs as in 3D).

### 3.4 Offline renderer (Phase 7)
An optional progressive path tracer (`wgpu` compute, BVH over scene, same
material model plus importance-sampled environment lighting). It produces
stills for look-dev. It is a cargo feature, off in minimal builds.

## 4. Undo/redo and history
- `History` keeps a linear stack of `Box<dyn Command>`. Drags coalesce
  through `Command::merge`.
- Simulation results are not part of undo history. Undo restores pattern state;
  the sim state is remapped. A separate "3D state snapshot" lets users store
  and restore drape states explicitly.
- A history panel shows command labels and allows jumping to a point.

## 5. Preferences and theming
`preferences.toml` (units, keymap, theme, autosave interval, sim defaults,
GPU selection). Light/dark themes with our own colour palette.

## 6. Accessibility and i18n
- All UI strings go through `fluent` message IDs from day one.
- Scalable UI (egui pixels-per-point), high-contrast theme, keyboard
  navigation for panels.

## 7. Performance budgets (interactive)
| Item | Budget |
|------|--------|
| UI + overlay frame | < 4 ms |
| 3D render (1080p, 100k tri garment + avatar) | < 8 ms on mid-range GPU |
| 2D canvas (200 pieces) | < 2 ms |
| Re-mesh one piece after edit | < 20 ms |
