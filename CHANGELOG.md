# Changelog

All notable changes to OxyDesigner are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow
[Semantic Versioning](https://semver.org/) (pre-1.0, so minor versions may
break things). Release steps: [CONTRIBUTING.md](CONTRIBUTING.md#cutting-a-release).

## [Unreleased]

### Added
- Cloth simulation: XPBD solver with weft/warp stretch and shear in the
  grain frame, dihedral bending, progressive sewing, pins, grab-dragging,
  and avatar and floor contacts with friction (`oxy-sim`, `oxy-collision`).
- Sewing: a sew tool (`S`) that sews one edge to another; seams drawn in
  colour with matching marks; seam lengths, reverse and delete in the
  inspector.
- Cloth–cloth (self) collision: vertex–triangle contacts that keep cloth on
  the side it started on; off while seams close; toggle in Simulate.
- Export the draped garment as OBJ + MTL (File → Export garment).
- `oxy-cli drape` simulates a project (or the starter garment) on an avatar
  headlessly, prints metrics and can export the result.
- Fabric library with eight project-authored presets, assignable to pieces.
- Per-piece 3D arrangement around the avatar (wrapped or flat).
- A starter sleeveless top sewn at the sides and shoulders.
- Workspaces (Pattern, Sewing, Fabric, Simulate) in the Oxy family design
  language shared with OxyCharacter: tool rail, tool-options bar, inspector
  cards, status bar, Roboto type and original icons.
- Scripted options for headless screenshots, plus `--version` and `--help`.
- Release packaging: Linux tar.gz and AppImage, Windows zip and installer,
  universal macOS disk image, built and checked by
  `.github/workflows/release.yml`.

### Changed
- Project format 1.1: pieces gain optional `arrangement` and `fabric`
  fields. Files from 1.0 still open.
- The editor binary is now `oxydesigner` (was `oxy-app`).
- The placeholder figure stands in an A-pose with touching parts.
- `tools/release/package.sh` uses installed `linuxdeploy`/`appimagetool`
  (or `LINUXDEPLOY`/`APPIMAGETOOL`) when present and downloads them otherwise.
