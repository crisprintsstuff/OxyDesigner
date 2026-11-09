use wgpu::{Device, Extent3d, Texture, TextureView};

/// Format of the resolved, displayable colour texture.
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Depth buffer format.
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// MSAA sample count for view rendering.
pub const SAMPLE_COUNT: u32 = 4;

/// Offscreen render target for one view: multisampled colour + depth, resolved
/// into a single-sample texture that the UI can display or that can be read back.
#[derive(Debug)]
pub struct ViewTarget {
    size: (u32, u32),
    msaa_view: TextureView,
    depth_view: TextureView,
    resolved: Texture,
    resolved_view: TextureView,
}

impl ViewTarget {
    pub fn new(device: &Device, width: u32, height: u32) -> Self {
        let size = (width.max(1), height.max(1));
        let extent = Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        let make = |label, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let msaa = make(
            "view msaa",
            COLOR_FORMAT,
            SAMPLE_COUNT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let depth = make(
            "view depth",
            DEPTH_FORMAT,
            SAMPLE_COUNT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        let resolved = make(
            "view resolved",
            COLOR_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        Self {
            size,
            msaa_view: msaa.create_view(&Default::default()),
            depth_view: depth.create_view(&Default::default()),
            resolved_view: resolved.create_view(&Default::default()),
            resolved,
        }
    }

    /// Recreate the textures if the size changed. Returns `true` when it did,
    /// which means any texture view handed to the UI must be re-registered.
    pub fn resize(&mut self, device: &Device, width: u32, height: u32) -> bool {
        if self.size == (width.max(1), height.max(1)) {
            return false;
        }
        *self = Self::new(device, width, height);
        true
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn aspect(&self) -> f32 {
        self.size.0 as f32 / self.size.1 as f32
    }

    /// The resolved colour texture (display / read-back).
    pub fn texture(&self) -> &Texture {
        &self.resolved
    }

    pub fn view(&self) -> &TextureView {
        &self.resolved_view
    }

    /// Begin a render pass that clears colour and depth and resolves on store.
    pub fn begin_pass<'e>(
        &self,
        encoder: &'e mut wgpu::CommandEncoder,
        label: &str,
        clear: crate::Rgba,
    ) -> wgpu::RenderPass<'e> {
        let [r, g, b, a] = clear.map(f64::from);
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.msaa_view,
                depth_slice: None,
                resolve_target: Some(&self.resolved_view),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    /// Copy the resolved colour texture to the CPU (blocking). Returns
    /// tightly packed sRGB-encoded RGBA8 rows, top row first.
    ///
    /// Intended for tests and screenshots, not per-frame use.
    pub fn read_pixels(&self, device: &Device, queue: &wgpu::Queue) -> Vec<[u8; 4]> {
        let (w, h) = self.size;
        let unpadded = w * 4;
        let padded = unpadded.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("view read-back"),
            size: u64::from(padded) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            self.resolved.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(h),
                },
            },
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |r| r.expect("map read-back buffer"));
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("wait for read-back");
        let data = slice.get_mapped_range().expect("mapped read-back range");
        let mut out = Vec::with_capacity((w * h) as usize);
        for row in data.chunks_exact(padded as usize) {
            out.extend(
                row[..unpadded as usize]
                    .chunks_exact(4)
                    .map(|p| [p[0], p[1], p[2], p[3]]),
            );
        }
        out
    }
}
