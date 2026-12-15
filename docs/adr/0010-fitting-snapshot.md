# ADR-0010 — Optional fitting snapshots

- **Status** Proposed
- **Date** 2026-12-11

## Context

A fitting can take minutes to settle. Replaying the pattern from placement
also loses the effect of dragging cloth. Particle indices depend on the
mesher and seam sampling, so even the same particle count can hide a change
in which points the indices represent.

## Decision

Keep the authored project authoritative. Store one optional worker snapshot
in [format 1.5](../FILE_FORMATS.md#1-native-project-format-oxy). Rebuild the
world from the project and validate the entire snapshot before applying it.
Restore positions, velocities, progressive seam distances and both clocks.
Pins keep their authored targets. A stale or damaged entry falls back to
arrangement. Live remapping remains a separate operation with access to
both meshes.

## Alternatives considered

Saving the solver's internal structures ties projects to a particular build.
Keeping only positions loses momentum and restarts seam closure. Replaying
every interaction requires a deterministic event log and simulation replay.

## Consequences

Saving may wait for a bounded worker batch. Simulation alone leaves the
document's edit history clean. Explicit Save captures the current fitting.
A change in ordering or floating-point geometry can discard the cache
across platforms. CRCs detect accidental changes and provide no authenticity
guarantee. Bump the cache magic for incompatible solver or placeholder changes.
