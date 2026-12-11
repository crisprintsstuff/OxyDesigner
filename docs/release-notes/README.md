# Release notes

One file per release, named exactly like its tag: `vX.Y.Z.md` (for example
`v0.1.0-alpha.md`). The release workflow requires the file and uses it when the published
release description is empty. Write it in the same change that
bumps the version (see [CONTRIBUTING.md](../../CONTRIBUTING.md#cutting-a-release)).

Suggested outline:

```markdown
# OxyDesigner vX.Y.Z

One paragraph: what this release is and who it is for.

## Highlights
- …

## Download
| Platform | File |
|---|---|
| Windows (installer) | `OxyDesigner-vX.Y.Z-windows-x86_64-setup.exe` |
| Windows (portable) | `OxyDesigner-vX.Y.Z-windows-x86_64.zip` |
| macOS (Apple Silicon and Intel) | `OxyDesigner-vX.Y.Z-macos-universal.dmg` |
| Linux | `OxyDesigner-vX.Y.Z-linux-x86_64.AppImage` or `.tar.gz` |

Check downloads against `SHA256SUMS.txt`.

## Install
Per platform, including the macOS Gatekeeper workaround for builds that are
not notarized (see `tools/release/INSTALL.txt`).

## Known limitations
Be specific and honest: what is missing, and what was not tested.

## Changes
The CHANGELOG section for this version.
```
