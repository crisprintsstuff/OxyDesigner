# File Formats

## 1. Native project format: `.oxy`

A `.oxy` file is a **ZIP container** (stored/deflate) with this layout:

```
project.oxy
├── manifest.json          # format version, app version, entries, units
├── pattern.json           # pieces, vertices, edges, seams, links, grading
├── scene.json             # 3D scene: avatar refs, anchors, pins, tacks, layers, trims
├── materials.json         # fabrics (physical params + render material refs)
├── sim/
│   ├── settings.json      # solver settings
│   └── state.bin          # optional drape snapshot (positions/velocities, per-piece mesh hash)
├── avatars/<id>.glb       # embedded avatar (or external reference)
├── textures/<hash>.png    # content-addressed textures
├── cache/<clip>.oxc       # optional animation cache (see §3)
└── thumbnail.png
```

Rules:
- JSON uses `serde` with **explicit `#[serde(rename)]` field names** and
  `deny_unknown_fields = false` for forward compatibility. Every struct has a
  `version` where shape changes are likely.
- `manifest.json.format_version` is a semver. A minor bump adds optional
  fields; a major bump requires a migration. The migrations live in
  `oxy-doc::migrate::{v1_to_v2, ...}` and have golden-file tests.
- Binary blobs are little-endian, `bytemuck`-castable arrays with a small
  header `{ magic: "OXYB", version: u16, dtype: u16, count: u32 }`.
- Sim state stores a **mesh hash** per piece. If the pattern changed, state is
  remapped (SIMULATION §9) or discarded.
- Asset files are content-addressed (BLAKE3) for dedup.

Companion formats (same container style, subset of entries):
| Extension | Contents |
|-----------|----------|
| `.oxyg` | Garment only (pattern + materials + 3D arrangement), no avatar |
| `.oxyf` | Fabric (physical params + textures) |
| `.oxya` | Avatar package (mesh, skeleton, anchors, collision settings, measurements) |
| `.oxyt` | Trim (rigid mesh + attachment points) |

## 2. Import formats

| Format | Use | Crate / approach | Phase |
|--------|-----|------------------|-------|
| OBJ (+MTL) | Avatar, props | `tobj` | 0 |
| glTF 2.0 / GLB | Avatar with skeleton, skin, animation, morph targets | `gltf` | 0 / 6 |
| USD (`.usda`, `.usdc`, `.usdz`) | Avatar, animation | Own `.usda` parser first; `.usdc` via optional bridge to the OpenUSD C++ library (Apache-2.0) behind feature `usd-native` | 6 |
| FBX | Avatar / motion | Not natively. Documented conversion path (e.g. through Blender to glTF). Optional bridge feature post-1.0 | — |
| BVH (motion capture) | Motion | Own parser (simple text format) | 6 |
| SVG | Pattern outlines | `usvg` → curves | 1 |
| DXF (AAMA / ASTM D6673) | Industry patterns | `dxf` crate + AAMA layer mapping | 7 |
| PNG/JPEG/EXR/KTX2 | Textures | `image`, `exr`, `ktx2` | 4 |

## 3. Export formats

| Format | Contents | Phase |
|--------|----------|-------|
| OBJ (+MTL) | Garment mesh: single or thick, per-piece groups, UVs | 4 |
| glTF 2.0 / GLB | Meshes, PBR materials, textures, optional avatar, morph-target or skinned export | 4 |
| USD (`.usda`) | Meshes, materials (UsdPreviewSurface), time-sampled points for animation | 4 / 6 |
| PC2 / MDD | Point caches for animation | 6 |
| Alembic (`.abc`) | Animation cache, via optional bridge (feature `alembic`) | 6 (optional) |
| SVG / PDF | Pattern sheets (1:1 scale, tiled printing), graded nests, tech pack | 1 / 7 |
| DXF-AAMA | Production pattern exchange | 7 |
| PNG/EXR | Renders, turntables | 4 |
| `.oxc` | Native animation cache: header + per-frame zstd-compressed quantised positions | 6 |

### 3.1 Export options
- Mesh: triangle / quad (retopologised), single layer / thickened, include
  seam-allowance geometry, merge pieces by seams (weld seam vertices) or keep
  separate.
- UVs: per-piece in pattern space (real-world scale), or packed atlas (0–1).
- Units: m / cm / mm, axis convention (Y-up / Z-up).

## 4. Proprietary formats

OxyDesigner does **not** read or write the proprietary project, garment, avatar
or fabric formats of other garment-design products. Interchange happens through
open formats (glTF, USD, OBJ, DXF-AAMA, SVG). See
[CLEAN_ROOM_POLICY.md](CLEAN_ROOM_POLICY.md).
