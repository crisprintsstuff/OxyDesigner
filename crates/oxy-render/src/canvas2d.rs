use bytemuck::{Pod, Zeroable};
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, LineJoin, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers, math::point, path::Path,
};
use oxy_math::DVec2;
use wgpu::util::DeviceExt;

use crate::{Camera2d, Rgba, ViewTarget, target};

/// A closed outline drawn on the canvas. Coordinates in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape2d {
    pub outline: Vec<DVec2>,
    /// Fill colour (linear RGBA); alpha 0 disables the fill.
    pub fill: Rgba,
    /// Outline colour (linear RGBA); alpha 0 disables the outline.
    pub stroke: Rgba,
    /// Outline width in physical pixels (constant on screen at any zoom).
    pub stroke_px: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
struct ShapeVertex {
    position: [f32; 2],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GridUniform {
    center: [f32; 2],
    view_size: [f32; 2],
    pixels_per_metre: f32,
    minor: f32,
    _pad: [f32; 2],
    background: [f32; 4],
    minor_color: [f32; 4],
    major_color: [f32; 4],
}

/// The 2D pattern canvas renderer.
#[derive(Debug)]
pub struct Canvas2d {
    grid_pipeline: wgpu::RenderPipeline,
    grid_uniform: wgpu::Buffer,
    grid_bind_group: wgpu::BindGroup,
    shape_pipeline: wgpu::RenderPipeline,
    view_uniform: wgpu::Buffer,
    view_bind_group: wgpu::BindGroup,
    shapes: Vec<Shape2d>,
    /// Zoom the current geometry was tessellated for; `None` = stale.
    tessellated_for: Option<f64>,
    vertices: Option<wgpu::Buffer>,
    indices: Option<wgpu::Buffer>,
    index_count: u32,
    pub background: Rgba,
    /// Minor and major grid line colours (linear RGBA).
    pub grid_minor: Rgba,
    pub grid_major: Rgba,
}

impl Canvas2d {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("canvas uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let make_uniform = |label, size| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            });
            (buffer, bg)
        };
        let (grid_uniform, grid_bind_group) =
            make_uniform("canvas grid", size_of::<GridUniform>() as u64);
        let (view_uniform, view_bind_group) = make_uniform("canvas view", 64);

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("canvas pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let grid_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/grid2d.wgsl"));
        let shape_shader =
            device.create_shader_module(wgpu::include_wgsl!("shaders/shapes2d.wgsl"));
        let attrs = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4];
        let shape_buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<ShapeVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &attrs,
        })];
        let pipeline = |label,
                        shader: &wgpu::ShaderModule,
                        buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                // The view target always has depth; 2D drawing ignores it.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: target::DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: target::SAMPLE_COUNT,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target::COLOR_FORMAT,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let grid_pipeline = pipeline("canvas grid", &grid_shader, &[]);
        let shape_pipeline = pipeline("canvas shapes", &shape_shader, &shape_buffers);

        Self {
            grid_pipeline,
            grid_uniform,
            grid_bind_group,
            shape_pipeline,
            view_uniform,
            view_bind_group,
            shapes: Vec::new(),
            tessellated_for: None,
            vertices: None,
            indices: None,
            index_count: 0,
            background: [0.075, 0.08, 0.09, 1.0],
            grid_minor: [0.13, 0.14, 0.16, 1.0],
            grid_major: [0.20, 0.21, 0.24, 1.0],
        }
    }

    /// Replace all shapes.
    pub fn set_shapes(&mut self, shapes: Vec<Shape2d>) {
        self.shapes = shapes;
        self.tessellated_for = None;
    }

    pub fn shapes(&self) -> &[Shape2d] {
        &self.shapes
    }

    /// Record the canvas into `encoder`, rendering into `target`.
    pub fn render(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &ViewTarget,
        camera: &Camera2d,
    ) {
        let (w, h) = target.size();
        let view_size = DVec2::new(f64::from(w), f64::from(h));
        if self.tessellated_for != Some(camera.pixels_per_metre) {
            self.upload_geometry(device, camera.pixels_per_metre);
        }
        let grid = GridUniform {
            center: camera.center.as_vec2().to_array(),
            view_size: view_size.as_vec2().to_array(),
            pixels_per_metre: camera.pixels_per_metre as f32,
            minor: grid_spacing(camera.pixels_per_metre, 10.0) as f32,
            _pad: [0.0; 2],
            background: self.background,
            minor_color: self.grid_minor,
            major_color: self.grid_major,
        };
        queue.write_buffer(&self.grid_uniform, 0, bytemuck::bytes_of(&grid));
        let clip = camera.clip_from_world(view_size);
        queue.write_buffer(
            &self.view_uniform,
            0,
            bytemuck::cast_slice(&clip.to_cols_array()),
        );

        let mut pass = target.begin_pass(encoder, "canvas 2d", self.background);
        pass.set_pipeline(&self.grid_pipeline);
        pass.set_bind_group(0, &self.grid_bind_group, &[]);
        pass.draw(0..3, 0..1);
        if let (Some(vb), Some(ib)) = (&self.vertices, &self.indices) {
            pass.set_pipeline(&self.shape_pipeline);
            pass.set_bind_group(0, &self.view_bind_group, &[]);
            pass.set_vertex_buffer(0, vb.slice(..));
            pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..self.index_count, 0, 0..1);
        }
    }

    fn upload_geometry(&mut self, device: &wgpu::Device, pixels_per_metre: f64) {
        let geo = tessellate(&self.shapes, pixels_per_metre);
        self.tessellated_for = Some(pixels_per_metre);
        self.index_count = geo.indices.len() as u32;
        if geo.indices.is_empty() {
            self.vertices = None;
            self.indices = None;
            return;
        }
        self.vertices = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("canvas shape vertices"),
                contents: bytemuck::cast_slice(&geo.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
        );
        self.indices = Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("canvas shape indices"),
                contents: bytemuck::cast_slice(&geo.indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        );
    }
}

/// Smallest power-of-ten spacing (metres) whose lines are at least
/// `min_px` pixels apart at the given zoom.
pub(crate) fn grid_spacing(pixels_per_metre: f64, min_px: f64) -> f64 {
    let raw = min_px / pixels_per_metre;
    10f64.powf(raw.log10().ceil())
}

/// Fill then stroke every shape, in order, into one vertex/index buffer.
fn tessellate(shapes: &[Shape2d], pixels_per_metre: f64) -> VertexBuffers<ShapeVertex, u32> {
    let mut geo: VertexBuffers<ShapeVertex, u32> = VertexBuffers::new();
    let mut fill = FillTessellator::new();
    let mut stroke = StrokeTessellator::new();
    // Tessellation tolerance: a quarter pixel, in metres.
    let tolerance = (0.25 / pixels_per_metre) as f32;
    for shape in shapes.iter().filter(|s| s.outline.len() >= 3) {
        let mut b = Path::builder();
        b.begin(point(shape.outline[0].x as f32, shape.outline[0].y as f32));
        for p in &shape.outline[1..] {
            b.line_to(point(p.x as f32, p.y as f32));
        }
        b.end(true);
        let path = b.build();
        if shape.fill[3] > 0.0 {
            let color = shape.fill;
            // Errors here mean degenerate input; skip the fill rather than abort.
            let _ = fill.tessellate_path(
                &path,
                &FillOptions::tolerance(tolerance),
                &mut BuffersBuilder::new(&mut geo, |v: FillVertex<'_>| ShapeVertex {
                    position: v.position().to_array(),
                    color,
                }),
            );
        }
        if shape.stroke[3] > 0.0 && shape.stroke_px > 0.0 {
            let color = shape.stroke;
            let width = (f64::from(shape.stroke_px) / pixels_per_metre) as f32;
            let _ = stroke.tessellate_path(
                &path,
                &StrokeOptions::tolerance(tolerance)
                    .with_line_width(width)
                    .with_line_join(LineJoin::Round),
                &mut BuffersBuilder::new(&mut geo, |v: StrokeVertex<'_, '_>| ShapeVertex {
                    position: v.position().to_array(),
                    color,
                }),
            );
        }
    }
    geo
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(fill: bool, stroke: bool) -> Shape2d {
        Shape2d {
            outline: vec![DVec2::ZERO, DVec2::X, DVec2::ONE, DVec2::Y],
            fill: [1.0, 0.0, 0.0, if fill { 1.0 } else { 0.0 }],
            stroke: [1.0, 1.0, 1.0, if stroke { 1.0 } else { 0.0 }],
            stroke_px: 2.0,
        }
    }

    #[test]
    fn fill_of_square_covers_unit_area() {
        let geo = tessellate(&[square(true, false)], 1000.0);
        let area: f32 = geo
            .indices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| geo.vertices[i as usize].position);
                ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])).abs() * 0.5
            })
            .sum();
        assert!((area - 1.0).abs() < 1e-5, "{area}");
    }

    #[test]
    fn stroke_width_follows_zoom() {
        let extent = |ppm| {
            let geo = tessellate(&[square(false, true)], ppm);
            geo.vertices
                .iter()
                .map(|v| v.position[0])
                .fold(f32::MIN, f32::max)
        };
        // 2 px wide at 1000 px/m → 1 mm half-width overhang; at 100 px/m → 10 mm.
        assert!((extent(1000.0) - 1.001).abs() < 1e-4);
        assert!((extent(100.0) - 1.01).abs() < 1e-4);
    }

    #[test]
    fn degenerate_shapes_are_skipped() {
        let mut s = square(true, true);
        s.outline.truncate(2);
        assert!(tessellate(&[s], 1000.0).indices.is_empty());
    }

    #[test]
    fn grid_spacing_is_power_of_ten_and_wide_enough() {
        for ppm in [20.0, 350.0, 1000.0, 4321.0, 100_000.0] {
            let s = grid_spacing(ppm, 10.0);
            assert!(
                s * ppm >= 10.0 - 1e-9 && s * ppm < 100.0 + 1e-9,
                "{ppm} -> {s}"
            );
            assert!((s.log10() - s.log10().round()).abs() < 1e-9);
        }
    }
}
