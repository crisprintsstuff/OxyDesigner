//! glTF 2.0 binary (`.glb`) export of draped garments (`docs/FILE_FORMATS.md` §3).
//!
//! One mesh, node and material per piece, in one scene. Each primitive has
//! `POSITION`, `NORMAL`, `TEXCOORD_0` and `u32` indices. Materials are
//! double-sided metallic-roughness with the fabric colour (converted to
//! linear, as glTF requires) and a high roughness. Metres, Y up, as glTF
//! specifies, so no conversion is needed.
//!
//! Texture coordinates are the rest positions in metres (one UV unit = 1 m),
//! with V negated because glTF's V axis points down the image.

use std::io::{self, Write};
use std::path::Path;

use oxy_math::Vec3;
use serde_json::{Value, json};

use crate::obj_export::ExportPiece;

const ARRAY_BUFFER: u32 = 34962;
const ELEMENT_ARRAY_BUFFER: u32 = 34963;
const FLOAT: u32 = 5126;
const UNSIGNED_INT: u32 = 5125;

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg)
}

#[derive(Default)]
struct Builder {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Builder {
    fn view(&mut self, bytes: &[u8], target: u32) -> usize {
        let offset = self.bin.len();
        self.bin.extend_from_slice(bytes);
        while self.bin.len() % 4 != 0 {
            self.bin.push(0);
        }
        self.views.push(json!({
            "buffer": 0, "byteOffset": offset, "byteLength": bytes.len(), "target": target
        }));
        self.views.len() - 1
    }

    fn accessor(
        &mut self,
        view: usize,
        component: u32,
        count: usize,
        ty: &str,
        minmax: Option<(Vec3, Vec3)>,
    ) -> usize {
        let mut a =
            json!({ "bufferView": view, "componentType": component, "count": count, "type": ty });
        if let Some((lo, hi)) = minmax {
            a["min"] = json!(lo.to_array());
            a["max"] = json!(hi.to_array());
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }
}

fn floats(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

/// Write a `.glb` containing every piece.
pub fn write_glb<W: Write>(w: &mut W, pieces: &[ExportPiece]) -> io::Result<()> {
    let mut b = Builder::default();
    let mut meshes = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    let mut material_names: Vec<String> = Vec::new();
    let mut nodes = Vec::new();
    for p in pieces {
        let n = p.positions.len();
        if p.normals.len() != n || p.uvs.len() != n {
            return Err(invalid(format!(
                "piece {}: positions, normals and uvs differ in length",
                p.name
            )));
        }
        if n == 0 || p.triangles.is_empty() {
            continue;
        }
        if p.triangles.iter().flatten().any(|&i| i as usize >= n) {
            return Err(invalid(format!(
                "piece {}: triangle index out of range",
                p.name
            )));
        }
        if !p.positions.iter().all(|v| v.is_finite()) {
            return Err(invalid(format!("piece {}: non-finite position", p.name)));
        }
        let lo = p
            .positions
            .iter()
            .copied()
            .fold(Vec3::splat(f32::INFINITY), Vec3::min);
        let hi = p
            .positions
            .iter()
            .copied()
            .fold(Vec3::splat(f32::NEG_INFINITY), Vec3::max);
        let pos = b.view(
            &floats(p.positions.iter().flat_map(|v| v.to_array())),
            ARRAY_BUFFER,
        );
        let pos = b.accessor(pos, FLOAT, n, "VEC3", Some((lo, hi)));
        // glTF requires unit normals.
        let nrm = floats(
            p.normals
                .iter()
                .flat_map(|v| v.normalize_or(Vec3::Y).to_array()),
        );
        let nrm = b.view(&nrm, ARRAY_BUFFER);
        let nrm = b.accessor(nrm, FLOAT, n, "VEC3", None);
        let uv = b.view(
            &floats(p.uvs.iter().flat_map(|t| [t.x, -t.y])),
            ARRAY_BUFFER,
        );
        let uv = b.accessor(uv, FLOAT, n, "VEC2", None);
        let idx: Vec<u8> = p
            .triangles
            .iter()
            .flatten()
            .flat_map(|i| i.to_le_bytes())
            .collect();
        let idx = b.view(&idx, ELEMENT_ARRAY_BUFFER);
        let idx = b.accessor(idx, UNSIGNED_INT, p.triangles.len() * 3, "SCALAR", None);

        let material = match material_names.iter().position(|m| *m == p.material) {
            Some(i) => i,
            None => {
                let [r, g, bl] = p.color.map(srgb_to_linear);
                materials.push(json!({
                    "name": p.material,
                    "pbrMetallicRoughness": {
                        "baseColorFactor": [r, g, bl, 1.0],
                        "metallicFactor": 0.0,
                        "roughnessFactor": 0.85
                    },
                    "doubleSided": true
                }));
                material_names.push(p.material.clone());
                materials.len() - 1
            }
        };
        meshes.push(json!({
            "name": p.name,
            "primitives": [{
                "attributes": { "POSITION": pos, "NORMAL": nrm, "TEXCOORD_0": uv },
                "indices": idx,
                "material": material,
                "mode": 4
            }]
        }));
        nodes.push(json!({ "name": p.name, "mesh": meshes.len() - 1 }));
    }
    if nodes.is_empty() {
        return Err(invalid("nothing to export: no piece has triangles".into()));
    }
    let mut doc = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("OxyDesigner {}", env!("CARGO_PKG_VERSION"))
        },
        "scene": 0,
        "scenes": [{ "name": "Garment", "nodes": (0..nodes.len()).collect::<Vec<_>>() }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": b.accessors,
        "bufferViews": b.views,
        "buffers": [{ "byteLength": b.bin.len() }]
    });
    if doc["materials"].as_array().is_some_and(Vec::is_empty) {
        doc.as_object_mut().map(|o| o.remove("materials"));
    }
    let mut json_bytes = serde_json::to_vec(&doc).map_err(io::Error::other)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + b.bin.len();
    let total = u32::try_from(total).map_err(|_| invalid("garment too large for a .glb".into()))?;
    w.write_all(b"glTF")?;
    w.write_all(&2u32.to_le_bytes())?;
    w.write_all(&total.to_le_bytes())?;
    w.write_all(&(json_bytes.len() as u32).to_le_bytes())?;
    w.write_all(b"JSON")?;
    w.write_all(&json_bytes)?;
    w.write_all(&(b.bin.len() as u32).to_le_bytes())?;
    w.write_all(b"BIN\0")?;
    w.write_all(&b.bin)?;
    Ok(())
}

/// Save a `.glb`, atomically.
pub fn save_glb(path: &Path, pieces: &[ExportPiece]) -> io::Result<()> {
    crate::obj_export::write_atomic(path, |w| write_glb(w, pieces))
}

#[cfg(test)]
mod tests {
    use super::*;
    use oxy_math::Vec2;

    fn piece(name: &str, material: &str, y: f32) -> ExportPiece {
        ExportPiece {
            name: name.into(),
            positions: vec![
                Vec3::new(0.0, y, 0.0),
                Vec3::new(1.0, y, 0.0),
                Vec3::new(1.0, y, 1.0),
                Vec3::new(0.0, y, 1.0),
            ],
            normals: vec![Vec3::Y * 2.0; 4],
            uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            material: material.into(),
            color: [0.8, 0.5, 0.2],
        }
    }

    #[test]
    fn glb_reads_back_with_the_gltf_crate() {
        let mut out = Vec::new();
        let pieces = [
            piece("Front", "Jersey", 0.0),
            piece("Back", "Jersey", 1.0),
            piece("Pocket", "Denim", 2.0),
        ];
        write_glb(&mut out, &pieces).unwrap();
        assert_eq!(&out[..4], b"glTF");
        assert_eq!(
            u32::from_le_bytes(out[8..12].try_into().unwrap()) as usize,
            out.len()
        );
        let (doc, buffers, _) = gltf::import_slice(&out).unwrap();
        assert_eq!(doc.meshes().count(), 3);
        // Shared materials are written once.
        assert_eq!(doc.materials().count(), 2);
        let m = doc.materials().next().unwrap();
        assert!(m.double_sided());
        let c = m.pbr_metallic_roughness().base_color_factor();
        assert!(
            (c[0] - srgb_to_linear(0.8)).abs() < 1e-6,
            "colour is linear"
        );
        let prim = doc.meshes().nth(1).unwrap().primitives().next().unwrap();
        let reader = prim.reader(|b| Some(&buffers[b.index()]));
        let p: Vec<[f32; 3]> = reader.read_positions().unwrap().collect();
        assert_eq!(p[0], [0.0, 1.0, 0.0]);
        let n: Vec<[f32; 3]> = reader.read_normals().unwrap().collect();
        assert!(
            (Vec3::from(n[0]).length() - 1.0).abs() < 1e-6,
            "normals are unit length"
        );
        let t: Vec<[f32; 2]> = reader.read_tex_coords(0).unwrap().into_f32().collect();
        assert_eq!(t[3], [0.0, -1.0]);
        let i: Vec<u32> = reader.read_indices().unwrap().into_u32().collect();
        assert_eq!(i, [0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn bad_input_is_rejected() {
        let mut bad = piece("Bad", "J", 0.0);
        bad.triangles.push([0, 1, 7]);
        assert!(write_glb(&mut Vec::new(), &[bad]).is_err());
        let mut bad = piece("Bad", "J", 0.0);
        bad.positions[0].x = f32::NAN;
        assert!(write_glb(&mut Vec::new(), &[bad]).is_err());
        assert!(write_glb(&mut Vec::new(), &[]).is_err());
    }

    #[test]
    fn saved_file_imports_as_a_mesh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shirt.glb");
        save_glb(&path, &[piece("Front", "J", 0.0)]).unwrap();
        let mesh = crate::import_mesh(&path).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
