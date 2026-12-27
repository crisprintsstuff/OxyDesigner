//! Shows an offscreen [`ViewTarget`] inside an egui panel.

use eframe::egui;
use egui_wgpu::wgpu;
use oxy_render::ViewTarget;

/// The desktop shares eframe's device. A worker owns its device and must
/// transmit managed egui images because GPU handles are process-local.
pub(crate) struct RenderState {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub adapter: wgpu::Adapter,
    pub native: Option<egui_wgpu::RenderState>,
    pub limit: u32,
}

impl From<egui_wgpu::RenderState> for RenderState {
    fn from(rs: egui_wgpu::RenderState) -> Self {
        Self {
            device: rs.device.clone(),
            queue: rs.queue.clone(),
            adapter: rs.adapter.clone(),
            limit: rs.device.limits().max_texture_dimension_2d,
            native: Some(rs),
        }
    }
}

/// One rendered view (3D viewport or 2D canvas) displayed as an egui texture.
pub struct ViewPane {
    target: ViewTarget,
    texture: egui::TextureId,
    managed: Option<egui::TextureHandle>,
}

impl ViewPane {
    pub fn new(rs: &RenderState) -> Self {
        let target = ViewTarget::new(&rs.device, 1, 1);
        let texture = rs.native.as_ref().map_or_else(Default::default, |native| {
            native.renderer.write().register_native_texture(
                &rs.device,
                target.view(),
                wgpu::FilterMode::Linear,
            )
        });
        Self {
            target,
            texture,
            managed: None,
        }
    }

    /// Resize the render target to cover `rect` at the current pixel density.
    pub fn fit(&mut self, rs: &RenderState, rect: egui::Rect, pixels_per_point: f32) {
        let pixels = |x: f32| ((x * pixels_per_point).round() as u32).clamp(1, rs.limit);
        let (w, h) = (pixels(rect.width()), pixels(rect.height()));
        if self.target.resize(&rs.device, w, h)
            && let Some(native) = &rs.native
        {
            native
                .renderer
                .write()
                .update_egui_texture_from_wgpu_texture(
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
    pub fn paint(&mut self, ui: &egui::Ui, rect: egui::Rect, rs: &RenderState) {
        if rs.native.is_none() {
            let (w, h) = self.target.size();
            let pixels = self
                .target
                .read_pixels(&rs.device, &rs.queue)
                .into_iter()
                .map(|[r, g, b, a]| egui::Color32::from_rgba_unmultiplied(r, g, b, a))
                .collect();
            let image = egui::ColorImage::new([w as usize, h as usize], pixels);
            let options = egui::TextureOptions::LINEAR;
            if let Some(handle) = &mut self.managed {
                handle.set(image, options);
            } else {
                let handle = ui.ctx().load_texture("viewport", image, options);
                self.texture = handle.id();
                self.managed = Some(handle);
            }
        }
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter()
            .image(self.texture, rect, uv, egui::Color32::WHITE);
    }
}
