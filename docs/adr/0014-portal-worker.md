# ADR-0014: OxyPortal worker and package distribution

- **Status:** Proposed
- **Date:** 2026-12-27

## Context

The host expects a synchronous egui v1 child. Desktop GPU handles have
process-local lifetimes. The standalone build must stay usable offline.

## Decision

Compile the same editor modules from a separate worker entry point in
`oxy-app`. Keep the Portal dependency in an isolated Cargo workspace.
Use the host's pinned wire crate and packer. Give the worker its own
device, preferences and recovery. Publish packages in a separate job so
a worker build failure leaves desktop downloads available.

## Alternatives considered

A desktop subprocess opens a separate window and cannot supply v1 frames.
A second editor implementation would duplicate document and simulation
logic. Sharing native textures across processes requires platform-specific
interfaces outside the v1 protocol.

## Consequences

Both views incur GPU readback and stdio bandwidth on each worker paint.
The worker needs a wgpu adapter, including a software adapter on headless
Linux. Keep editor dependencies aligned across both manifests and repeat
the [compatibility rehearsal](../OXYPORTAL.md) when changing either UI stack.
