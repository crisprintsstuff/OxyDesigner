//! Shows an offscreen [`ViewTarget`] inside an egui panel.

use eframe::egui;
use egui_wgpu::wgpu;
use oxy_render::ViewTarget;

/// One rendered view (3D viewport or 2D canvas) displayed as an egui texture.
pub struct ViewPane {
    target: ViewTarget,
    texture: egui::TextureId,
}

impl ViewPane {
    pub fn new(rs: &egui_wgpu::RenderState) -> Self {
        let target = ViewTarget::new(&rs.device, 1, 1);
        let texture = rs.renderer.write().register_native_texture(
            &rs.device,
            target.view(),
            wgpu::FilterMode::Linear,
        );
        Self { target, texture }
    }

    /// Resize the render target to cover `rect` at the current pixel density.
    pub fn fit(&mut self, rs: &egui_wgpu::RenderState, rect: egui::Rect, pixels_per_point: f32) {
        let w = (rect.width() * pixels_per_point).round().max(1.0) as u32;
        let h = (rect.height() * pixels_per_point).round().max(1.0) as u32;
        if self.target.resize(&rs.device, w, h) {
            rs.renderer.write().update_egui_texture_from_wgpu_texture(
                &rs.device,
                self.target.view(),
                wgpu::FilterMode::Linear,
                self.texture,
            );
        }
    }

    pub fn target(&self) -> &ViewTarget {
        &self.target
    }

    /// Draw the last rendered frame into `rect`.
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect) {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter()
            .image(self.texture, rect, uv, egui::Color32::WHITE);
    }
}
