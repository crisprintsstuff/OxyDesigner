# ADR-0003: XPBD with substepping as the primary cloth solver

- **Status:** Proposed
- **Date:** 2026-11-09

## Context
Garment draping must be interactive, stable under user dragging and edits,
support hard constraints (seams, pins, contacts), and port to the GPU.

## Decision
Use Extended Position-Based Dynamics with many substeps and one iteration per
substep (Macklin et al. 2016, 2019). Use an anisotropic StVK-style membrane in
the warp/weft frame and quadratic/dihedral bending. Parallelise with graph
colouring. Keep an `Integrator` trait so a Projective Dynamics or implicit
Newton solver can be added later. Details: docs/SIMULATION.md.

## Alternatives considered
- Implicit Euler with CG (Baraff–Witkin): accurate for stiff fabric, but
  harder to make robust with many hard constraints and harder to port to GPU.
- Projective Dynamics: fast prefactorised solve, but prefactorisation
  must be redone on remesh or constraint change (frequent in an editor).
- Mass-spring: simple, but poor anisotropy and resolution dependence.

## Consequences
- Very stiff materials (leather) may need more substeps; we monitor quality
  and keep the alternative integrator path open.
- Physical validation tests (cantilever, Cusick, tensile) are mandatory to
  keep parameter mapping honest.
