//! Simulation-mesh preview on the 2D canvas (View → Show simulation mesh).
//!
//! Meshes are cached per piece and rebuilt only for pieces a change touched.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Color32, Stroke};
use oxy_pattern::PieceId;
use oxy_pattern::mesh::{PieceMesh, mesh_piece};

use crate::app::OxyApp;
use crate::canvas_tools::View;

#[derive(Debug, Default)]
pub struct MeshPreview {
    pub enabled: bool,
    cache: BTreeMap<PieceId, Result<PieceMesh, String>>,
}

impl MeshPreview {
    /// Forget meshes of changed pieces.
    pub fn invalidate(&mut self, pieces: &BTreeSet<PieceId>) {
        for p in pieces {
            self.cache.remove(p);
        }
    }

    pub fn clear(&mut self) {
        self.cache.clear();
    }

    /// (vertices, triangles, worst angle in degrees, pieces that failed).
    pub fn stats(&self) -> (usize, usize, f64, usize) {
        let mut out = (0, 0, 180.0f64, 0);
        for m in self.cache.values() {
            match m {
                Ok(m) => {
                    out.0 += m.positions.len();
                    out.1 += m.triangles.len();
                    out.2 = out.2.min(m.min_angle_deg());
                }
                Err(_) => out.3 += 1,
            }
        }
        out
    }
}

impl OxyApp {
    /// Mesh any piece missing from the cache (only while the preview is on).
    pub fn update_mesh_preview(&mut self) {
        if !self.mesh_preview.enabled {
            return;
        }
        let pattern = self.doc.pattern();
        let live: BTreeSet<PieceId> = pattern.pieces().map(|(id, _)| id).collect();
        self.mesh_preview.cache.retain(|id, _| live.contains(id));
        for id in live {
            self.mesh_preview
                .cache
                .entry(id)
                .or_insert_with(|| mesh_piece(pattern, id).map_err(|e| e.to_string()));
        }
    }

    pub fn draw_mesh_preview(&self, painter: &egui::Painter, view: &View) {
        if !self.mesh_preview.enabled {
            return;
        }
        let stroke = Stroke::new(0.6, Color32::from_rgba_unmultiplied(235, 240, 255, 110));
        let pattern = self.doc.pattern();
        for (id, mesh) in &self.mesh_preview.cache {
            let (Ok(mesh), Some(piece)) = (mesh, pattern.piece(*id)) else {
                continue;
            };
            let pts: Vec<egui::Pos2> = mesh
                .world_positions(&piece.transform)
                .into_iter()
                .map(|p| view.to_screen(p))
                .collect();
            // Each interior edge belongs to two triangles; draw it once.
            let mut edges = BTreeSet::new();
            for t in &mesh.triangles {
                for k in 0..3 {
                    let (a, b) = (t[k], t[(k + 1) % 3]);
                    edges.insert((a.min(b), a.max(b)));
                }
            }
            for (a, b) in edges {
                painter.line_segment([pts[a as usize], pts[b as usize]], stroke);
            }
        }
    }
}
