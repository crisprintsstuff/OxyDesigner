# ADR-0006: 2D pattern is authoritative; simulation meshes are derived

- **Status:** Proposed
- **Date:** 2026-11-09

## Context
Users edit patterns while the garment is draped. Treating the 3D mesh as
primary would make pattern edits destructive and break production pattern
export.

## Decision
The parametric 2D pattern (pieces, curves, parametric seam ranges) is the
single source of truth. Meshes, seam constraint pairs, UVs and GPU buffers
are derived and rebuilt incrementally. Drape state transfers across rebuilds
with barycentric remapping (docs/SIMULATION.md §9).

## Consequences
- Sewing is represented as constraints, not topological welds, during
  simulation. Welding happens only at export when requested.
- Re-meshing must be fast (< 20 ms per piece) to keep editing interactive.
