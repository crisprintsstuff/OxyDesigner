# ADR-0009 — Authored fitting data

- **Status** Proposed
- **Date** 2026-12-11

## Context

Changing a pin, replacing the avatar or adjusting the simulation affects
the fitting. These edits need the same save point, recovery and undo order
as pattern edits. Particle numbers can change on every rebuild.

## Decision

Store a defaultable scene in the recorded pattern snapshot. Include the
editor's simulation controls and each pin's piece ID, rest point and world
target in metres. Share immutable avatar geometry across history entries.
Embed the imported triangle surface in world coordinates after import
transforms and unit conversion. The display name never triggers a file read.

## Alternatives considered

External paths make projects smaller but require path resolution, file
permissions and a missing-body workflow. Separate history for the worker
would require ordering edits across threads and reproducing solver indices.

## Consequences

The editor and CLI can reconstruct the fitting without the source file.
Reimport replaces the embedded copy. Format 1.4 includes the surface in
the 256 MiB uncompressed pattern entry budget. A future binary entry could
reduce that cost. Nearest-vertex binding can collapse nearby pins after a
coarse remesh. Full state transfer and snapshots remain separate work.
