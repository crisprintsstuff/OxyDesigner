//! Wavefront OBJ + MTL export of draped garments (`docs/FILE_FORMATS.md` §3).
//!
//! One `g` group and one material per piece. Texture coordinates are the
//! pattern's rest positions in metres (one UV unit = 1 m), so a texture
//! authored at real scale tiles correctly. Positions are metres, Y up.

use std::io::{self, Write};
use std::path::Path;

use oxy_math::{Vec2, Vec3};

/// One garment piece to export.
#[derive(Clone, Debug)]
pub struct ExportPiece {
    pub name: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub triangles: Vec<[u32; 3]>,
    /// Material name (written to the MTL).
    pub material: String,
    /// Diffuse colour, sRGB 0–1.
    pub color: [f32; 3],
}

/// Names safe for OBJ/MTL statements (no whitespace).
fn token(s: &str) -> String {
    let t: String = s
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if t.is_empty() { "piece".into() } else { t }
}

/// Write the OBJ text. `mtl_file` is the file name referenced by `mtllib`.
pub fn write_obj<W: Write>(
    w: &mut W,
    pieces: &[ExportPiece],
    mtl_file: Option<&str>,
) -> io::Result<()> {
    writeln!(
        w,
        "# OxyDesigner {} garment export (metres, Y up)",
        env!("CARGO_PKG_VERSION")
    )?;
    if let Some(m) = mtl_file {
        writeln!(w, "mtllib {m}")?;
    }
    let mut base = 1usize; // OBJ indices are 1-based and global
    for p in pieces {
        let n = p.positions.len();
        if p.normals.len() != n || p.uvs.len() != n {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "piece {}: positions, normals and uvs differ in length",
                    p.name
                ),
            ));
        }
        writeln!(w, "g {}", token(&p.name))?;
        writeln!(w, "usemtl {}", token(&p.material))?;
        for v in &p.positions {
            writeln!(w, "v {:.6} {:.6} {:.6}", v.x, v.y, v.z)?;
        }
        for t in &p.uvs {
            writeln!(w, "vt {:.6} {:.6}", t.x, t.y)?;
        }
        for v in &p.normals {
            writeln!(w, "vn {:.5} {:.5} {:.5}", v.x, v.y, v.z)?;
        }
        for t in &p.triangles {
            if t.iter().any(|&i| i as usize >= n) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("piece {}: triangle index out of range", p.name),
                ));
            }
            let [a, b, c] = t.map(|i| i as usize + base);
            writeln!(w, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}")?;
        }
        base += n;
    }
    Ok(())
}

/// Write the MTL text: one diffuse material per distinct material name.
pub fn write_mtl<W: Write>(w: &mut W, pieces: &[ExportPiece]) -> io::Result<()> {
    writeln!(w, "# OxyDesigner materials")?;
    let mut seen: Vec<String> = Vec::new();
    for p in pieces {
        let name = token(&p.material);
        if seen.contains(&name) {
            continue;
        }
        let [r, g, b] = p.color;
        writeln!(w, "newmtl {name}")?;
        writeln!(w, "Kd {r:.4} {g:.4} {b:.4}")?;
        writeln!(w, "Ka 0 0 0")?;
        writeln!(w, "Ks 0 0 0")?;
        writeln!(w, "d 1")?;
        writeln!(w, "illum 1")?;
        seen.push(name);
    }
    Ok(())
}

pub(crate) fn write_atomic(
    path: &Path,
    f: impl FnOnce(&mut io::BufWriter<std::fs::File>) -> io::Result<()>,
) -> io::Result<()> {
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.saving"));
    let result = (|| {
        let mut file = io::BufWriter::new(std::fs::File::create(&tmp)?);
        f(&mut file)?;
        file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Save `path` (.obj) and a `.mtl` beside it, each written atomically.
pub fn save_obj(path: &Path, pieces: &[ExportPiece]) -> io::Result<()> {
    let mtl_path = path.with_extension("mtl");
    let mtl_name = mtl_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "garment.mtl".into());
    write_atomic(&mtl_path, |w| write_mtl(w, pieces))?;
    write_atomic(path, |w| write_obj(w, pieces, Some(&mtl_name)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(name: &str, y: f32) -> ExportPiece {
        ExportPiece {
            name: name.into(),
            positions: vec![
                Vec3::new(0.0, y, 0.0),
                Vec3::new(1.0, y, 0.0),
                Vec3::new(1.0, y, 1.0),
                Vec3::new(0.0, y, 1.0),
            ],
            normals: vec![Vec3::Y; 4],
            uvs: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            material: "Cotton jersey".into(),
            color: [0.8, 0.8, 0.9],
        }
    }

    #[test]
    fn indices_are_global_and_one_based() {
        let mut out = Vec::new();
        write_obj(
            &mut out,
            &[quad("Front", 0.0), quad("Back", 1.0)],
            Some("g.mtl"),
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("mtllib g.mtl"));
        assert!(text.contains("g Front") && text.contains("g Back"));
        assert!(text.contains("usemtl Cotton_jersey"));
        assert!(text.contains("f 1/1/1 2/2/2 3/3/3"));
        assert!(text.contains("f 5/5/5 6/6/6 7/7/7"));
        assert_eq!(text.lines().filter(|l| l.starts_with("v ")).count(), 8);
    }

    #[test]
    fn saved_files_read_back_with_the_obj_importer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("shirt.obj");
        save_obj(&path, &[quad("Front", 0.0), quad("Back", 1.0)]).unwrap();
        let mtl = std::fs::read_to_string(dir.path().join("shirt.mtl")).unwrap();
        // Shared materials are written once.
        assert_eq!(mtl.matches("newmtl").count(), 1);
        let mesh = crate::import_mesh(&path).unwrap();
        assert_eq!(mesh.triangle_count(), 4);
        // No temporary files are left behind.
        let mut names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["shirt.mtl", "shirt.obj"]);
    }

    #[test]
    fn mismatched_arrays_are_rejected() {
        let mut bad = quad("Bad", 0.0);
        bad.uvs.pop();
        assert!(write_obj(&mut Vec::new(), &[bad], None).is_err());
        let mut bad = quad("Bad", 0.0);
        bad.triangles.push([0, 1, 9]);
        assert!(write_obj(&mut Vec::new(), &[bad], None).is_err());
    }
}
