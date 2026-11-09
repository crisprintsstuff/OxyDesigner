# ADR-0004: ZIP + JSON + binary blobs as the native project format

- **Status:** Proposed
- **Date:** 2026-11-09

## Context
Projects contain structured editable data (pattern, seams), large binary
data (meshes, sim state, caches) and assets (textures, avatars). They must be
diffable for debugging, versioned and forward compatible.

## Decision
A `.oxy` file is a ZIP with JSON documents for structured data, and raw
little-endian binary blobs and content-addressed assets for the rest. Explicit
format versioning with tested migrations. Details: docs/FILE_FORMATS.md.

## Alternatives considered
- SQLite: great for incremental saves, but less transparent and harder to diff.
- Single bincode/postcard blob: compact, but brittle across versions.
- USD as native format: excellent for 3D, but a poor fit for 2D pattern
  semantics; kept as an export target.

## Consequences
- Saving large projects rewrites the archive; incremental save can come later.
- JSON schemas are documented and tested with golden files.
