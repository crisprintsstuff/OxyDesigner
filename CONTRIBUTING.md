# Contributing to OxyDesigner

Thanks for your interest! Please read this guide and the
[clean-room policy](docs/CLEAN_ROOM_POLICY.md) before contributing. AI coding
agents also follow [AGENTS.md](AGENTS.md).

## Ground rules

1. **Clean room.** Every contribution must comply with
   [`docs/CLEAN_ROOM_POLICY.md`](docs/CLEAN_ROOM_POLICY.md). Sign off your
   commits (`git commit -s`) to certify the
   [Developer Certificate of Origin](https://developercertificate.org/).
2. **Spec first.** For non-trivial features, open or reference an issue that
   links to the relevant work package in
   [`docs/IMPLEMENTATION_PLAN.md`](docs/IMPLEMENTATION_PLAN.md).
3. **Architecture changes need an ADR** in [`docs/adr/`](docs/adr/).

## Development workflow

```bash
cargo xtask ci          # formatting, Clippy, workspace tests, rustdoc
cargo test -p oxy-sim   # test one crate
cargo test -p oxy-doc --release --lib drapes      # starter garment regression scenes
cargo run -p oxy-cli --release -- drape --sample=t-shirt   # solver metrics
```

Hosted CI also runs dependency auditing with cargo-deny and validates an
exported garment with the Khronos glTF validator.

- Branch from `main`; keep PRs focused (< ~600 lines of diff where possible).
- All CI checks must pass; at least one maintainer review is required.
- CI on a PR builds and tests on Linux and Windows, and cross-checks macOS
  (clippy for `aarch64-apple-darwin`, run on Linux). Native macOS tests run
  in the separate **macOS** workflow after each merge to `main`, nightly, and
  on demand (Actions tab → macOS → Run workflow), because hosted macOS
  runners are sometimes unavailable for hours and must not block PRs. If it
  fails on `main`, fix it in the next PR.
- Add tests with every change. Solver changes must include scene-metric
  results before and after.
- Keep docs current in the same PR: [CHANGELOG.md](CHANGELOG.md)
  (*Unreleased*), [docs/ROADMAP.md](docs/ROADMAP.md) status, the
  IMPLEMENTATION_PLAN checkboxes, and the README for user-visible behaviour.
- For UI changes, run the [desktop smoke test](docs/TESTING_AND_VALIDATION.md#desktop-smoke-test)
  for the affected flows. Include screenshots for layout changes and say
  which platforms and input devices you exercised.

## Code style

- `rustfmt` defaults; clippy with workspace lints; no `unwrap()` in library
  code outside tests (use `expect` with a reason for true invariants).
- No `unsafe` outside crates explicitly allowed (`oxy-render`, `oxy-sim-gpu`,
  `oxy-sim` SIMD kernels), and each `unsafe` block needs a `// SAFETY:` comment.
- Public items carry rustdoc. Units appear in names or docs (`thickness_m`,
  `/// metres`).
- Errors: `thiserror` in libraries, `anyhow` in binaries.
- Hot loops: SoA data, no allocation per step, `#[inline]` only with benchmark
  evidence.

## Commit messages

```
<crate>: <imperative summary>

<why, what, notable trade-offs>

Signed-off-by: Name <email>
```

## Assets

New assets (avatars, textures, icons, presets) require an entry in
`assets/PROVENANCE.md` with author, method, and licence.

## Cutting a release

Releases are git tags. [`.github/workflows/release.yml`](.github/workflows/release.yml)
runs when a tag matching `v*` is pushed: it builds the packages on Linux,
Windows and macOS, checks them, and publishes a GitHub Release
([ADR-0008](docs/adr/0008-release-packages.md)). It does not run on an
ordinary push. A manual run (`workflow_dispatch`, from the Actions tab) builds
and checks the same packages, uploads them to that run, and does not publish;
use it to test packaging changes.

1. Bump `version` in the workspace [`Cargo.toml`](Cargo.toml) (`0.1.0-alpha`
   is a valid Cargo version) and update `Cargo.lock` by building. The
   workflow refuses a tag that does not match this version.
2. Move the *Unreleased* section of [CHANGELOG.md](CHANGELOG.md) to
   `## [x.y.z] — YYYY-MM-DD` and leave a new empty *Unreleased* section.
3. Write `docs/release-notes/vX.Y.Z.md`, named exactly like the tag (outline
   in [docs/release-notes/README.md](docs/release-notes/README.md)). The
   workflow uses it as the release body.
4. Update [docs/ROADMAP.md](docs/ROADMAP.md) ("Last updated" and status).
5. The maintainer merges to `main` after a green manual run of the release workflow on the
   release branch.
6. The maintainer tags the merge commit and pushes **only** the tag:

   ```sh
   git tag -a vX.Y.Z -m "OxyDesigner vX.Y.Z"
   git push origin vX.Y.Z
   ```

   Do not force-push a tag. Tags whose names contain `-alpha`, `-beta` or
   `-rc` are published as pre-releases.

macOS Developer ID signing and notarization are optional. Set these
repository secrets to enable them; leave them unset and the workflow ad-hoc
signs the app and skips notarization:

| Secret | Purpose |
|---|---|
| `APPLE_CERTIFICATE_P12_BASE64` | base64 `.p12` of the Developer ID Application certificate |
| `APPLE_CERTIFICATE_PASSWORD` | password for that `.p12` |
| `APPLE_SIGNING_IDENTITY` | optional; defaults to the identity inside the `.p12` |
| `APPLE_NOTARIZE_APPLE_ID` | Apple ID email, for notarization |
| `APPLE_NOTARIZE_PASSWORD` | app-specific password |
| `APPLE_TEAM_ID` | 10-character Team ID |

Unsigned (ad-hoc) builds need the Gatekeeper workaround in the release notes
and in `tools/release/INSTALL.txt`.
