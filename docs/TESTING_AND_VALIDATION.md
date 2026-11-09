# Testing and Validation

## 1. Test pyramid

| Level | What | Tools | Where |
|-------|------|-------|-------|
| Unit | Math, curves, constraints (gradients), commands apply/revert | `cargo test`, `approx` | each crate |
| Property | Command apply→revert = identity; meshing invariants; serialisation round-trip | `proptest` | `oxy-pattern`, `oxy-mesh`, `oxy-doc` |
| Golden / snapshot | Project files, migrations, SVG/OBJ export text | `insta` | `oxy-doc`, `oxy-io` |
| Scene regression | Headless sim scenes with metrics checks | `oxy-cli` + `tests/scenes/*.oxy` | CI nightly |
| Visual regression | Rendered viewport images vs. references (perceptual diff) | headless wgpu + `image-compare` | CI nightly (Linux, lavapipe/SwiftShader) |
| Physical validation | Compare to published fabric tests | §3 | manual + nightly |
| Performance | Microbenchmarks + scene timings, tracked over time | `divan`/`criterion`, custom JSON results | CI nightly |
| Fuzz | Project loader, importers (OBJ, glTF, DXF, SVG) | `cargo fuzz` | weekly |
| UI smoke | Launch, scripted tool sequences via the command API | `oxy-cli --script` | CI |

## 2. Solver correctness tests

- **Constraint gradients:** finite-difference check for every constraint type
  (tolerance 1e-3 relative).
- **Energy behaviour:** an undamped hanging pendulum chain conserves energy
  within bounds; with damping it decays monotonically.
- **Rest state:** a flat sheet with no forces stays bit-identical.
- **Resolution independence:** drape sag of a hanging sheet varies < 5% between
  particle distance 10 mm and 30 mm.
- **Determinism:** run each scene twice (and with 1 vs. N threads in
  deterministic mode) and require identical hashes.
- **Collision:** projectile cloth at high speed vs. a thin box. Zero
  penetrations at default settings. A twisted tube self-collision scene has
  zero intersecting triangle pairs after 5 s.
- **Seams:** two panels sewn around a cylinder close to residual < 1 mm in
  under 2 s of sim time.

## 3. Physical validation scenes

These are standard textile tests that are well documented in public literature:

| Test | Measures | Expected behaviour |
|------|----------|--------------------|
| Cantilever bending (ASTM D1388 style) | bending length vs. bending stiffness | Bending length within ±10% of the analytic value for the chosen stiffness/density |
| Cusick drape (BS 5058 / ISO 9073-9 style) | drape coefficient, node count | Drape coefficient within published ranges for preset classes |
| Uniaxial tensile strip | stretch stiffness incl. nonlinearity | Force–strain curve matches the input curve within ±5% |
| Bias extension | shear stiffness | Shear angle vs. force consistent with input |
| Hanging sheet sag | gravity + stretch | Sag vs. analytic catenary-like estimate |

These tests validate the *mapping from physical parameters to the solver*.
Presets are tuned so that their drape coefficients fall in ranges published
for their fabric class.

## 4. Benchmark scenes (`tests/scenes/`)

| Scene | Particles | Purpose |
|-------|-----------|---------|
| `sheet_hang_10k` | 10k | baseline throughput |
| `tshirt_avatar` | ~15k | typical interactive garment |
| `dress_walk` | ~40k | animation + self-collision |
| `jacket_layers` | ~60k | layering, trims |
| `gown_100k` | 100k | GPU target |

Metrics recorded per run: ms/step (mean, p95), contacts/step, max penetration,
intersecting pairs, final energy, memory. Regressions > 10% fail the nightly
job.

## 5. CI pipeline

- **Per PR (all OSes):** `cargo fmt --check`, `cargo clippy -D warnings`,
  `cargo test --workspace`, `cargo deny check`, doc build, a fast subset of
  scene tests (< 2 min), clean-room checklist in the PR template.
- **Nightly (Linux + one GPU runner if available):** full scene regression,
  visual regression, benchmarks with history, fuzzing smoke.
- **Release:** signed builds, installers (MSI, DMG notarised, AppImage/Flatpak),
  SBOM (`cargo cyclonedx`), licence report.
