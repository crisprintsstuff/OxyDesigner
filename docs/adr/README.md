# Architecture Decision Records

Each ADR records one significant decision. Format: Context → Decision →
Consequences. Status is one of `Proposed`, `Accepted`, `Superseded by ADR-XXXX`.

| ADR | Title | Status |
|-----|-------|--------|
| [0001](0001-language-and-license.md) | Rust as the implementation language; licence | Accepted |
| [0002](0002-gpu-and-ui-stack.md) | wgpu + winit + egui for rendering and UI | Proposed |
| [0003](0003-xpbd-cloth-solver.md) | XPBD with substepping as the primary cloth solver | Proposed |
| [0004](0004-native-project-format.md) | ZIP + JSON + binary blobs as the native project format | Proposed |
| [0005](0005-document-command-model.md) | Command-based document model with immutable snapshots | Proposed |
| [0006](0006-pattern-as-source-of-truth.md) | 2D pattern is authoritative; sim meshes are derived | Proposed |
| [0007](0007-oxy-family-design-language.md) | Share the Oxy family design language with OxyCharacter | Proposed |
| [0008](0008-release-packages.md) | Release packages and the release workflow | Proposed |
| [0009](0009-fitting-scene.md) | Authored fitting data | Proposed |
| [0010](0010-fitting-snapshot.md) | Optional fitting snapshots | Proposed |
| [0011](0011-linked-mirrors.md) | Linked mirrors | Proposed |
| [0012](0012-body-landmarks.md) | Body landmarks and fitting | Proposed |
| [0013](0013-notch-matching.md) | Notch matching and ease | Proposed |
| [0014](0014-portal-worker.md) | OxyPortal worker and package distribution | Proposed |

New ADRs: copy `template.md`, take the next number, and open a PR.
