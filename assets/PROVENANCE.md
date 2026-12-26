# Asset Provenance

Every file under `assets/` must be listed here (see docs/CLEAN_ROOM_POLICY.md §3).

| Path | Author | Creation method | Licence | Date |
|------|--------|-----------------|---------|------|
| `assets/fonts/Roboto-Regular.ttf` | Google Fonts, https://github.com/googlefonts/roboto release v2.138 (same file as OxyCharacter) | Unmodified upstream font | Apache-2.0 (`assets/fonts/LICENSE-ROBOTO`) | 2026-12-01 |
| `assets/fonts/LICENSE-ROBOTO` | Google | Upstream licence text for the font above | Apache-2.0 | 2026-12-01 |
| `tools/release/oxydesigner.png` | The OxyDesigner Contributors | Drawn by `tools/release/make_icon.py` (the split-ring mark of `docs/images/banner.jpg`, redrawn in code) | MIT OR Apache-2.0 | 2026-12-26 |
| `docs/images/banner.jpg` | Supplied by the project maintainer | Finished artwork; creation tool not recorded | MIT OR Apache-2.0, as part of this repository | 2026-12-26 |
| `docs/images/editor-simulate.png` | The OxyDesigner Contributors | Linux screenshot of the built-in T-shirt on the placeholder avatar after re-sewing the sleeve | MIT OR Apache-2.0 | 2026-12-10 |
| `docs/images/editor-narrow.png` | The OxyDesigner Contributors | Linux screenshot of the built-in T-shirt at 800 × 500 | MIT OR Apache-2.0 | 2026-12-10 |
| `docs/images/fit-body.png` | The OxyDesigner Contributors | Linux screenshots of the built-in T-shirt on a body exported from OxyCharacter, whose base mesh is CC0 MakeHuman data. The body itself is not in this repository | MIT OR Apache-2.0 | 2026-12-26 |
| `docs/images/joints.png` | The OxyDesigner Contributors | Linux screenshot of the Joints tool on the body described above | MIT OR Apache-2.0 | 2026-12-26 |
| `docs/images/notches.png` | The OxyDesigner Contributors | Linux screenshot of the Notch tool on a project-authored puffed-sleeve T-shirt | MIT OR Apache-2.0 | 2026-12-26 |
| `docs/images/notched-gathers.png` | The OxyDesigner Contributors | Two Linux screenshots of that T-shirt draped without and with notches, side by side | MIT OR Apache-2.0 | 2026-12-26 |

Not files, but recorded for review: the editor icons and the split-ring
brand mark are drawn in code (`crates/oxy-app/src/theme.rs`,
`Icon`, `brand_mark`), MIT OR Apache-2.0. The fabric presets in
`crates/oxy-material` are authored by the project from published measurement
ranges; no other product's presets were used. egui's built-in fallback fonts
ship inside epaint and are not redistributed by this repository.
