use bytemuck::{Pod, Zeroable};
use oxy_math::{Aabb3, Mat4, Vec3};
use oxy_mesh::TriMesh;
use wgpu::util::DeviceExt;

use crate::{OrbitCamera, Rgba, ViewTarget, target};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    light_dir: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ModelUniform {
    model: [[f32; 4]; 4],
    color: [f32; 4],
    back: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MeshVertex {
    position: [f32; 3],
    normal: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    position: [f32; 3],
    color: [f32; 4],
}

/// Identifies a mesh added to a [`Viewport3d`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MeshHandle(u64);

#[derive(Debug)]
struct GpuMesh {
    handle: MeshHandle,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    bounds: Aabb3,
    model: Mat4,
    color: Rgba,
    visible: bool,
    edges: Option<wgpu::Buffer>,
    back: Option<Rgba>,
}

/// The 3D viewport renderer: lit meshes over a ground grid.
#[derive(Debug)]
pub struct Viewport3d {
    mesh_pipeline: wgpu::RenderPipeline,
    wire_pipeline: wgpu::RenderPipeline,
    depth_pipeline: wgpu::RenderPipeline,
    /// Overlay triangle edges on meshes with wire indices.
    pub wireframe: bool,
    line_pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    model_layout: wgpu::BindGroupLayout,
    grid: wgpu::Buffer,
    grid_vertex_count: u32,
    meshes: Vec<GpuMesh>,
    next_handle: u64,
    /// Background colour (linear RGBA).
    pub clear_color: Rgba,
    /// Draw the ground grid.
    pub show_grid: bool,
}

impl Viewport3d {
    pub fn new(device: &wgpu::Device) -> Self {
        let uniform_layout = |label, visibility| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            })
        };
        let globals_layout = uniform_layout("globals layout", wgpu::ShaderStages::VERTEX_FRAGMENT);
        let model_layout = uniform_layout("model layout", wgpu::ShaderStages::VERTEX_FRAGMENT);

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport globals"),
            size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            }],
        });

        let mesh_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/mesh.wgsl"));
        let line_shader = device.create_shader_module(wgpu::include_wgsl!("shaders/lines.wgsl"));

        let mesh_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mesh pipeline layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&model_layout)],
            immediate_size: 0,
        });
        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("line pipeline layout"),
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });

        let mesh_pass = |label, topology, depth_write, fragment| {
            make_pipeline(
                device,
                label,
                &mesh_layout,
                &mesh_shader,
                &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
                size_of::<MeshVertex>() as u64,
                topology,
                depth_write,
                fragment,
            )
        };
        let mesh_pipeline = mesh_pass(
            "mesh",
            wgpu::PrimitiveTopology::TriangleList,
            true,
            "fs_main",
        );
        let depth_pipeline = mesh_pass(
            "avatar depth",
            wgpu::PrimitiveTopology::TriangleList,
            true,
            "fs_depth",
        );
        let wire_pipeline = mesh_pass("wire", wgpu::PrimitiveTopology::LineList, false, "fs_wire");
        let line_pipeline = make_pipeline(
            device,
            "line pipeline",
            &line_layout,
            &line_shader,
            &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
            size_of::<LineVertex>() as u64,
            wgpu::PrimitiveTopology::LineList,
            false,
            "fs_main",
        );

        let grid_vertices = ground_grid(5.0, 0.1);
        let grid = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ground grid"),
            contents: bytemuck::cast_slice(&grid_vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });

        Self {
            mesh_pipeline,
            wire_pipeline,
            depth_pipeline,
            wireframe: false,
            line_pipeline,
            globals,
            globals_bind_group,
            model_layout,
            grid,
            grid_vertex_count: grid_vertices.len() as u32,
            meshes: Vec::new(),
            next_handle: 0,
            clear_color: [0.045, 0.05, 0.06, 1.0],
            show_grid: true,
        }
    }

    /// Upload a mesh. `color` is linear RGBA.
    pub fn add_mesh(&mut self, device: &wgpu::Device, mesh: &TriMesh, color: Rgba) -> MeshHandle {
        let vertices: Vec<MeshVertex> = mesh
            .positions
            .iter()
            .zip(&mesh.normals)
            .map(|(p, n)| MeshVertex {
                position: p.to_array(),
                normal: n.to_array(),
            })
            .collect();
        let indices: &[u32] = bytemuck::cast_slice(&mesh.triangles);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh indices"),
            contents: bytemuck::cast_slice(indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let model = Mat4::IDENTITY;
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh model"),
            contents: bytemuck::bytes_of(&ModelUniform {
                model: model.to_cols_array_2d(),
                color,
                back: color,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mesh model"),
            layout: &self.model_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let handle = MeshHandle(self.next_handle);
        self.next_handle += 1;
        self.meshes.push(GpuMesh {
            handle,
            vertices: vertex_buffer,
            indices: index_buffer,
            index_count: indices.len() as u32,
            uniform,
            bind_group,
            bounds: mesh.bounds(),
            model,
            color,
            visible: true,
            edges: None,
            back: None,
        });
        handle
    }

    /// Upload cloth with a portable line-list overlay sharing its live vertex buffer.
    pub fn add_cloth(&mut self, device: &wgpu::Device, mesh: &TriMesh, color: Rgba) -> MeshHandle {
        let handle = self.add_mesh(device, mesh, color);
        let edges: Vec<u32> = mesh
            .triangles
            .iter()
            .flat_map(|&[a, b, c]| [a, b, b, c, c, a])
            .collect();
        self.meshes.last_mut().expect("just added").edges = Some(device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("cloth edges"),
                contents: bytemuck::cast_slice(&edges),
                usage: wgpu::BufferUsages::INDEX,
            },
        ));
        handle
    }

    /// Set independent display colours without altering the mesh transform.
    pub fn set_face_colors(&mut self, handle: MeshHandle, front: Rgba, back: Option<Rgba>) {
        if let Some(m) = self.meshes.iter_mut().find(|m| m.handle == handle) {
            m.color = front;
            m.back = back;
        }
    }

    /// Replace a mesh's vertex positions and normals (same vertex count as
    /// when it was added), e.g. a simulated garment each frame. Returns
    /// `false` if the handle is unknown or the count differs.
    pub fn update_vertices(
        &mut self,
        queue: &wgpu::Queue,
        handle: MeshHandle,
        positions: &[Vec3],
        normals: &[Vec3],
    ) -> bool {
        let Some(m) = self.meshes.iter_mut().find(|m| m.handle == handle) else {
            return false;
        };
        let count = (m.vertices.size() as usize) / size_of::<MeshVertex>();
        if positions.len() != count || normals.len() != count {
            return false;
        }
        let vertices: Vec<MeshVertex> = positions
            .iter()
            .zip(normals)
            .map(|(p, n)| MeshVertex {
                position: p.to_array(),
                normal: n.to_array(),
            })
            .collect();
        queue.write_buffer(&m.vertices, 0, bytemuck::cast_slice(&vertices));
        m.bounds = Aabb3::from_points(positions.iter().copied());
        true
    }

    pub fn remove_mesh(&mut self, handle: MeshHandle) {
        self.meshes.retain(|m| m.handle != handle);
    }

    pub fn clear_meshes(&mut self) {
        self.meshes.clear();
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }

    pub fn set_visible(&mut self, handle: MeshHandle, visible: bool) {
        if let Some(m) = self.meshes.iter_mut().find(|m| m.handle == handle) {
            m.visible = visible;
        }
    }

    /// Set a mesh's model transform (rotation, translation, uniform scale only)
    /// and colour; takes effect on the next [`render`](Self::render).
    pub fn set_transform_and_color(&mut self, handle: MeshHandle, model: Mat4, color: Rgba) {
        if let Some(m) = self.meshes.iter_mut().find(|m| m.handle == handle) {
            m.model = model;
            m.color = color;
        }
    }

    /// World-space bounds of all visible meshes.
    pub fn bounds(&self) -> Aabb3 {
        self.meshes
            .iter()
            .filter(|m| m.visible)
            .fold(Aabb3::EMPTY, |acc, m| {
                let b = m.bounds;
                let corners = (0..8).map(|i| {
                    let pick = |bit: u32, lo: f32, hi: f32| if i & bit == 0 { lo } else { hi };
                    m.model.transform_point3(Vec3::new(
                        pick(1, b.min.x, b.max.x),
                        pick(2, b.min.y, b.max.y),
                        pick(4, b.min.z, b.max.z),
                    ))
                });
                corners.fold(acc, Aabb3::including)
            })
    }

    /// Record the viewport into `encoder`, rendering into `target`.
    pub fn render(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &ViewTarget,
        camera: &OrbitCamera,
    ) {
        let eye = camera.eye();
        // Key light from the upper front-right of the camera.
        let view = camera.view();
        let (right, up) = (view.row(0).truncate(), view.row(1).truncate());
        let light = ((eye - camera.target).normalize() + right * 0.6 + up * 0.9).normalize();
        let globals = Globals {
            view_proj: camera.view_projection(target.aspect()).to_cols_array_2d(),
            eye: eye.extend(1.0).to_array(),
            light_dir: light.extend(0.0).to_array(),
        };
        queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        for m in &self.meshes {
            let u = ModelUniform {
                model: m.model.to_cols_array_2d(),
                color: m.color,
                back: m.back.unwrap_or(m.color),
            };
            queue.write_buffer(&m.uniform, 0, bytemuck::bytes_of(&u));
        }

        let mut pass = target.begin_pass(encoder, "viewport 3d", self.clear_color);
        pass.set_bind_group(0, &self.globals_bind_group, &[]);
        // Draw opaque cloth before the translucent body. A depth-only pass
        // prevents overlapping avatar triangles from accumulating opacity.
        for transparent in [false, true] {
            for m in self
                .meshes
                .iter()
                .filter(|m| m.visible && m.color[3] > 0.0 && (m.color[3] < 1.0) == transparent)
            {
                pass.set_bind_group(1, &m.bind_group, &[]);
                pass.set_vertex_buffer(0, m.vertices.slice(..));
                pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                if transparent {
                    pass.set_pipeline(&self.depth_pipeline);
                    pass.draw_indexed(0..m.index_count, 0, 0..1);
                }
                pass.set_pipeline(&self.mesh_pipeline);
                pass.draw_indexed(0..m.index_count, 0, 0..1);
                if self.wireframe
                    && let Some(edges) = &m.edges
                {
                    pass.set_pipeline(&self.wire_pipeline);
                    pass.set_index_buffer(edges.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..m.index_count * 2, 0, 0..1);
                }
            }
            if self.show_grid && !transparent {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, self.grid.slice(..));
                pass.draw(0..self.grid_vertex_count, 0..1);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn make_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    attributes: &[wgpu::VertexAttribute],
    stride: u64,
    topology: wgpu::PrimitiveTopology,
    depth_write: bool,
    fragment: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(if fragment == "fs_wire" {
                "vs_wire"
            } else {
                "vs_main"
            }),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: stride,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology,
            // Garments are open surfaces: draw both sides.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: target::DEPTH_FORMAT,
            depth_write_enabled: Some(depth_write),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: target::SAMPLE_COUNT,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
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
}

/// Grid lines on the y = 0 plane within `±half_extent` metres, with major
/// lines every metre and the X (red) and Z (blue) axes highlighted.
fn ground_grid(half_extent: f32, spacing: f32) -> Vec<LineVertex> {
    let n = (half_extent / spacing).round() as i32;
    let mut v = Vec::with_capacity((n as usize * 2 + 1) * 4);
    let minor = [0.30, 0.32, 0.35, 0.25];
    let major = [0.45, 0.48, 0.52, 0.55];
    for i in -n..=n {
        let c = i as f32 * spacing;
        let is_major = i % 10 == 0;
        let (cx, cz) = match (i, is_major) {
            (0, _) => ([0.25, 0.35, 0.85, 0.9], [0.85, 0.25, 0.25, 0.9]),
            (_, true) => (major, major),
            _ => (minor, minor),
        };
        // Line parallel to Z at x = c (the Z axis when c = 0).
        v.push(LineVertex {
            position: [c, 0.0, -half_extent],
            color: cx,
        });
        v.push(LineVertex {
            position: [c, 0.0, half_extent],
            color: cx,
        });
        // Line parallel to X at z = c (the X axis when c = 0).
        v.push(LineVertex {
            position: [-half_extent, 0.0, c],
            color: cz,
        });
        v.push(LineVertex {
            position: [half_extent, 0.0, c],
            color: cz,
        });
    }
    v
}
