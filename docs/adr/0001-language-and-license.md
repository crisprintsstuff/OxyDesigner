# ADR-0001: Rust as the implementation language; licence

- **Status:** Accepted
- **Date:** 2026-11-09

## Context
The application combines a performance-critical physics solver, a GPU renderer
and a large interactive editor. We want memory safety, fearless parallelism,
and a single language across core, GUI and tooling.

## Decision
- Implement everything in Rust (stable toolchain, edition 2024). C/C++
  bridges (OpenUSD, Alembic, OIDN) are allowed only as optional cargo
  features.
- Licence: **dual `MIT OR Apache-2.0`**, confirmed by the project owner
  (`LICENSE-MIT`, `LICENSE-APACHE`). Dependencies are restricted to
  compatible permissive licences via `cargo deny` (`deny.toml`).

## Alternatives considered
- C++: mature ecosystem (OpenUSD, Alembic), but weaker safety and slower
  iteration on a parallel solver.
- GPL/AGPL licence: protects openness, but blocks embedding in commercial
  pipelines; can be revisited.

## Consequences
- Some file-format ecosystems (FBX, Alembic, USD binary) need bridges or
  conversion paths.
- Contributors need Rust experience; onboarding docs must cover the crate graph.
