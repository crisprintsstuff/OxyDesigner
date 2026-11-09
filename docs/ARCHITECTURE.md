# Architecture

## 1. Design principles

1. **Headless core, thin GUI.** Pattern, meshing, material and simulation crates
   have no dependency on windowing or rendering. The GUI and CLI are both
   clients of the same core API.
2. **Document is the source of truth.** The 2D pattern document is
   authoritative. Simulation meshes and render buffers are derived data that
   can be rebuilt at any time.
3. **Every mutation is a command.** All edits go through `oxy-doc` commands, so
   undo/redo, autosave, scripting and (later) collaboration all work the same
   way.
4. **Data-oriented hot paths.** Solver data is Structure-of-Arrays (`Vec<Vec3A>`
   etc.). There are no per-particle heap objects or trait objects in inner loops.
5. **Deterministic by default.** Given the same inputs and thread count, the
   solver produces bit-identical results (no unordered reductions). A "fast"
   mode can relax this.
6. **Units are explicit.** Internally SI: metres, kilograms, seconds, newtons.
   UI shows millimetres/centimetres/inches. Fabric parameters keep their
   physical units (N/m, N·m, g/m²).

## 2. Crate graph

```
                      ┌──────────┐
                      │ oxy-app  │  (winit + egui + wgpu)
                      └────┬─────┘
          ┌────────────────┼───────────────────┬──────────────┐
          ▼                ▼                   ▼              ▼
     ┌─────────┐     ┌───────────┐       ┌──────────┐   ┌───────────┐
     │oxy-render│    │  oxy-doc  │◄──────│ oxy-cli  │   │oxy-script │
     └────┬────┘     └─────┬─────┘       └──────────┘   └───────────┘
          │      ┌─────────┼─────────┬───────────┬─────────┐
          │      ▼         ▼         ▼           ▼         ▼
          │ ┌─────────┐┌────────┐┌─────────┐┌──────────┐┌───────┐
          │ │oxy-pattern││oxy-sim ││oxy-avatar││oxy-material││oxy-io │
          │ └────┬────┘└───┬────┘└────┬────┘└──────────┘└───┬───┘
          │      ▼         ▼          ▼                      │
          │ ┌─────────┐┌─────────────┐                       │
          └►│oxy-mesh │◄┤oxy-collision│◄──────────────────────┘
            └────┬────┘└──────┬──────┘
                 ▼            ▼
              ┌──────────────────┐
              │     oxy-math     │
              └──────────────────┘
   oxy-sim-gpu (Phase 6) depends on oxy-sim (shared types) + wgpu
```

Rules:
- Lower crates never depend on higher ones (enforced by `cargo deny` bans and
  a workspace test that parses `cargo metadata`).
- Only `oxy-render`, `oxy-sim-gpu` and `oxy-app` depend on `wgpu`.
- Only `oxy-app` depends on `winit`/`egui`.

## 3. Crate responsibilities

| Crate | Responsibility | Key types |
|-------|---------------|-----------|
| `oxy-math` | Vector re-exports (`glam`), AABB, planes, rays, 2D curves (line, quad/cubic Bézier, Catmull-Rom/centripetal spline), arc-length param, polygon ops, robust predicates | `Aabb3`, `Curve2`, `Polyline2`, `Transform2` |
| `oxy-pattern` | 2D pattern model: pieces, vertices, edges, internal lines, notches, darts, seams, grainline, seam allowance, symmetry links, grading | `Pattern`, `Piece`, `EdgeId`, `Seam`, `GradeRule` |
| `oxy-mesh` | Discretise piece outlines, constrained Delaunay + refinement, internal-line embedding, half-edge mesh, UV generation, quad remeshing (Phase 7), state remapping | `PieceMesh`, `HalfEdgeMesh`, `BaryMap` |
| `oxy-material` | Fabric parameter sets, presets, unit conversion, mapping user-facing parameters to solver stiffnesses | `Fabric`, `FabricPreset`, `SolverParams` |
| `oxy-collision` | BVH (SAH build, refit), signed distance fields, spatial hash, proximity queries, CCD (vertex-triangle, edge-edge cubic solves) | `Bvh`, `Sdf`, `SpatialHash`, `Contact` |
| `oxy-sim` | Cloth state, constraints, XPBD solver, seams, pins, collisions, external forces, recording | `ClothWorld`, `Solver`, `Constraint*`, `SimFrame` |
| `oxy-sim-gpu` | Compute shader solver mirroring `oxy-sim` | `GpuSolver` |
| `oxy-avatar` | Avatar mesh, skeleton, skinning, poses, animation clips, anchor points, collision proxies, measurements | `Avatar`, `Skeleton`, `Clip`, `Anchor` |
| `oxy-doc` | Document (pattern + 3D scene + materials + avatar refs), command system, undo/redo, selection, project (de)serialisation, autosave | `Document`, `Command`, `History`, `Project` |
| `oxy-io` | Import/export adapters (OBJ, glTF, USD(A), SVG, PDF, DXF, PC2/MDD) | `Importer`, `Exporter` traits |
| `oxy-render` | wgpu renderer: 3D viewport (PBR, shadows, picking), 2D pattern canvas (vector rendering via tessellation), overlays/gizmos | `Renderer`, `Viewport3d`, `Canvas2d` |
| `oxy-app` | Application shell, panels, tools, input mapping, preferences, sim thread management | `App`, `Tool` trait, `Panel` |
| `oxy-cli` | Headless batch: load project, simulate, export | — |
| `oxy-script` | Scripting bindings over `oxy-doc` commands | — |

## 4. Runtime data flow

```
 User input ──► Tool ──► Command ──► Document (pattern, scene) ──► change events
                                                                       │
          ┌────────────────────────────────────────────────────────────┤
          ▼                                                            ▼
  Mesh builder (oxy-mesh)                                      2D canvas redraw
   - re-mesh dirty pieces only
   - remap sim state (BaryMap)
          │
          ▼
  Sim thread (oxy-sim) ◄── control msgs (play/pause/drag/pin) ── App
          │
          │  triple-buffered SimFrame (positions, normals)
          ▼
  Renderer (oxy-render) ──► 3D viewport
```

### 4.1 Threading model

- **UI thread:** event loop, egui, issues commands, submits render.
- **Simulation thread:** owns `ClothWorld`. Receives messages over a
  `crossbeam_channel`: `Rebuild(Arc<MeshSnapshot>)`, `Play`, `Pause`,
  `Step(n)`, `DragStart/Update/End`, `SetParams`. It publishes frames into a
  lock-free triple buffer (`triple_buffer` crate). The solver uses a dedicated
  `rayon` pool sized to `num_cpus - 1`.
- **Worker pool:** meshing, import/export and thumbnail generation run as
  background jobs whose results are applied via commands on the UI thread.
- The document is never mutated off the UI thread. Background work receives
  immutable snapshots (`Arc`), which keeps undo/redo simple and race-free.

### 4.2 Identity and change tracking

- Stable IDs (`PieceId`, `EdgeId`, `SeamId`, ...) are `u64` keys in ordered
  maps (`oxy_pattern::Arena`). IDs are never reused, and undo/redo restores
  deleted entities under their original IDs, so IDs survive undo/redo and
  save/load. Ordered maps also make iteration and saved files deterministic.
- Each document entity has a `revision: u64`. Derived caches (meshes, GPU
  buffers) store the revision they were built from and rebuild when stale.
- The change-event bus (`DocEvent` enum) lets the mesh builder, sim and
  renderer subscribe to only what they need.

## 5. Key dependencies (initial choices)

| Need | Crate | Notes |
|------|-------|-------|
| Math | `glam` (f32, SIMD `Vec3A`), `nalgebra` only for small dense solves if needed | f64 for pattern geometry (`DVec2`) |
| 2D curves | `kurbo` | Bézier, arc length, offsets for seam allowance |
| Triangulation | `spade` | Constrained Delaunay + refinement |
| Polygon booleans/offset | `i_overlay` or `geo` | Seam allowance, trace, piece split |
| GPU | `wgpu` | Vulkan/Metal/DX12/WebGPU |
| Windowing | `winit` | |
| UI | `egui`, `egui_dock`, `egui-wgpu` | Immediate-mode; custom-painted canvases in wgpu |
| 2D vector tessellation | `lyon` | Pattern canvas rendering |
| Parallelism | `rayon`, `crossbeam` | |
| IDs | own `Arena` (ordered map of `u64` IDs) | `slotmap` cannot restore an entity under its old key, which exact undo needs |
| Serialization | `serde`, `serde_json` (manifest), `postcard` or `bytemuck` raw blobs, `zip` | See FILE_FORMATS.md |
| Mesh I/O | `tobj`, `gltf`, `dxf`, `svg`/`usvg`, `printpdf` | USD written by our own `.usda` writer first |
| Profiling | `tracing`, `tracy-client`, `puffin` | |
| Testing | `proptest`, `insta`, `criterion`/`divan`, `approx` | |
| Errors | `thiserror` (libs), `anyhow` (bins) | |

All dependencies must pass `cargo deny` (licences: MIT/Apache/BSD/Zlib/ISC/
MPL-2.0 allowed; GPL/AGPL denied in the default build).

## 6. Error handling and robustness

- Library crates return typed errors. Panics in core crates are bugs.
- Solver NaN guard: after every step, check a sampled set of particles plus
  the energy. On NaN/explosion, roll back to the last good frame, halve `dt`,
  and emit a diagnostic.
- Autosave every N minutes to a recovery file. Crash handler writes the last
  command log.

## 7. Extensibility

- `Tool` trait for 2D/3D interaction tools (registered in a tool registry).
- `Importer`/`Exporter` traits with a registry keyed by file extension.
- `Constraint` kinds are an enum (closed set, for performance), but custom force
  fields implement an `ExternalForce` trait evaluated per substep.
- The scripting layer exposes commands and queries only, never raw internals.

## 8. Platform targets

| Platform | Backend | Tier |
|----------|---------|------|
| Windows 10+ x64 | DX12 / Vulkan | 1 |
| macOS 12+ (arm64, x64) | Metal | 1 |
| Linux x64 (Wayland/X11) | Vulkan | 1 |
| Web (WebGPU) | WebGPU | 3 (post-1.0) |

Minimum GPU: one that supports wgpu's default limits and compute shaders.
