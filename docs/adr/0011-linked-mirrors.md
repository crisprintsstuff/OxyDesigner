# ADR-0011: Linked mirrors

- **Status:** Proposed
- **Date:** 2026-12-26

## Context
Most garments are symmetric. Drafting both sides by hand doubles the work and
lets them drift apart. An edit on one side must reach the other, whichever
side it is made on, and undo as one step.

## Decision
A piece may name one other piece in `Piece::linked`, and that piece names it
back. Both keep real vertices, edges, lines and seams with their own IDs, so
meshing, sewing, simulation and export need no special case.

The pair holds identical piece-local geometry; only the canvas transform is
mirrored. Entities correspond by outline position and line order. A command
runs its operation on one side and then on the twin with the same local
values (`oxy_pattern::linked`), so the sides stay bit-for-bit equal.

Shared: outline, curves, notches, seam allowance, grain, particle distance,
internal lines, folds, darts, and seams whose edges are all linked.
Independent: name, fabric, layer, exclude and freeze, canvas position and 3D
placement, which people vary between sides.

## Alternatives considered
- **Store one side and generate the other.** Nothing can drift, but every
  consumer of piece, edge and seam IDs would need to handle generated ones.
- **Rebuild the twin after each edit.** Splits and darts would lose the
  twin's seams and pins, which refer to edges by ID.

## Consequences
- An operation that changes shape or sewing needs a wrapper in `linked`, and
  commands must call it. The random undo test compares linked pairs after
  every step and catches one that does not.
- Files with a one-sided link or different outlines are refused as damaged.
- Older versions open format 1.7 files as independent pieces and drop the
  link on save.
- Cutting or merging linked pieces, when added, must act on both or unlink.
