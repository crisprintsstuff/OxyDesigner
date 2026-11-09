# Contributing to OxyDesigner

Thanks for your interest! Please read this guide and the
[clean-room policy](docs/CLEAN_ROOM_POLICY.md) before contributing.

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
cargo xtask ci          # fmt + clippy + test + deny (same as CI)
cargo test -p oxy-sim   # test one crate
cargo xtask scenes      # run headless regression scenes
cargo run -p oxy-app --release --features tracy   # profile
```

- Branch from `main`; keep PRs focused (< ~600 lines of diff where possible).
- All CI checks must pass; at least one maintainer review is required.
- Add tests with every change. Solver changes must include scene-metric
  results before and after.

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
