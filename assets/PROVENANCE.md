# Asset Provenance

Every file under `assets/` must be listed here (see docs/CLEAN_ROOM_POLICY.md §3).

| Path | Author | Creation method | Licence | Date |
|------|--------|-----------------|---------|------|
| `assets/fonts/Roboto-Regular.ttf` | Google Fonts, https://github.com/googlefonts/roboto release v2.138 (same file as OxyCharacter) | Unmodified upstream font | Apache-2.0 (`assets/fonts/LICENSE-ROBOTO`) | 2026-12-01 |
| `assets/fonts/LICENSE-ROBOTO` | Google | Upstream licence text for the font above | Apache-2.0 | 2026-12-01 |
| `tools/release/oxydesigner.png` | The OxyDesigner Contributors | Drawn by `tools/release/make_icon.py` (original coat-hanger mark in the Oxy family colours) | MIT OR Apache-2.0 | 2026-12-01 |
| `docs/images/editor-simulate.png` | The OxyDesigner Contributors | Linux screenshot of the built-in T-shirt on the placeholder avatar after re-sewing the sleeve | MIT OR Apache-2.0 | 2026-12-10 |
| `docs/images/editor-narrow.png` | The OxyDesigner Contributors | Linux screenshot of the built-in T-shirt at 800 × 500 | MIT OR Apache-2.0 | 2026-12-10 |

Not files, but recorded for review: the editor icons and the coat-hanger
brand mark are original geometry drawn in code (`crates/oxy-app/src/theme.rs`,
`Icon`, `brand_mark`), MIT OR Apache-2.0. The fabric presets in
`crates/oxy-material` are authored by the project from published measurement
ranges; no other product's presets were used. egui's built-in fallback fonts
ship inside epaint and are not redistributed by this repository.
