# ADR-0008: Release packages and the release workflow

- **Status:** Proposed
- **Date:** 2026-12-01

## Context
OxyDesigner had CI but no way to hand a build to someone without a Rust
toolchain. OxyCharacter already ships a tested set of packages from one
workflow (its ADR-0010). Following it keeps the family's releases alike and
reuses its fixes (AppImage `AppRun` symlinks, `dlopen`'d X11/Vulkan
libraries, glibc limits, Windows zip quirks, flaky `hdiutil`).

## Decision
- The maintainer publishes a GitHub Release on the matching tag after merging
  the release PR. `.github/workflows/release.yml` builds, verifies, and attaches
  the packages when the release is published. A manual run rehearses the same
  packages and uploads them to its Actions run.
- Packages, built by `tools/release/package.sh` and checked by
  `tools/release/verify.sh`:
  - Linux: `.tar.gz` and AppImage, built on Ubuntu 24.04; the binary may need
    at most glibc 2.39.
  - Windows: a portable `.zip` and an Inno Setup per-user installer (Start
    Menu group, optional desktop shortcut, uninstaller).
  - macOS: one universal (arm64 + x86_64) `.app` in a `.dmg`.
  - `SHA256SUMS.txt` over all of them.
- Each package contains the `oxydesigner` editor, `LICENSE-MIT`,
  `LICENSE-APACHE`, `LICENSE-ROBOTO` (the UI font is embedded in the binary),
  `PROVENANCE.md` and `INSTALL.txt`. There is no data bundle to ship. The
  CLI joins the packages once it does something (P2.8).
- Checks: every package's editor answers `--version` without opening a
  window; Linux also opens the editor under Xvfb with lavapipe, simulates
  60 frames and saves a screenshot (uploaded as an artifact); Windows does a
  silent install and uninstall; macOS checks both architectures.
- A tag must match the workspace version, and `docs/release-notes/<tag>.md`
  must exist; the maintainer marks prerelease versions in GitHub.
- macOS Developer ID signing and notarization run only when the Apple
  secrets are set; otherwise the app is ad-hoc signed.

## Alternatives considered
- **cargo-dist.** Less code here, but it would diverge from OxyCharacter's
  proven flow and does not build an Inno Setup installer or AppImage the
  same way.
- **No installers, only archives.** Simpler, but worse for Windows and
  macOS users, and the family already provides them.

## Consequences
- Packaging changes must be tried with a manual workflow run before a tag.
- The AppImage bundles whatever X11/Wayland/Vulkan loader libraries the
  build runner has; the GPU driver is always the host's.
- Fixes to the shared packaging scripts should be made in both repositories.
