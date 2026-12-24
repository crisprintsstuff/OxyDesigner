//! Quality triangulation of a 2D region (`docs/PATTERN_SYSTEM.md` §6).
//!
//! Input is plain geometry: a closed outer boundary, optional holes and
//! optional constraint polylines (internal lines), all already sampled. The
//! result is a constrained Delaunay triangulation refined to a target edge
//! length and minimum angle (Ruppert-style refinement via `spade`).
//!
//! Refinement may split boundary and constraint segments to reach the
//! quality target. Every vertex on an input segment is therefore reported
//! with the segment it lies on and its position along it, so callers can map
//! mesh vertices back to their own parameterisation (e.g. pattern edges).

use oxy_math::{DVec2, polygon};
use spade::{
    AngleLimit, ConstrainedDelaunayTriangulation, Point2, RefinementParameters, Triangulation,
    handles::FixedVertexHandle,
};

/// What to triangulate. Loops are closed implicitly (no repeated end point).
#[derive(Clone, Debug, Default)]
pub struct RegionInput {
    /// Outer boundary, counter-clockwise.
    pub outer: Vec<DVec2>,
    /// Holes, any orientation.
    pub holes: Vec<Vec<DVec2>>,
    /// Open polylines that must appear as mesh edges. They lie inside the
    /// region; a point may coincide exactly with a boundary point or with
    /// another polyline's point, which is then shared.
    pub polylines: Vec<Vec<DVec2>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegionOptions {
    /// Target triangle edge length (metres).
    pub edge_length: f64,
    /// Minimum angle target in degrees (≤ 30 for guaranteed termination).
    pub min_angle_deg: f64,
    /// Laplacian smoothing passes over interior vertices.
    pub smoothing_passes: u32,
}

impl RegionOptions {
    pub fn new(edge_length: f64) -> Self {
        Self {
            edge_length,
            min_angle_deg: 25.0,
            smoothing_passes: 2,
        }
    }
}

/// A mesh vertex lying on an input segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnSegment {
    pub vertex: u32,
    /// Segment index: segment `i` runs from input point `i` to `i + 1`
    /// (wrapping for loops).
    pub segment: usize,
    /// Position along the segment, `0 ≤ t < 1` (0 = an input point).
    pub t: f64,
}

/// The triangulated region.
#[derive(Clone, Debug, Default)]
pub struct RegionMesh {
    pub positions: Vec<DVec2>,
    /// Counter-clockwise triangles.
    pub triangles: Vec<[u32; 3]>,
    /// Vertices on the outer boundary, in boundary order.
    pub outer: Vec<OnSegment>,
    /// Vertices on each hole, in hole order.
    pub holes: Vec<Vec<OnSegment>>,
    /// Vertices on each polyline, from its start to its end.
    pub polylines: Vec<Vec<OnSegment>>,
    /// `false` if refinement hit its vertex budget before reaching the target.
    pub refinement_complete: bool,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MeshError {
    #[error("the outline needs at least 3 distinct points")]
    TooFewPoints,
    #[error("edge length must be positive and finite")]
    BadEdgeLength,
    #[error("input points must be finite")]
    NonFinite,
    #[error("triangulation failed: {0}")]
    Triangulation(String),
}

impl RegionMesh {
    /// Smallest interior angle over all triangles, in degrees.
    pub fn min_angle_deg(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| triangle_min_angle(t.map(|i| self.positions[i as usize])))
            .fold(180.0, f64::min)
    }

    /// Total triangle area.
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| signed_area(t.map(|i| self.positions[i as usize])))
            .sum()
    }
}

fn signed_area([a, b, c]: [DVec2; 3]) -> f64 {
    0.5 * (b - a).perp_dot(c - a)
}

/// Smallest angle of a triangle in degrees.
pub fn triangle_min_angle([a, b, c]: [DVec2; 3]) -> f64 {
    let ang = |p: DVec2, q: DVec2, r: DVec2| (q - p).angle_to(r - p).abs().to_degrees();
    ang(a, b, c).min(ang(b, c, a)).min(ang(c, a, b))
}

/// Triangulate a region. See the module docs.
pub fn triangulate(input: &RegionInput, opts: &RegionOptions) -> Result<RegionMesh, MeshError> {
    let d = opts.edge_length;
    if !(d > 0.0 && d.is_finite()) {
        return Err(MeshError::BadEdgeLength);
    }
    if input.outer.len() < 3 {
        return Err(MeshError::TooFewPoints);
    }
    let all = || {
        input
            .outer
            .iter()
            .chain(input.holes.iter().flatten())
            .chain(input.polylines.iter().flatten())
    };
    if !all().all(|p| p.is_finite()) {
        return Err(MeshError::NonFinite);
    }

    // Input chains in one vertex list; remember where each one starts.
    struct Chain {
        /// Index into `points` of each input point.
        idx: Vec<usize>,
        closed: bool,
    }
    let mut points: Vec<Point2<f64>> = Vec::new();
    let mut chains: Vec<Chain> = Vec::new();
    let mut edges: Vec<[usize; 2]> = Vec::new();
    // Internal polylines are added as plain vertices first and constrained
    // only after refinement: spade decides inside/outside by the parity of
    // constraint crossings, which an internal line would flip.
    let mut deferred: Vec<[usize; 2]> = Vec::new();
    let mut push_chain = |pts: &[DVec2], closed: bool, points: &mut Vec<Point2<f64>>| {
        let idx: Vec<usize> = pts
            .iter()
            .map(|p| {
                let q = Point2::new(p.x, p.y);
                let shared = (!closed)
                    .then(|| points.iter().position(|o| *o == q))
                    .flatten();
                shared.unwrap_or_else(|| {
                    points.push(q);
                    points.len() - 1
                })
            })
            .collect();
        let n = idx.len();
        let segs = if closed { n } else { n.saturating_sub(1) };
        for i in 0..segs {
            let e = [idx[i], idx[(i + 1) % n]];
            if closed {
                edges.push(e)
            } else {
                deferred.push(e)
            }
        }
        chains.push(Chain { idx, closed });
    };
    push_chain(&input.outer, true, &mut points);
    for h in &input.holes {
        push_chain(h, true, &mut points);
    }
    for l in &input.polylines {
        push_chain(l, false, &mut points);
    }

    let mut cdt: ConstrainedDelaunayTriangulation<Point2<f64>> =
        ConstrainedDelaunayTriangulation::bulk_load_cdt(points.clone(), edges)
            .map_err(|e| MeshError::Triangulation(format!("{e:?}")))?;

    let outer_area = polygon::signed_area(&input.outer).abs();
    // Refinement splits any triangle above the area limit, so triangles end
    // up smaller than the limit. 1.3× an equilateral triangle of side `d`
    // makes the *average* edge come out close to `d`.
    let target_area = 1.3 * 3f64.sqrt() / 4.0 * d * d;
    let expected = (outer_area / target_area * 2.5) as usize + 1000;
    let params = || {
        RefinementParameters::<f64>::new()
            .with_angle_limit(AngleLimit::from_deg(opts.min_angle_deg))
            .with_max_allowed_area(target_area)
            .with_min_required_area(target_area * 1e-4)
            .with_max_additional_vertices(expected)
            .exclude_outer_faces(true)
    };
    let result = cdt.refine(params());

    // Remember outer faces by their (sorted) vertices: constraining the
    // internal lines below only changes faces inside the region.
    let key = |mut t: [u32; 3]| {
        t.sort_unstable();
        t
    };
    let outer_faces: std::collections::HashSet<[u32; 3]> = result
        .excluded_faces
        .iter()
        .map(|&f| key(cdt.face(f).vertices().map(|v| v.fix().index() as u32)))
        .collect();
    // `try_add_constraint` skips a segment that would cross an existing
    // constraint (e.g. two internal lines crossing) instead of panicking.
    for [a, b] in deferred {
        let _ = cdt.try_add_constraint(
            FixedVertexHandle::from_index(a),
            FixedVertexHandle::from_index(b),
        );
    }

    // Collect vertices and inner faces.
    let positions: Vec<DVec2> = cdt
        .vertices()
        .map(|v| DVec2::new(v.position().x, v.position().y))
        .collect();
    let mut triangles: Vec<[u32; 3]> = cdt
        .inner_faces()
        .map(|f| f.vertices().map(|v| v.fix().index() as u32))
        .filter(|t| !outer_faces.contains(&key(*t)))
        .collect();
    for t in &mut triangles {
        if signed_area(t.map(|i| positions[i as usize])) < 0.0 {
            t.swap(1, 2);
        }
    }

    // Vertices that sit on constraint edges, located on their input segment.
    let constrained: Vec<u32> = {
        let mut set = std::collections::BTreeSet::new();
        for e in cdt.undirected_edges().filter(|e| e.is_constraint_edge()) {
            for v in e.vertices() {
                set.insert(v.fix().index() as u32);
            }
        }
        set.into_iter().collect()
    };
    let tol = d * 1e-6;
    let locate = |chain: &Chain| -> Vec<OnSegment> {
        let len = chain.idx.len();
        let segs = if chain.closed {
            len
        } else {
            len.saturating_sub(1)
        };
        let p = |i: usize| DVec2::new(points[chain.idx[i]].x, points[chain.idx[i]].y);
        let mut found: Vec<OnSegment> = Vec::new();
        for &v in &constrained {
            let q = positions[v as usize];
            // The original input points of this chain are exact.
            let idx = v as usize;
            if let Some(segment) = chain.idx.iter().position(|&i| i == idx) {
                found.push(OnSegment {
                    vertex: v,
                    segment,
                    t: 0.0,
                });
                continue;
            }
            if idx < points.len() {
                continue; // an input point of another chain
            }
            for s in 0..segs {
                let (a, b) = (p(s), p((s + 1) % len));
                let ab = b - a;
                let len2 = ab.length_squared();
                if len2 == 0.0 {
                    continue;
                }
                let t = (q - a).dot(ab) / len2;
                if t > 0.0 && t < 1.0 && (a + ab * t).distance(q) <= tol {
                    found.push(OnSegment {
                        vertex: v,
                        segment: s,
                        t,
                    });
                    break;
                }
            }
        }
        found.sort_by(|x, y| x.segment.cmp(&y.segment).then(x.t.total_cmp(&y.t)));
        if !chain.closed {
            // The last input point has no outgoing segment; it sorts last via its index.
            found.sort_by(|x, y| {
                let key = |o: &OnSegment| o.segment as f64 + o.t;
                key(x).total_cmp(&key(y))
            });
        }
        found
    };
    let outer = locate(&chains[0]);
    let holes = chains[1..1 + input.holes.len()]
        .iter()
        .map(locate)
        .collect();
    let polylines = chains[1 + input.holes.len()..].iter().map(locate).collect();

    let mut mesh = RegionMesh {
        positions,
        triangles,
        outer,
        holes,
        polylines,
        refinement_complete: result.refinement_complete,
    };
    let fixed: std::collections::HashSet<u32> = constrained.into_iter().collect();
    smooth(&mut mesh, &fixed, opts.smoothing_passes);
    Ok(mesh)
}

/// Sine of a triangle's smallest angle, without trigonometry:
/// `sin θ_min = 2·area / (b·c)`, where `b` and `c` are the two longest
/// edges (the smallest angle lies between them). Monotone in `θ_min` for
/// every triangle (`θ_min ≤ 60°`), and negative when inverted.
fn min_angle_sine([a, b, c]: [DVec2; 3]) -> f64 {
    // Squared lengths: one square root instead of three.
    let mut l2 = [
        (b - a).length_squared(),
        (c - b).length_squared(),
        (a - c).length_squared(),
    ];
    l2.sort_by(f64::total_cmp);
    let denom = (l2[1] * l2[2]).sqrt();
    if denom == 0.0 {
        -1.0
    } else {
        2.0 * signed_area([a, b, c]) / denom
    }
}

/// Laplacian smoothing of unconstrained vertices. A move is kept only if
/// the smallest angle among incident triangles does not get smaller, so
/// smoothing never lowers the mesh's minimum angle (or inverts a triangle).
fn smooth(mesh: &mut RegionMesh, fixed: &std::collections::HashSet<u32>, passes: u32) {
    let n = mesh.positions.len();
    let mut neighbours: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut incident: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (ti, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            neighbours[a as usize].push(b);
            neighbours[b as usize].push(a);
            incident[t[k] as usize].push(ti);
        }
    }
    for list in &mut neighbours {
        list.sort_unstable();
        list.dedup();
    }
    for _ in 0..passes {
        for v in 0..n {
            if fixed.contains(&(v as u32)) || neighbours[v].is_empty() || incident[v].is_empty() {
                continue;
            }
            let centroid = neighbours[v]
                .iter()
                .map(|&u| mesh.positions[u as usize])
                .sum::<DVec2>()
                / neighbours[v].len() as f64;
            let quality = |m: &RegionMesh| {
                incident[v]
                    .iter()
                    .map(|&ti| min_angle_sine(m.triangles[ti].map(|i| m.positions[i as usize])))
                    .fold(f64::INFINITY, f64::min)
            };
            let before = quality(mesh);
            let old = mesh.positions[v];
            mesh.positions[v] = centroid;
            if quality(mesh) < before {
                mesh.positions[v] = old;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(s: f64) -> Vec<DVec2> {
        vec![
            DVec2::ZERO,
            DVec2::new(s, 0.0),
            DVec2::new(s, s),
            DVec2::new(0.0, s),
        ]
    }

    #[test]
    fn square_meshes_to_target_quality() {
        let m = triangulate(
            &RegionInput {
                outer: square(0.2),
                ..Default::default()
            },
            &RegionOptions::new(0.02),
        )
        .unwrap();
        assert!(m.refinement_complete);
        assert!((m.area() - 0.04).abs() < 1e-12, "area {}", m.area());
        assert!(
            m.min_angle_deg() >= 25.0 - 1e-9,
            "min angle {}",
            m.min_angle_deg()
        );
        // Boundary is ordered and includes the four corners at t = 0.
        let corners: Vec<_> = m
            .outer
            .iter()
            .filter(|o| o.t == 0.0)
            .map(|o| o.segment)
            .collect();
        assert_eq!(corners, vec![0, 1, 2, 3]);
        assert!(
            m.outer.len() >= 4 * 10,
            "boundary refined to ~edge length: {}",
            m.outer.len()
        );
    }

    #[test]
    fn holes_are_left_empty() {
        let hole = vec![
            DVec2::new(0.05, 0.05),
            DVec2::new(0.05, 0.15),
            DVec2::new(0.15, 0.15),
            DVec2::new(0.15, 0.05),
        ];
        let m = triangulate(
            &RegionInput {
                outer: square(0.2),
                holes: vec![hole],
                ..Default::default()
            },
            &RegionOptions::new(0.02),
        )
        .unwrap();
        assert!(
            (m.area() - (0.04 - 0.01)).abs() < 1e-12,
            "area {}",
            m.area()
        );
        assert!(!m.holes[0].is_empty());
    }

    #[test]
    fn polyline_becomes_mesh_edges() {
        let line = vec![DVec2::new(0.03, 0.1), DVec2::new(0.17, 0.12)];
        let m = triangulate(
            &RegionInput {
                outer: square(0.2),
                polylines: vec![line],
                ..Default::default()
            },
            &RegionOptions::new(0.02),
        )
        .unwrap();
        let pl = &m.polylines[0];
        assert!(pl.len() >= 2);
        assert_eq!((pl[0].segment, pl[0].t), (0, 0.0));
        // Consecutive polyline vertices are joined by a triangle edge.
        let has_edge = |a: u32, b: u32| {
            m.triangles.iter().any(|t| {
                (0..3).any(|k| {
                    (t[k] == a && t[(k + 1) % 3] == b) || (t[k] == b && t[(k + 1) % 3] == a)
                })
            })
        };
        assert!(pl.windows(2).all(|w| has_edge(w[0].vertex, w[1].vertex)));
    }

    #[test]
    fn rejects_bad_input() {
        let opts = RegionOptions::new(0.02);
        assert_eq!(
            triangulate(&RegionInput::default(), &opts).unwrap_err(),
            MeshError::TooFewPoints
        );
        let i = RegionInput {
            outer: square(1.0),
            ..Default::default()
        };
        assert_eq!(
            triangulate(&i, &RegionOptions::new(0.0)).unwrap_err(),
            MeshError::BadEdgeLength
        );
        let mut nan = square(1.0);
        nan[1].x = f64::NAN;
        let i = RegionInput {
            outer: nan,
            ..Default::default()
        };
        assert_eq!(triangulate(&i, &opts).unwrap_err(), MeshError::NonFinite);
    }
}
