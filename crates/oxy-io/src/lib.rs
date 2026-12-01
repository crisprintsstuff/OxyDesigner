//! Import/export adapters.
//!
//! Static mesh import from OBJ and glTF 2.0 (`.gltf`/`.glb`) into
//! [`oxy_mesh::TriMesh`], and export of draped garments as OBJ + MTL
//! ([`obj_export`]) or glTF binary ([`glb_export`]). Other formats follow
//! `docs/FILE_FORMATS.md`.

pub mod glb_export;
pub mod obj_export;

use std::path::Path;

use oxy_math::{Mat4, Vec3};
use oxy_mesh::{MeshError, TriMesh};

/// Errors from importing files.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("unsupported file extension `{0}` (expected obj, gltf or glb)")]
    UnsupportedExtension(String),
    #[error("OBJ: {0}")]
    Obj(#[from] tobj::LoadError),
    #[error("glTF: {0}")]
    Gltf(#[from] gltf::Error),
    #[error("invalid mesh: {0}")]
    Mesh(#[from] MeshError),
    #[error("the file contains no triangle geometry")]
    Empty,
}

/// File extensions [`export_garment`] can write.
pub const GARMENT_EXPORT_EXTENSIONS: &[&str] = &["glb", "obj"];

/// Save draped garment pieces, choosing the format by extension: `.glb`
/// (glTF binary) or `.obj` (with a `.mtl` beside it).
pub fn export_garment(path: &Path, pieces: &[obj_export::ExportPiece]) -> std::io::Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "glb" => glb_export::save_glb(path, pieces),
        "obj" => obj_export::save_obj(path, pieces),
        _ => Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("cannot export `.{ext}`: use .glb or .obj"),
        )),
    }
}

/// File extensions accepted by [`import_mesh`].
pub const MESH_EXTENSIONS: &[&str] = &["obj", "gltf", "glb"];

/// Import all triangle geometry in a file as one merged mesh in metres.
///
/// - OBJ has no unit; it is read as metres. Callers may rescale.
/// - glTF is metres by specification. Node transforms are applied.
pub fn import_mesh(path: &Path) -> Result<TriMesh, ImportError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let mesh = match ext.as_str() {
        "obj" => import_obj(path)?,
        "gltf" | "glb" => import_gltf(path)?,
        _ => return Err(ImportError::UnsupportedExtension(ext)),
    };
    if mesh.is_empty() {
        Err(ImportError::Empty)
    } else {
        Ok(mesh)
    }
}

/// Import an avatar: like [`import_mesh`], then rescale from centimetres when
/// the mesh is taller than 10 m (many assets are authored in cm; no body is
/// 10 m tall). Returns the mesh and whether it was rescaled.
pub fn import_avatar(path: &Path) -> Result<(TriMesh, bool), ImportError> {
    let mut mesh = import_mesh(path)?;
    let scaled = mesh.bounds().size().max_element() > 10.0;
    if scaled {
        mesh.scale_translate(0.01, Vec3::ZERO);
    }
    Ok((mesh, scaled))
}

fn import_obj(path: &Path) -> Result<TriMesh, ImportError> {
    let opts = tobj::LoadOptions {
        triangulate: true,
        single_index: true,
        ..Default::default()
    };
    let (models, _materials) = tobj::load_obj(path, &opts)?;
    let mut out = TriMesh::default();
    for model in models {
        let m = &model.mesh;
        let positions: Vec<Vec3> = m
            .positions
            .chunks_exact(3)
            .map(|p| Vec3::new(p[0], p[1], p[2]))
            .collect();
        let triangles: Vec<[u32; 3]> = m
            .indices
            .chunks_exact(3)
            .map(|t| [t[0], t[1], t[2]])
            .collect();
        let part = if m.normals.len() == m.positions.len() {
            let normals = m
                .normals
                .chunks_exact(3)
                .map(|n| Vec3::new(n[0], n[1], n[2]))
                .collect();
            TriMesh::with_normals(positions, normals, triangles)?
        } else {
            TriMesh::from_positions(positions, triangles)?
        };
        out.append(&part);
    }
    Ok(out)
}

fn import_gltf(path: &Path) -> Result<TriMesh, ImportError> {
    let (doc, buffers, _images) = gltf::import(path)?;
    let mut out = TriMesh::default();
    let scenes: Vec<_> = match doc.default_scene() {
        Some(s) => vec![s],
        None => doc.scenes().collect(),
    };
    for scene in scenes {
        for node in scene.nodes() {
            visit_node(&node, Mat4::IDENTITY, &buffers, &mut out)?;
        }
    }
    Ok(out)
}

fn visit_node(
    node: &gltf::Node<'_>,
    parent: Mat4,
    buffers: &[gltf::buffer::Data],
    out: &mut TriMesh,
) -> Result<(), ImportError> {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    if let Some(mesh) = node.mesh() {
        let normal_mat = world.inverse().transpose();
        for prim in mesh.primitives() {
            if prim.mode() != gltf::mesh::Mode::Triangles {
                continue;
            }
            let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
            let Some(pos) = reader.read_positions() else {
                continue;
            };
            let positions: Vec<Vec3> = pos.map(|p| world.transform_point3(Vec3::from(p))).collect();
            let triangles: Vec<[u32; 3]> = match reader.read_indices() {
                Some(idx) => {
                    let idx: Vec<u32> = idx.into_u32().collect();
                    idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect()
                }
                None => (0..positions.len() as u32 / 3)
                    .map(|i| [3 * i, 3 * i + 1, 3 * i + 2])
                    .collect(),
            };
            let mut part = match reader.read_normals() {
                Some(n) => {
                    let normals = n
                        .map(|n| normal_mat.transform_vector3(Vec3::from(n)))
                        .collect();
                    TriMesh::with_normals(positions, normals, triangles)?
                }
                None => TriMesh::from_positions(positions, triangles)?,
            };
            // A mirroring transform flips winding; restore counter-clockwise fronts.
            if world.determinant() < 0.0 {
                for t in &mut part.triangles {
                    t.swap(1, 2);
                }
            }
            out.append(&part);
        }
    }
    for child in node.children() {
        visit_node(&child, world, buffers, out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn write(dir: &tempfile::TempDir, name: &str, contents: &[u8]) -> std::path::PathBuf {
        let path = dir.path().join(name);
        std::fs::File::create(&path)
            .unwrap()
            .write_all(contents)
            .unwrap();
        path
    }

    #[test]
    fn imports_obj_quad_as_two_triangles() {
        let dir = tempfile::tempdir().unwrap();
        let p = write(
            &dir,
            "quad.obj",
            b"v 0 0 0\nv 1 0 0\nv 1 0 -1\nv 0 0 -1\nf 1 2 3 4\n",
        );
        let m = import_mesh(&p).unwrap();
        assert_eq!(m.vertex_count(), 4);
        assert_eq!(m.triangle_count(), 2);
        assert!((m.normals[0] - Vec3::Y).length() < 1e-6);
    }

    #[test]
    fn imports_minimal_gltf_with_node_translation() {
        // One triangle in an embedded base64 buffer (3 × vec3<f32> = 36 bytes).
        let floats: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let bytes: Vec<u8> = floats.iter().flat_map(|f| f.to_le_bytes()).collect();
        let b64 = base64_encode(&bytes);
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],
            "nodes":[{{"mesh":0,"translation":[0,2,0]}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                "min":[0,0,0],"max":[1,1,0]}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}}],
            "buffers":[{{"byteLength":36,"uri":"data:application/octet-stream;base64,{b64}"}}]}}"#
        );
        let dir = tempfile::tempdir().unwrap();
        let p = write(&dir, "tri.gltf", json.as_bytes());
        let m = import_mesh(&p).unwrap();
        assert_eq!(m.triangle_count(), 1);
        assert_eq!(m.positions[2], Vec3::new(0.0, 3.0, 0.0));
        assert!((m.normals[0] - Vec3::Z).length() < 1e-6);
    }

    #[test]
    fn avatars_in_centimetres_are_rescaled() {
        let dir = tempfile::tempdir().unwrap();
        let cm = write(&dir, "cm.obj", b"v 0 0 0\nv 50 0 0\nv 0 170 0\nf 1 2 3\n");
        let (mesh, scaled) = import_avatar(&cm).unwrap();
        assert!(scaled);
        assert!((mesh.bounds().size().y - 1.7).abs() < 1e-5);
        let m = write(&dir, "m.obj", b"v 0 0 0\nv 0.5 0 0\nv 0 1.7 0\nf 1 2 3\n");
        assert!(!import_avatar(&m).unwrap().1);
    }

    #[test]
    fn rejects_unknown_extension() {
        let e = import_mesh(Path::new("x.stl")).unwrap_err();
        assert!(matches!(e, ImportError::UnsupportedExtension(ref s) if s == "stl"));
    }

    fn base64_encode(data: &[u8]) -> String {
        const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in data.chunks(3) {
            let n = (u32::from(c[0]) << 16)
                | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                | u32::from(*c.get(2).unwrap_or(&0));
            for i in 0..4 {
                if i <= c.len() {
                    s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
                } else {
                    s.push('=');
                }
            }
        }
        s
    }
}
