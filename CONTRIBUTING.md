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

Publishing a GitHub Release starts the [Release workflow](.github/workflows/release.yml).
It verifies the tag and notes, builds and checks the packages, and attaches
them with `SHA256SUMS.txt`. A manual run from Actions uploads the same packages
and checksums to the workflow run.

1. Prepare a release PR with the workspace version in `Cargo.toml` and
   `Cargo.lock`, `tools/portal/Cargo.lock` (run `cargo update --workspace
   --manifest-path tools/portal/Cargo.toml`), a dated changelog entry, `docs/release-notes/vX.Y.Z.md`,
   and the updated README and roadmap.
2. Rehearse the packages with a manual **Release** workflow run on the release
   branch. Verify the checks and smoke-test installation or launch.
3. The maintainer merges the PR, then selects or creates the matching
   `vX.Y.Z` tag on the merged commit on `main` in GitHub Releases and
   publishes the release. Mark versions with a prerelease suffix accordingly.
4. Check that the published release has its notes, all five packages, and
   `SHA256SUMS.txt`. The workflow fills an empty description from the tagged
   notes and checks existing package digests before uploading missing files.

For [OxyPortal](docs/OXYPORTAL.md), also check the three `.portalapp` files
on the rehearsal and the published release, including prereleases. Confirm
that GitHub reports each archive as uploaded with the expected size and
SHA-256 digest. The standalone checksum list keeps its original scope.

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
