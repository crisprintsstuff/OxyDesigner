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
    pub linked: Option<PieceId>,        // mirror on the other side (ADR-0011)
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
    pub ease: f64,                      // metres side_b is meant to be longer
    pub props: SeamProps,               // planned: fold angle, stiffness, stitch style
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
- Notches pair up in sewing order when both sides of a seam have equally many
  ([ADR-0013](adr/0013-notch-matching.md)). They stay at least 1 mm apart, and
  one closer than that to a corner moves onto it.
- `SetSeamRange` addresses a seam ID, stored side and segment index.
  Both ends are fractions of arc length from vertex A. Descending ranges
  are valid. The edge must still match and the two fractions must be
  distinct and within [0, 1]. Reverse changes the pairing independently.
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
| `AddInternalLine`, `SetLineCurve`, `SetLineFold`, `DeleteInternalLines` | Creases and guides inside a piece (closed shapes are planned) |
| `CreateDart` | Cut a wedge into an edge and sew its legs. Seams on the edge keep their remaining parts; internal (two-ended) darts are planned |
| `Pleat` | Generate fold lines + folded tucks from parameters |
| `CutPiece(line)`, `MergePieces(seam)` | Topology changes |
| `MirrorPieces`, `UnlinkPieces` | Create linked mirrors with their seams; make them independent (unfolding along an edge is planned) |
| `AddSeam`, `SetSeamRange`, `ReverseSeam`, `DeleteSeam` | Sewing |
| `SetGrain`, `SetSeamAllowance` | Annotations |
| `AddNotches`, `MoveNotch`, `DeleteNotch`, `SetSeamEase` | Which points of a seam meet and how unequal its sides may be |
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

**Linked editing** ([ADR-0011](adr/0011-linked-mirrors.md)): when a piece has a
linked mirror, commands replay shape and sewing edits on it through
`oxy_pattern::linked`. The tool layer never handles this. Both sides hold the
same piece-local geometry, so the replay uses the same values. If both sides of
a point are dragged together, the first one leads. A seam is copied when all
its edges are linked and the matching edges are free; a seam between a piece
and its own mirror (a centre seam) has no copy.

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

1. **Boundary sampling** (`oxy_pattern::mesh`): pass only what must be there:
   corners, notches, seam-range ends, and enough points to follow curves
   within 0.5 mm. Refinement then splits boundary segments down to ~`d`.
   Pre-splitting straight edges into `d`-long input segments lowers quality:
   spade does not refine a skinny triangle whose shortest edge joins two
   input segments that share an input vertex. That is its rule for sharp
   input angles, but it applies the rule at any input vertex, including a
   straight 180° sample point. Seam-matching samples across pieces
   (SIMULATION §6) are added with P2.6.
2. **Constraints:** the outline (and holes) are constraint loops. Folds
   (guides are not meshed) are added as plain vertices during refinement and constrained
   afterwards, because spade decides inside/outside from the parity of
   constraint crossings, which an internal line would flip.
   A fold end within `d/4` of the outline is moved onto it and becomes a
   required boundary sample, so the crease runs right to the edge.
3. **CDT + refinement** (`oxy_mesh::region`): constrained Delaunay
   triangulation (`spade`) refined to a 25° minimum angle with a maximum
   triangle area of `1.3 · √3/4 · d²`. That puts the *mean* edge length near
   `d`; single edges can reach ~1.7 `d` in flat 25° triangles. Refinement may
   split boundary segments, and each vertex on a segment is reported with
   its segment and position, so the pattern layer maps it back to
   `(edge, u)`.
4. **Smoothing:** two Laplacian passes over unconstrained vertices. A move
   is kept only if the smallest angle among incident triangles does not
   shrink, measured as `sin θ_min = 2·area / (b·c)` with `b`, `c` the two
   longest edges (no trigonometry). Smoothing therefore never lowers the
   mesh's minimum angle. An earlier score (`area / Σ edge²`) could, and
   pulled rare triangles to ~24.9°.

**Quality guarantee (tested):** minimum angle ≥ 25° everywhere except at
spade's corner exceptions: triangles touching an outline corner, and
triangles whose shortest edge joins the two outline edges meeting at a
corner.
5. **Mesh types:** `Triangle` (default, isotropic) and `Quad-dominant`
   (Phase 7, for export quality).
6. **Output:** `PieceMesh { positions, triangles, boundary: [(vertex, edge,
   u)], lines: [(LineId, vertices)], skipped_lines, refinement_complete }`
   with `uvs()` (rest position in metres). Folds that leave the
   piece or run along its edge within `d/4` are skipped and reported.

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
- creases that leave their piece or run along its edge
- seam sides whose difference in length is not the seam's ease
- seam sides with different numbers of notches
- seams across the same piece edge overlapping
- pieces without fabric, or with grainline missing
- particle distance too small for piece size (memory warning)
