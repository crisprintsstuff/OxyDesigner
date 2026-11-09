# Pattern System Design (`oxy-pattern`, `oxy-mesh`)

## 1. Concepts

A **pattern** is a set of flat **pieces**. Each piece has:

- an **outline**: a closed loop of **edges** between **vertices**
- optional **holes** (closed internal loops, e.g. buttonholes cut through)
- **internal lines** (open or closed curves inside the piece: fold lines, style
  lines, dart legs, topstitch guides, pocket placements)
- a **grainline** (warp direction), which defines fabric orientation
- **notches** (marks on edges at a parameter)
- **seam allowance** settings per edge
- a **fabric** reference, a **layer** index and a **particle distance** (mesh
  resolution)

**Seams** connect edge segments of the same or different pieces.

## 2. Data model

```rust
pub struct Pattern {
    pub pieces: Arena<PieceId, Piece>,
    pub vertices: Arena<VertexId, Vertex>,
    pub edges: Arena<EdgeId, Edge>,
    pub internal: Arena<LineId, InternalLine>,
    pub seams: Arena<SeamId, Seam>,
    pub links: Vec<PieceLink>,          // symmetry / clone relationships
    pub sizes: SizeTable,               // grading
    pub revision: u64,
}

pub struct Piece {
    pub name: String,
    pub outline: Vec<EdgeId>,           // CCW loop
    pub holes: Vec<Vec<EdgeId>>,
    pub internal_lines: Vec<LineId>,
    pub transform: Transform2,          // placement on the 2D canvas
    pub grain_angle: f64,               // radians, warp direction in piece space
    pub fabric: FabricId,
    pub layer: u8,
    pub particle_distance: f32,         // metres (default 0.02)
    pub flags: PieceFlags,              // frozen, hidden, deactivated, ...
    pub revision: u64,
}

pub struct Vertex { pub pos: DVec2, pub kind: VertexKind /* Corner | Smooth */ }

pub struct Edge {
    pub a: VertexId, pub b: VertexId,
    pub shape: EdgeShape,               // Line | Quad(ctrl) | Cubic(c1,c2) | Spline(Vec<DVec2>)
    pub seam_allowance: Option<f64>,
    pub notches: Vec<Notch>,            // parameter t in [0,1] by arc length
}

pub struct Seam {
    pub side_a: Vec<SeamSegment>,       // N segments
    pub side_b: Vec<SeamSegment>,       // M segments
    pub reversed: bool,
    pub props: SeamProps,               // fold angle, stiffness, gather ratio, stitch style
}

pub struct SeamSegment { pub edge: EdgeId, pub t0: f64, pub t1: f64 } // sub-range of an edge

pub enum PieceLink {
    Mirror { source: PieceId, target: PieceId, axis: Line2 },
    Clone  { source: PieceId, target: PieceId },
}
```

Notes:
- Geometry in `f64` (patterns are drafted in millimetres and the sizes span
  metres; f64 avoids drift through many edits). Converted to `f32` for the solver.
- Edges are shared between the outline and seams by ID. Seams reference
  **parametric** ranges, so they survive point edits and re-meshing.
- Splitting an edge (adding a point) rewrites seam segments that covered it.
  This is the job of the `SplitEdge` command, which emits sub-commands so the
  operation undoes atomically.

## 3. Curves

- `EdgeShape::Cubic` is the canonical curved edge (from the curve-point tool).
  `Spline` (centripetal Catmull-Rom through points) is converted to cubics for
  evaluation.
- Arc-length parameterisation via `kurbo` (adaptive Gauss-Legendre). It is
  cached per edge revision.
- Curvature-based adaptive flattening (tolerance 0.1 mm) for display and
  meshing.

## 4. Editing operations (commands)

| Command | Description |
|---------|-------------|
| `CreatePiece{Polygon,Rect,Ellipse}` | New piece from a shape |
| `MoveVertices`, `MoveEdges`, `TransformPieces` | With snapping & constraints |
| `SetEdgeShape` | Line↔curve, move control points |
| `SplitEdge(t)`, `MergeVertex` | Add/remove points |
| `AddInternalLine`, `AddInternalShape` | Inside piece |
| `CreateDart` | Cut a dart (wedge) into an outline or as an internal dart |
| `Pleat` | Generate fold lines + folded tucks from parameters |
| `CutPiece(line)`, `MergePieces(seam)` | Topology changes |
| `MirrorPiece` / `UnfoldSymmetric` | Create linked mirrored pieces; symmetric editing |
| `AddSeam`, `EditSeam`, `ReverseSeam`, `DeleteSeam` | Sewing |
| `SetGrain`, `SetSeamAllowance`, `AddNotch` | Annotations |
| `OffsetEdge`, `SlashAndSpread` | Drafting operations |

All commands implement:

```rust
pub trait Command {
    fn label(&self) -> String;
    /// Make the change through a Recorder; on error nothing changes.
    fn apply(&self, rec: &mut Recorder<'_>) -> Result<(), EditError>;
    /// Equal keys back to back merge into one undo entry (drags).
    fn merge_key(&self) -> Option<String> { None }
}
```

Commands do not write their own `revert`. Every mutation goes through a
`Recorder`, which captures the before and after value of each touched
entity as a `Patch`. Undo applies the befores and redo the afters, so
reverting is exact by construction. A property test runs random command,
undo and redo sequences against a snapshot model to check this.

**Linked editing:** when a piece is linked (mirror/clone), the command layer
replays the geometric part of an edit on the linked pieces. The tool layer
never handles this.

## 5. Snapping and measurement

- Snap targets: vertices, edge midpoints, notches, grid, guides, internal line
  ends, edge-nearest points, angles in 15° steps, and lengths matching another
  edge.
- Measurement tools: edge length, seam length match (both sides of a seam and
  their difference shown live), distance, circumference along multiple edges.
- Numeric entry for every drag (Tab to type length/angle).

## 6. Meshing (`oxy-mesh`)

Input: piece outline, holes, internal lines, seam sample requirements,
particle distance `d`.

1. **Boundary sampling:** flatten curves; resample every boundary edge at
   spacing ≈ `d`. Seam-matching parameters (see SIMULATION §6) are inserted as
   mandatory sample points. Notch/fold endpoints are also mandatory.
2. **Constraints:** boundary polylines + internal lines are constraint edges.
3. **CDT:** constrained Delaunay triangulation (`spade`), then Ruppert-style
   refinement with min angle 25° and max area ≈ `√3/4 · d²`, without
   splitting constraint edges below `d/2`.
4. **Smoothing:** a few Lloyd/ODT iterations on interior vertices.
5. **Mesh types:** `Triangle` (default, isotropic) and `Quad-dominant`
   (Phase 7, for export quality).
6. **Output:** `PieceMesh { rest_pos: Vec<Vec2>, tris, boundary_map,
   seam_sample_map, internal_line_map, uv }`.

UVs: by default `uv = rest_pos` transformed by the per-piece texture transform
(in metres → texture tiles via fabric texture size). Atlas packing for export
in Phase 4.

### 6.1 Adaptive resolution (Phase 5)

Particle distance can vary per piece and per region (finer near folds,
pleats and high-curvature internal lines), driven by a sizing field.

## 7. Seam allowance

Computed on the fly as an offset curve per edge (`kurbo` offset or polygon
offset via `i_overlay`), with corner styles (miter, square, mirrored at
fold). Seam allowance is **display/export only** and is not simulated.

## 8. Grading (Phase 5)

- A **size table** lists sizes (e.g. XS–XL), with a base size.
- Each vertex may have **grade rules**: Δx, Δy per size (relative to base),
  optionally along/perpendicular to an edge.
- Curve control points follow their endpoints' grading (proportional
  transform) unless they have explicit rules.
- Switching size in 3D re-meshes and remaps the sim state (SIMULATION §9),
  so a single drape can be re-evaluated per size.
- Export: graded nest (all sizes overlaid) to SVG/PDF/DXF-AAMA.

## 9. Trace from 3D (Phase 5)

Users draw a closed loop on the avatar or garment surface. We compute a
patch, flatten it with a least-squares conformal / ARAP parameterisation, and
create a new piece from the flattened boundary.

## 10. Validation rules

The pattern linter runs continuously and shows warnings:
- self-intersecting outline, zero-length edges
- seam sides differing in length by more than a tolerance (unless gathering is set)
- seams across the same piece edge overlapping
- pieces without fabric, or with grainline missing
- particle distance too small for piece size (memory warning)
