//! Import/export adapters.
//!
//! Static mesh import from OBJ and glTF 2.0 (`.gltf`/`.glb`) into
//! [`oxy_mesh::TriMesh`], and export of draped garments as OBJ + MTL
//! ([`obj_export`]) or glTF binary ([`glb_export`]). Other formats follow
//! `docs/FILE_FORMATS.md`.

pub mod glb_export;
pub mod obj_export;

use std::path::Path;

use oxy_avatar::import::Prepared;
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
/// - Skinned glTF meshes are imported in the pose the file shows.
pub fn import_mesh(path: &Path) -> Result<TriMesh, ImportError> {
    import_with_joints(path).map(|(mesh, _)| mesh)
}

/// Named skeleton joints in world space.
type Joints = Vec<(String, Vec3)>;

fn import_with_joints(path: &Path) -> Result<(TriMesh, Joints), ImportError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let (mesh, joints) = match ext.as_str() {
        "obj" => (import_obj(path)?, Vec::new()),
        "gltf" | "glb" => import_gltf(path)?,
        _ => return Err(ImportError::UnsupportedExtension(ext)),
    };
    if mesh.is_empty() {
        Err(ImportError::Empty)
    } else {
        Ok((mesh, joints))
    }
}

/// Import an avatar and bring it to metres, Y up, standing on the floor and
/// facing +Z ([`oxy_avatar::import::prepare`]). A glTF skeleton gives the
/// joint positions; other meshes are measured.
pub fn import_avatar(path: &Path) -> Result<Prepared, ImportError> {
    let (mesh, joints) = import_with_joints(path)?;
    Ok(oxy_avatar::import::prepare(mesh, joints))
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

fn import_gltf(path: &Path) -> Result<(TriMesh, Joints), ImportError> {
    let (doc, buffers, _images) = gltf::import(path)?;
    let mut out = TriMesh::default();
    let scenes: Vec<_> = match doc.default_scene() {
        Some(s) => vec![s],
        None => doc.scenes().collect(),
    };
    let mut worlds = vec![None; doc.nodes().len()];
    for node in scenes.iter().flat_map(gltf::Scene::nodes) {
        place_nodes(&node, Mat4::IDENTITY, &mut worlds);
    }
    for node in doc.nodes() {
        if let Some(world) = worlds[node.index()] {
            read_node(&node, world, &worlds, &buffers, &mut out)?;
        }
    }
    let mut seen = vec![false; worlds.len()];
    let joints = doc
        .skins()
        .flat_map(|s| s.joints().collect::<Vec<_>>())
        .filter(|j| !std::mem::replace(&mut seen[j.index()], true))
        .filter_map(|j| {
            let at = worlds[j.index()]?.transform_point3(Vec3::ZERO);
            Some((j.name()?.to_owned(), at))
        })
        .collect();
    Ok((out, joints))
}

/// World transform of every node in the scene, by node index.
fn place_nodes(node: &gltf::Node<'_>, parent: Mat4, worlds: &mut [Option<Mat4>]) {
    let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
    worlds[node.index()] = Some(world);
    for child in node.children() {
        place_nodes(&child, world, worlds);
    }
}

fn read_node(
    node: &gltf::Node<'_>,
    world: Mat4,
    worlds: &[Option<Mat4>],
    buffers: &[gltf::buffer::Data],
    out: &mut TriMesh,
) -> Result<(), ImportError> {
    let Some(mesh) = node.mesh() else {
        return Ok(());
    };
    // Joint matrices place skinned vertices; the node's own transform is
    // ignored then (glTF 2.0 §3.7.3.3).
    let skin: Option<Vec<Mat4>> = node.skin().map(|skin| {
        let inverse: Vec<Mat4> = skin
            .reader(|b| buffers.get(b.index()).map(|d| &d.0[..]))
            .read_inverse_bind_matrices()
            .map(|m| m.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();
        skin.joints()
            .enumerate()
            .map(|(i, j)| {
                worlds[j.index()].unwrap_or(Mat4::IDENTITY)
                    * inverse.get(i).copied().unwrap_or(Mat4::IDENTITY)
            })
            .collect()
    });
    for prim in mesh.primitives() {
        if prim.mode() != gltf::mesh::Mode::Triangles {
            continue;
        }
        let reader = prim.reader(|b| buffers.get(b.index()).map(|d| &d.0[..]));
        let Some(pos) = reader.read_positions() else {
            continue;
        };
        let pos: Vec<Vec3> = pos.map(Vec3::from).collect();
        let weights = skin
            .as_ref()
            .and_then(|m| Some((m, reader.read_joints(0)?, reader.read_weights(0)?)));
        let matrices: Vec<Mat4> = match weights {
            Some((skin, joints, weights)) => joints
                .into_u16()
                .zip(weights.into_f32())
                .map(|(j, w)| skinned(skin, j, w).unwrap_or(world))
                .collect(),
            None => Vec::new(),
        };
        let at = |i: usize| matrices.get(i).copied().unwrap_or(world);
        let positions: Vec<Vec3> = pos
            .iter()
            .enumerate()
            .map(|(i, p)| at(i).transform_point3(*p))
            .collect();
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
                let fixed = world.inverse().transpose();
                let normals = n
                    .enumerate()
                    .map(|(i, n)| {
                        let m = matrices.get(i).map_or(fixed, |m| m.inverse().transpose());
                        m.transform_vector3(Vec3::from(n))
                    })
                    .collect();
                TriMesh::with_normals(positions, normals, triangles)?
            }
            None => TriMesh::from_positions(positions, triangles)?,
        };
        // A mirroring transform flips winding; restore counter-clockwise fronts.
        if at(0).determinant() < 0.0 {
            for t in &mut part.triangles {
                t.swap(1, 2);
            }
        }
        out.append(&part);
    }
    Ok(())
}

/// Weighted joint matrix of a vertex, or `None` without usable weights.
fn skinned(skin: &[Mat4], joints: [u16; 4], weights: [f32; 4]) -> Option<Mat4> {
    let total: f32 = weights.iter().sum();
    if !(total.is_finite() && total > 1e-6) {
        return None;
    }
    let mut m = Mat4::ZERO;
    for (j, w) in joints.into_iter().zip(weights) {
        m += *skin.get(usize::from(j))? * (w / total);
    }
    Some(m)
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
    fn skinned_meshes_import_in_their_shown_pose() {
        // A triangle bound to a joint at x = 1 that the scene has moved up by
        // two metres. The mesh node's own translation must be ignored.
        let mut bytes: Vec<u8> = [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        bytes.extend([0u8; 12]);
        for _ in 0..3 {
            bytes.extend([1.0f32, 0.0, 0.0, 0.0].iter().flat_map(|f| f.to_le_bytes()));
        }
        let inverse = Mat4::from_translation(-Vec3::X).to_cols_array();
        bytes.extend(inverse.iter().flat_map(|f| f.to_le_bytes()));
        let b64 = base64_encode(&bytes);
        let json = format!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0,1]}}],
            "nodes":[{{"mesh":0,"skin":0,"translation":[9,9,9]}},
                {{"name":"upperarm.L","translation":[1,2,0]}}],
            "skins":[{{"joints":[1],"inverseBindMatrices":3}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"JOINTS_0":1,"WEIGHTS_0":2}}}}]}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3",
                "min":[0,0,0],"max":[1,1,0]}},
                {{"bufferView":1,"componentType":5121,"count":3,"type":"VEC4"}},
                {{"bufferView":2,"componentType":5126,"count":3,"type":"VEC4"}},
                {{"bufferView":3,"componentType":5126,"count":1,"type":"MAT4"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}},
                {{"buffer":0,"byteOffset":36,"byteLength":12}},
                {{"buffer":0,"byteOffset":48,"byteLength":48}},
                {{"buffer":0,"byteOffset":96,"byteLength":64}}],
            "buffers":[{{"byteLength":160,"uri":"data:application/octet-stream;base64,{b64}"}}]}}"#
        );
        let dir = tempfile::tempdir().unwrap();
        let p = write(&dir, "skin.gltf", json.as_bytes());
        let (m, joints) = import_with_joints(&p).unwrap();
        assert_eq!(m.positions[2], Vec3::new(0.0, 3.0, 0.0));
        assert!((m.normals[0] - Vec3::Z).length() < 1e-6);
        assert_eq!(
            joints,
            [("upperarm.L".to_owned(), Vec3::new(1.0, 2.0, 0.0))]
        );
    }

    #[test]
    fn avatars_in_centimetres_are_rescaled() {
        let dir = tempfile::tempdir().unwrap();
        let cm = write(&dir, "cm.obj", b"v 0 0 0\nv 50 0 0\nv 0 170 0\nf 1 2 3\n");
        let p = import_avatar(&cm).unwrap();
        assert_eq!(p.corrections.scale, Some(0.01));
        assert!((p.mesh.bounds().size().y - 1.7).abs() < 1e-5);
        let m = write(&dir, "m.obj", b"v 0 0 0\nv 0.5 0 0\nv 0 1.7 0\nf 1 2 3\n");
        assert_eq!(import_avatar(&m).unwrap().corrections.scale, None);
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
