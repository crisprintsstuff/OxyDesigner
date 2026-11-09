# ADR-0002: wgpu + winit + egui for rendering and UI

- **Status:** Proposed
- **Date:** 2026-11-09

## Context
We need a cross-platform 3D viewport, GPU compute (Phase 6), a custom 2D vector
canvas, and a dense tool-heavy UI.

## Decision
- `wgpu` for all GPU work (render + compute), WGSL shaders.
- `winit` for windowing, `egui` + `egui_dock` for panels and widgets.
- The 2D canvas and 3D viewport are custom wgpu renderers shown in egui as
  textures, so egui never draws the heavy content.

## Alternatives considered
- Bevy: great ECS/renderer, but its app model fights a document-centric editor
  and pinning versions is costly.
- Qt (via cxx-qt) or Slint: more native look and feel, but heavier
  integration with a custom wgpu viewport; can be revisited if egui limits UX.
- Vulkan directly (ash): more control, but loses Metal/DX12/WebGPU portability.

## Consequences
- Immediate-mode UI needs care for large lists (virtualised tables).
- A web build (WebGPU) stays possible post-1.0.

## Implementation notes (Phase 0)
- The app uses `eframe` (egui's framework on winit + egui-wgpu) rather than
  wiring winit and egui-wgpu by hand. It gives us the same stack with less
  glue. Views are offscreen `wgpu` textures registered with egui-wgpu.
- `egui_dock` 0.21 still targets egui 0.36, so the first app shell uses egui's
  resizable panels. Docking returns when a compatible release exists.
- eframe's `accesskit` feature (screen-reader support) is off for now: on
  Linux it pulls in D-Bus crates that currently fail `cargo deny` (two
  `quick-xml` advisories, unmaintained `zvariant`/`zbus_names`). Re-enabling
  it is tracked in the implementation plan.
