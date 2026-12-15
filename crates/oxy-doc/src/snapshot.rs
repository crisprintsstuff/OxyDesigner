//! Disposable fitting cache. See FILE_FORMATS §1 for the little-endian layout.
use crate::drape::Drape;
use oxy_math::Vec3;
use oxy_pattern::Pattern;

const MAGIC: &[u8; 4] = b"OXS1";

/// A saved fitting or a damaged optional entry. Never authoritative.
#[derive(Debug)]
pub struct Snapshot(pub(crate) Vec<u8>);

// Include vertex order, connectivity and seam pairing. A change in meshing
// or sampling can invalidate an otherwise identical authored project.
fn topology(d: &Drape) -> u32 {
    let mut h = crc32fast::Hasher::new();
    for p in &d.pieces {
        h.update(&p.piece.0.to_le_bytes());
        h.update(&(p.mesh.positions.len() as u64).to_le_bytes());
        for q in &p.mesh.positions {
            for v in q.to_array() {
                h.update(&v.to_le_bytes());
            }
        }
        h.update(&(p.mesh.triangles.len() as u64).to_le_bytes());
        for i in p.mesh.triangles.iter().flatten() {
            h.update(&i.to_le_bytes());
        }
    }
    for (l, _) in d.world.seam_state() {
        for i in [l.a, l.b, l.c, l.t.to_bits()] {
            h.update(&i.to_le_bytes());
        }
    }
    h.finalize()
}

impl Snapshot {
    /// Capture a completed world built from this pattern. Omit partial builds.
    pub fn capture(pattern: &Pattern, d: &Drape) -> Option<Self> {
        let w = &d.world;
        if !d.skipped.is_empty() || w.particle_count() == 0 {
            return None;
        }
        let size = 20 + 24 * w.particle_count() as u64 + 4 * w.seam_link_count() as u64;
        if size > crate::project::MAX_ENTRY_BYTES {
            return None;
        }
        let mut bytes = Vec::with_capacity(size as usize);
        bytes.extend(MAGIC);
        bytes.extend(crate::project::pattern_crc(pattern)?.to_le_bytes());
        bytes.extend(topology(d).to_le_bytes());
        bytes.extend(w.time().to_le_bytes());
        bytes.extend(w.sewn_for().to_le_bytes());
        for p in w.positions().iter().chain(w.velocities()) {
            for v in p.to_array() {
                bytes.extend(v.to_le_bytes());
            }
        }
        for (_, r) in w.seam_state() {
            bytes.extend(r.to_le_bytes());
        }
        Some(Self(bytes))
    }

    pub(crate) fn matches(&self, crc: u32) -> bool {
        self.0.starts_with(MAGIC) && self.0.get(4..8) == Some(&crc.to_le_bytes()[..])
    }

    /// Restore only into a fresh build of the saved pattern with its authored
    /// body and controls. On rejection leave the arrangement and pins intact.
    pub fn restore(&self, pattern: &Pattern, d: &mut Drape) -> bool {
        let n = d.world.particle_count();
        if d.world.settings != crate::drape::settings(pattern)
            || !d.skipped.is_empty()
            || n == 0
            || self.0.len() as u64 != 20 + 24 * n as u64 + 4 * d.world.seam_link_count() as u64
            || !crate::project::pattern_crc(pattern).is_some_and(|crc| self.matches(crc))
            || self.0[8..12] != topology(d).to_le_bytes()
        {
            return false;
        }
        let mut values = self.0[12..]
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        // Exact length checked against rebuilt counts before allocating.
        let mut next = || values.next().expect("validated snapshot length");
        let (time, sewn) = (next(), next());
        let mut field = || {
            (0..n)
                .map(|_| Vec3::new(next(), next(), next()))
                .collect::<Vec<_>>()
        };
        let (x, v) = (field(), field());
        d.world
            .restore_state(&x, &v, &values.collect::<Vec<_>>(), time, sewn)
    }
}
