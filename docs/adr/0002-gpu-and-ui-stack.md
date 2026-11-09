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
