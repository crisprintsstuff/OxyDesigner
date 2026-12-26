# ADR-0007: Share the Oxy family design language with OxyCharacter

- **Status:** Proposed
- **Date:** 2026-12-01

## Context
OxyDesigner, OxyCharacter and OxyBrush are sister applications: a character
made in OxyCharacter is the avatar a garment is draped on here. Users move
between them, so they should look and behave like one family. OxyCharacter
already has a mature editor look (`crates/oxy-app/src/theme.rs` there): a
dark slate workspace, a terracotta accent, Roboto UI type, painted icons, a
tool rail, workspace tabs, inspector cards and a status bar. OxyDesigner's
shell was egui's default dark theme with a floating toolbar.

## Decision
- OxyDesigner uses the same design tokens (colours, radii, gaps, type sizes)
  and widget painters as OxyCharacter, in its own `oxy-app/src/theme.rs`.
  The modules are copies, not a shared crate, because the apps live in
  separate repositories and pin different egui versions (0.37 here, 0.36
  there). A test pins the shared colour values so they do not drift.
- The shell follows the same layout: brand and menu bar; workspace tabs
  (here *Pattern*, *Sewing*, *Fabric*, *Simulate*) with quick actions on the
  right; a contextual tool-options bar; a left tool rail; the views; an
  inspector with a browser card above a properties card; a status bar.
- Icons are original geometry drawn in code, including garment-specific
  marks (sew, grab, pin, pattern piece, fabric swatch) and a brand mark. The
  mark was a coat hanger until 2026-12-26, when the maintainer supplied a
  split teal ring; the accent colour did not change. Roboto (Apache-2.0) is
  bundled under `assets/fonts/`.
- The views keep the 3D viewport and the 2D pattern canvas side by side
  (OxyCharacter has a single viewport), with OxyCharacter's viewport colour
  and edge vignette.

## Alternatives considered
- **A shared `oxy-theme` crate.** Cleanest long term, but it would need its
  own repository and release process, and the egui versions differ today.
  Revisit once both apps are on the same egui.
- **Keep egui's default look.** Least work, but the family would look
  unrelated and the default lacks the rail/tab/card patterns.
- **A layout modelled on a commercial garment tool.** Rejected by the
  clean-room policy (§2.3); the layout here is our own family's.

## Consequences
- Changes to the family tokens must be made in both repositories. The
  `palette_matches_the_oxy_family` test catches accidental drift here.
- `egui_dock` docking (P0.4) is still open; the fixed layout covers the
  current workspaces.
- The wgpu views show their shader output as display values, so theme colours
  are passed to the renderer unconverted (`theme::render_rgba`).
