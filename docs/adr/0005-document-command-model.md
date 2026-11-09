# ADR-0005: Command-based document model with immutable snapshots

- **Status:** Proposed
- **Date:** 2026-11-09

## Context
Undo/redo, scripting, autosave and background work (meshing, sim) all need a
consistent way to change and observe the document.

## Decision
- All mutations are `Command`s applied on the UI thread through `History`.
- Commands emit `ChangeSet`s; subscribers react to `DocEvent`s.
- Background systems receive `Arc` snapshots of the data they need and never
  mutate the document directly.
- Stable `slotmap` IDs and per-entity revisions drive cache invalidation.

## Alternatives considered
- ECS (bevy_ecs/hecs) as the document: flexible, but undo/redo and
  serialisation are harder, and pattern data is relational.
- Persistent/immutable data structures throughout (im-rs): simpler undo, but
  slower hot paths and awkward APIs.

## Consequences
- Every feature must define its commands; reviews check revert correctness
  (proptest round-trip).
