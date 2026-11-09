use oxy_math::{Aabb3, Vec3};

/// Errors from mesh validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MeshError {
    /// An index points past the end of the vertex array.
    IndexOutOfRange { index: u32, vertex_count: usize },
    /// The normal array length differs from the position array length.
    NormalCountMismatch { positions: usize, normals: usize },
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::IndexOutOfRange {
                index,
                vertex_count,
            } => {
                write!(
                    f,
                    "triangle index {index} out of range ({vertex_count} vertices)"
                )
            }
            Self::NormalCountMismatch { positions, normals } => {
                write!(f, "{normals} normals for {positions} positions")
            }
        }
    }
}

impl std::error::Error for MeshError {}

/// An indexed triangle mesh with per-vertex normals. Units: metres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TriMesh {
    pub positions: Vec<Vec3>,
    /// Per-vertex unit normals; same length as `positions`.
    pub normals: Vec<Vec3>,
    /// Counter-clockwise triangles (front face).
    pub triangles: Vec<[u32; 3]>,
}

impl TriMesh {
    /// Build a mesh and compute smooth, area-weighted vertex normals.
    pub fn from_positions(
        positions: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    ) -> Result<Self, MeshError> {
        let mut mesh = Self {
            normals: vec![Vec3::ZERO; positions.len()],
            positions,
            triangles,
        };
        mesh.check_indices()?;
        mesh.recompute_normals();
        Ok(mesh)
    }

    /// Build a mesh with given normals (normalised on the way in).
    pub fn with_normals(
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
        triangles: Vec<[u32; 3]>,
    ) -> Result<Self, MeshError> {
        if normals.len() != positions.len() {
            return Err(MeshError::NormalCountMismatch {
                positions: positions.len(),
                normals: normals.len(),
            });
        }
        let normals = normals
            .into_iter()
            .map(|n| n.normalize_or(Vec3::Y))
            .collect();
        let mesh = Self {
            positions,
            normals,
            triangles,
        };
        mesh.check_indices()?;
        Ok(mesh)
    }

    fn check_indices(&self) -> Result<(), MeshError> {
        let n = self.positions.len();
        match self.triangles.iter().flatten().find(|&&i| i as usize >= n) {
            Some(&index) => Err(MeshError::IndexOutOfRange {
                index,
                vertex_count: n,
            }),
            None => Ok(()),
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    pub fn bounds(&self) -> Aabb3 {
        Aabb3::from_points(self.positions.iter().copied())
    }

    /// Recompute smooth vertex normals, weighting faces by area.
    pub fn recompute_normals(&mut self) {
        self.normals.clear();
        self.normals.resize(self.positions.len(), Vec3::ZERO);
        for &[a, b, c] in &self.triangles {
            let (pa, pb, pc) = (
                self.positions[a as usize],
                self.positions[b as usize],
                self.positions[c as usize],
            );
            // Unnormalised cross product = 2 × area × face normal.
            let n = (pb - pa).cross(pc - pa);
            for i in [a, b, c] {
                self.normals[i as usize] += n;
            }
        }
        for n in &mut self.normals {
            *n = n.normalize_or(Vec3::Y);
        }
    }

    /// Append another mesh, offsetting its indices.
    pub fn append(&mut self, other: &TriMesh) {
        let base = u32::try_from(self.positions.len()).expect("mesh exceeds u32 vertex indices");
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.triangles
            .extend(other.triangles.iter().map(|t| t.map(|i| i + base)));
    }

    /// Apply a uniform scale and translation in place (e.g. unit conversion).
    pub fn scale_translate(&mut self, scale: f32, offset: Vec3) {
        for p in &mut self.positions {
            *p = *p * scale + offset;
        }
        if scale < 0.0 {
            for n in &mut self.normals {
                *n = -*n;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normals_of_flat_quad_point_up() {
        let m = TriMesh::from_positions(
            vec![
                Vec3::ZERO,
                Vec3::X,
                Vec3::new(1.0, 0.0, -1.0),
                Vec3::new(0.0, 0.0, -1.0),
            ],
            vec![[0, 1, 2], [0, 2, 3]],
        )
        .unwrap();
        for n in &m.normals {
            assert!((*n - Vec3::Y).length() < 1e-6, "{n}");
        }
    }

    #[test]
    fn rejects_bad_indices() {
        let err = TriMesh::from_positions(vec![Vec3::ZERO], vec![[0, 0, 5]]).unwrap_err();
        assert_eq!(
            err,
            MeshError::IndexOutOfRange {
                index: 5,
                vertex_count: 1
            }
        );
    }

    #[test]
    fn append_offsets_indices() {
        let mut a = crate::primitives::uv_sphere(1.0, 8, 4);
        let b = a.clone();
        let (nv, nt) = (a.vertex_count(), a.triangle_count());
        a.append(&b);
        assert_eq!(a.vertex_count(), 2 * nv);
        assert_eq!(a.triangles[nt][0], b.triangles[0][0] + nv as u32);
    }
}
