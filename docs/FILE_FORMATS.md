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
│   └── state.bin          # optional drape snapshot (motion, sewing progress, topology checksum)
├── avatars/<id>.glb       # embedded avatar (or external reference)
├── textures/<hash>.png    # content-addressed textures
├── cache/<clip>.oxc       # optional animation cache (see §3)
└── thumbnail.png
```

Format 1.5 writes `manifest.json`, `pattern.json` and optional `sim/state.bin`.
The other entries arrive with the phases that need them. Format 1.1 added two
optional fields to each piece: `arrangement` (its initial 3D placement:
`angle`, `height`, `radius`, `offset`, `axis`, `wrap`) and `fabric` (a preset
id). Format 1.2 added the arrangement's `tilt` (radians about +Z, written
only when non-zero). Format 1.3 adds optional `orientation`, a unit
quaternion `[x, y, z, w]` applied after wrapping and tilt around the
arrangement origin `[axis.x, height, axis.y]` in metres. The identity
rotation is omitted and is the default for older files. Earlier readers
ignore this rotation and discard it on save.

```json
// manifest.json
{
  "format": "oxydesigner-project",
  "format_version": { "major": 1, "minor": 8 },
  "app_version": "0.0.1",
  "units": "m",
  "entries": ["pattern.json", "sim/state.bin"]
}
```

`pattern.json` is the serialised `oxy_pattern::Pattern`: one object per
entity kind (`pieces`, `vertices`, `edges`, `lines`, `seams`), each holding
`next` (the next unused ID) and `items` (ID → entity).

Format 1.4 adds an optional `scene` in `pattern.json`. See the
[fixture](../crates/oxy-doc/tests/golden/scene_v1_4.json) and
[ADR-0009](adr/0009-fitting-scene.md). Default scenes are omitted.

- `avatar` stores a display name, positions in world metres after import
  transforms and triangle indices. Null selects the placeholder.
- `simulation` stores substeps, sewing speed (m/s), damping (1/s) and
  switches for gravity, floor and self-collision.
- `pins` stores piece IDs, piece-local rest points (2D metres) and fixed
  targets (3D metres). Excluded pieces retain their pins.

Older files use the placeholder, default settings and no pins. Older
readers drop scene data on save. The 256 MiB uncompressed entry limit
includes the embedded surface.

Format 1.5 adds [an optional fitting cache](adr/0010-fitting-snapshot.md).
The [binary fixture](../crates/oxy-doc/tests/golden/state_v1_5.bin) uses
little-endian values in this order.

| Field | Encoding |
|---|---|
| Version | Four ASCII bytes `OXS1` |
| Scene | CRC32 of the current writer's canonical `pattern.json` including body, pins and controls |
| Topology | CRC32 of ordered piece IDs, rest vertices, triangles and seam pairings |
| Clocks | Two f32 seconds, total elapsed and time since sewing finished |
| Motion | N world XYZ positions in metres then N XYZ velocities in m/s, all f32 |
| Sewing | One f32 remaining distance in metres per seam link |

The rebuilt world supplies particle and link counts. Require exactly
`20 + 24 × particles + 4 × links` bytes and matching checksums before
decoding. Reject non-finite or out-of-range fields before applying any
state. Missing or invalid caches leave the rebuilt project usable. Readers
through 1.4 ignore the entry and discard it on save.

Format 1.6 adds `fold_angle` to internal lines: radians within ±170°,
positive towards the outside of the garment, omitted when 0. See the
[fixture](../crates/oxy-doc/tests/golden/lines_v1_6.json). Older files open
with flat lines. Older readers ignore the angle and discard it on save.

Format 1.7 adds `linked` to pieces: the ID of the piece that mirrors this one,
omitted when there is none. Links are mutual and join pieces with matching
outlines and line counts; anything else is refused as damaged. See the
[fixture](../crates/oxy-doc/tests/golden/linked_v1_7.json). Older readers treat
both pieces as independent and discard the link on save.

Format 1.8 adds optional `landmarks` to `avatar`: joint positions in metres,
in the same space as the avatar's positions. `neck` is one point; `shoulder`,
`elbow`, `wrist`, `hip`, `knee` and `ankle` are `[left, right]` pairs.
They come from the file's skeleton,
from measuring the mesh or from the user, and are omitted for props and older
files. Without them the mesh is measured
when needed, and opening a file never moves its pieces. Files with impossible landmarks are refused as
damaged. Older readers ignore them and drop them on save. See the
[fixture](../crates/oxy-doc/tests/golden/landmarks_v1_8.json) and
[ADR-0012](adr/0012-body-landmarks.md).

Format 1.9 adds `ease` to seams: metres by which `side_b` is meant to be longer
than `side_a`, omitted when zero. Edges have carried `notches` since 1.0; from
1.9 they also decide which points of a seam meet
([ADR-0013](adr/0013-notch-matching.md)). Older readers spread the seam evenly
and drop the ease on save. See the
[fixture](../crates/oxy-doc/tests/golden/ease_v1_9.json).

Rules:
- Unknown JSON fields and archive entries are ignored, so files from newer
  *minor* versions open. A newer *major* version is refused with a clear
  message.
- `format_version` is `major.minor`. A minor bump adds optional data; a major
  bump needs a migration step in `oxy_doc::project::migrate`, with a test that
  opens a file saved by the older version.
- The layout of `pattern.json` is pinned by a golden file
  (`crates/oxy-doc/tests/golden/pattern_v1_2.json`). The 1.0 and 1.1
  golden files and a checked-in `sample_v1_0.oxy` must keep opening. Run tests with `UPDATE_GOLDEN=1` to
  accept an intentional change.
- Every load runs `oxy_pattern::lint::validate_structure`. Dangling
  references, open outlines and non-finite numbers are rejected as a damaged
  file instead of being loaded. A randomised test flips bytes in valid
  files and checks that loading never panics.
- Saving is atomic (write `.<name>.saving` next to the target, then rename)
  and byte-for-byte deterministic (fixed ZIP timestamps, ordered IDs).
- Entries larger than 256 MiB uncompressed are refused (ZIP-bomb guard).
- Autosave writes a recovery copy every 2 minutes while there are unsaved
  changes, to `<local data dir>/oxydesigner/recovery/autosave.oxy`. The app
  offers it on the next start and deletes it after a save or a clean exit.
- Live mesh transfers use the previous rest mesh (SIMULATION §9). On disk,
  a topology mismatch invalidates the entire fitting snapshot.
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
| OBJ (+MTL) | Garment mesh: single or thick, per-piece groups, UVs. **Implemented:** single layer, one group and material per piece, UVs = rest positions in metres, Kd from the fabric colour; `.mtl` written beside the `.obj`, both atomically | 4 |
| glTF 2.0 / GLB | Meshes, PBR materials, textures, optional avatar, morph-target or skinned export. **Implemented:** `.glb`, one mesh/node/material per piece (`POSITION`, `NORMAL`, `TEXCOORD_0` = rest positions in metres with V negated, `u32` indices); double-sided metallic-roughness material with the fabric colour in linear space, roughness 0.85; passes the Khronos validator with no errors or warnings (CI) | 4 |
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
