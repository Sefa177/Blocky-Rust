pub mod texture;

use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{IVec3, Mat4, Vec3};
use wgpu::util::DeviceExt;
use winit::dpi::PhysicalSize;
use winit::window::Window;

use crate::world::block::{BlockType, Face};
use crate::world::chunk::{ChunkMeshData, ChunkVertex, ATLAS_GRID};

use texture::{generate_texture_atlas, ATLAS_SIZE};

const SKY_COLOR: [f64; 4] = [0.53, 0.78, 0.96, 1.0];

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct CameraUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    fog_color: [f32; 4],
    fog_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct LineVertex {
    position: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct HudVertex {
    pos: [f32; 2],
    color: [f32; 4],
    uv: [f32; 2],
}

struct ChunkBuffers {
    opaque_vb: Option<wgpu::Buffer>,
    opaque_ib: Option<wgpu::Buffer>,
    opaque_count: u32,
    water_vb: Option<wgpu::Buffer>,
    water_ib: Option<wgpu::Buffer>,
    water_count: u32,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    texture_bind_group: wgpu::BindGroup,
    opaque_pipeline: wgpu::RenderPipeline,
    water_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    hud_pipeline: wgpu::RenderPipeline,
    chunk_meshes: HashMap<(i32, i32), ChunkBuffers>,
}

impl Renderer {
    pub async fn new(window: Arc<Window>) -> Result<Self, String> {
        let size = window.inner_size();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let surface = instance
            .create_surface(window)
            .map_err(|e| format!("Failed to create surface: {e}"))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| "No suitable GPU adapter found".to_string())?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("Blocky-Rust Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default(),
                    memory_hints: wgpu::MemoryHints::default(),
                },
                None,
            )
            .await
            .map_err(|e| format!("Failed to request GPU device: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, &config);

        // Camera uniform
        let camera_uniform = CameraUniform {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            camera_pos: [0.0; 4],
            fog_color: [
                SKY_COLOR[0] as f32,
                SKY_COLOR[1] as f32,
                SKY_COLOR[2] as f32,
                1.0,
            ],
            fog_params: [48.0, 96.0, 0.0, 0.0],
        };
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Camera Buffer"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let camera_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Camera BGL"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Camera Bind Group"),
            layout: &camera_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });

        // Procedural Texture Atlas
        let atlas_bytes = generate_texture_atlas();
        let tex_size = wgpu::Extent3d {
            width: ATLAS_SIZE as u32,
            height: ATLAS_SIZE as u32,
            depth_or_array_layers: 1,
        };
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Block Atlas"),
            size: tex_size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas_bytes,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(4 * ATLAS_SIZE as u32),
                rows_per_image: Some(ATLAS_SIZE as u32),
            },
            tex_size,
        );
        let atlas_view = atlas_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        let texture_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Texture BGL"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let texture_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Texture Bind Group"),
            layout: &texture_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Voxel Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Voxel Pipeline Layout"),
            bind_group_layouts: &[&camera_bgl, &texture_bgl],
            push_constant_ranges: &[],
        });

        let opaque_pipeline = create_chunk_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
            true,
            Some(wgpu::Face::Back),
            "Opaque Pipeline",
        );

        let water_pipeline = create_chunk_pipeline(
            &device,
            &pipeline_layout,
            &shader,
            config.format,
            false,
            None,
            "Water Pipeline",
        );

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Line Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_line"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_line"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("HUD Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud"),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<HudVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2,
                        1 => Float32x4,
                        2 => Float32x2,
                    ],
                }],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        Ok(Self {
            surface,
            device,
            queue,
            config,
            depth_view,
            camera_buffer,
            camera_bind_group,
            texture_bind_group,
            opaque_pipeline,
            water_pipeline,
            line_pipeline,
            hud_pipeline,
            chunk_meshes: HashMap::new(),
        })
    }

    pub fn aspect(&self) -> f32 {
        self.config.width.max(1) as f32 / self.config.height.max(1) as f32
    }

    pub fn resize(&mut self, new_size: PhysicalSize<u32>) {
        if new_size.width > 0 && new_size.height > 0 {
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = create_depth_view(&self.device, &self.config);
        }
    }

    pub fn upload_chunk_mesh(&mut self, key: (i32, i32), data: &ChunkMeshData) {
        let (opaque_vb, opaque_ib, opaque_count) = if data.opaque_indices.is_empty() {
            (None, None, 0)
        } else {
            let vb = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Chunk Opaque VB"),
                    contents: bytemuck::cast_slice(&data.opaque_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ib = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Chunk Opaque IB"),
                    contents: bytemuck::cast_slice(&data.opaque_indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
            (Some(vb), Some(ib), data.opaque_indices.len() as u32)
        };

        let (water_vb, water_ib, water_count) = if data.water_indices.is_empty() {
            (None, None, 0)
        } else {
            let vb = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Chunk Water VB"),
                    contents: bytemuck::cast_slice(&data.water_vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ib = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Chunk Water IB"),
                    contents: bytemuck::cast_slice(&data.water_indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
            (Some(vb), Some(ib), data.water_indices.len() as u32)
        };

        self.chunk_meshes.insert(
            key,
            ChunkBuffers {
                opaque_vb,
                opaque_ib,
                opaque_count,
                water_vb,
                water_ib,
                water_count,
            },
        );
    }

    pub fn remove_chunk_mesh(&mut self, key: (i32, i32)) {
        self.chunk_meshes.remove(&key);
    }

    pub fn render(
        &mut self,
        view_matrix: Mat4,
        camera_pos: Vec3,
        render_distance: i32,
        target_block: Option<IVec3>,
        selected_slot: usize,
    ) -> Result<(), wgpu::SurfaceError> {
        let proj = Mat4::perspective_rh(70.0f32.to_radians(), self.aspect(), 0.1, 256.0);
        let view_proj = proj * view_matrix;

        let fog_end = (render_distance as f32 * 16.0).max(32.0);
        let fog_start = fog_end * 0.55;

        let cam_uniform = CameraUniform {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            fog_color: [
                SKY_COLOR[0] as f32,
                SKY_COLOR[1] as f32,
                SKY_COLOR[2] as f32,
                1.0,
            ],
            fog_params: [fog_start, fog_end, 0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&cam_uniform));

        let output = self.surface.get_current_texture()?;
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let line_vb = target_block.map(|pos| {
            let verts = build_highlight_wireframe(pos);
            self.device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Highlight VB"),
                    contents: bytemuck::cast_slice(&verts),
                    usage: wgpu::BufferUsages::VERTEX,
                })
        });

        let hud_verts = build_hud_vertices(self.aspect(), selected_slot);
        let hud_vb = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("HUD VB"),
                contents: bytemuck::cast_slice(&hud_verts),
                usage: wgpu::BufferUsages::VERTEX,
            });

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Render Encoder"),
            });

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("World Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: SKY_COLOR[0],
                            g: SKY_COLOR[1],
                            b: SKY_COLOR[2],
                            a: SKY_COLOR[3],
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_bind_group(1, &self.texture_bind_group, &[]);

            // 1. Opaque chunks
            pass.set_pipeline(&self.opaque_pipeline);
            for mesh in self.chunk_meshes.values() {
                if let (Some(vb), Some(ib)) = (&mesh.opaque_vb, &mesh.opaque_ib) {
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mesh.opaque_count, 0, 0..1);
                }
            }

            // 2. Translucent water
            pass.set_pipeline(&self.water_pipeline);
            for mesh in self.chunk_meshes.values() {
                if let (Some(vb), Some(ib)) = (&mesh.water_vb, &mesh.water_ib) {
                    pass.set_vertex_buffer(0, vb.slice(..));
                    pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..mesh.water_count, 0, 0..1);
                }
            }

            // 3. Targeted block highlight
            if let Some(ref vb) = line_vb {
                pass.set_pipeline(&self.line_pipeline);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.draw(0..24, 0..1);
            }
        }

        // 4. 2D HUD Pass
        {
            let mut hud_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("HUD Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            hud_pass.set_pipeline(&self.hud_pipeline);
            hud_pass.set_bind_group(0, &self.camera_bind_group, &[]);
            hud_pass.set_bind_group(1, &self.texture_bind_group, &[]);
            hud_pass.set_vertex_buffer(0, hud_vb.slice(..));
            hud_pass.draw(0..hud_verts.len() as u32, 0..1);
        }

        self.queue.submit(std::iter::once(encoder.finish()));
        output.present();
        Ok(())
    }
}

fn create_depth_view(
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Depth Texture"),
        size: wgpu::Extent3d {
            width: config.width.max(1),
            height: config.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_chunk_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_write: bool,
    cull_mode: Option<wgpu::Face>,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            buffers: &[ChunkVertex::desc()],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: depth_write,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn build_highlight_wireframe(pos: IVec3) -> [LineVertex; 24] {
    let e = 0.004;
    let x0 = pos.x as f32 - e;
    let y0 = pos.y as f32 - e;
    let z0 = pos.z as f32 - e;
    let x1 = pos.x as f32 + 1.0 + e;
    let y1 = pos.y as f32 + 1.0 + e;
    let z1 = pos.z as f32 + 1.0 + e;

    let p = |x, y, z| LineVertex {
        position: [x, y, z],
    };
    [
        // Bottom square
        p(x0, y0, z0),
        p(x1, y0, z0),
        p(x1, y0, z0),
        p(x1, y0, z1),
        p(x1, y0, z1),
        p(x0, y0, z1),
        p(x0, y0, z1),
        p(x0, y0, z0),
        // Top square
        p(x0, y1, z0),
        p(x1, y1, z0),
        p(x1, y1, z0),
        p(x1, y1, z1),
        p(x1, y1, z1),
        p(x0, y1, z1),
        p(x0, y1, z1),
        p(x0, y1, z0),
        // Vertical edges
        p(x0, y0, z0),
        p(x0, y1, z0),
        p(x1, y0, z0),
        p(x1, y1, z0),
        p(x1, y0, z1),
        p(x1, y1, z1),
        p(x0, y0, z1),
        p(x0, y1, z1),
    ]
}

fn push_hud_quad(
    verts: &mut Vec<HudVertex>,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    color: [f32; 4],
    uv_rect: Option<[f32; 4]>,
) {
    let (u0, v0, u1, v1) = match uv_rect {
        Some([a, b, c, d]) => (a, b, c, d),
        None => (-1.0, -1.0, -1.0, -1.0),
    };
    let v = |x, y, u, vv| HudVertex {
        pos: [x, y],
        color,
        uv: [u, vv],
    };
    verts.extend_from_slice(&[
        v(x0, y0, u0, v1),
        v(x1, y0, u1, v1),
        v(x1, y1, u1, v0),
        v(x0, y0, u0, v1),
        v(x1, y1, u1, v0),
        v(x0, y1, u0, v0),
    ]);
}

fn build_hud_vertices(aspect: f32, selected_slot: usize) -> Vec<HudVertex> {
    let mut verts = Vec::with_capacity(256);

    // Crosshair
    let cw = 0.004 / aspect;
    let ch = 0.024;
    let hw = 0.024 / aspect;
    let hh = 0.004;
    let white = [1.0, 1.0, 1.0, 0.85];
    push_hud_quad(&mut verts, -cw, -ch, cw, ch, white, None);
    push_hud_quad(&mut verts, -hw, -hh, hw, hh, white, None);

    // 9-slot Hotbar at bottom center
    let slots = BlockType::HOTBAR.len();
    let slot_h = 0.09;
    let slot_w = slot_h / aspect;
    let gap = 0.012 / aspect;
    let total_w = slots as f32 * slot_w + (slots as f32 - 1.0) * gap;
    let start_x = -total_w * 0.5;
    let base_y = -0.92;

    for (i, &block) in BlockType::HOTBAR.iter().enumerate() {
        let sx = start_x + i as f32 * (slot_w + gap);
        let is_selected = i == selected_slot % slots;

        if is_selected {
            let pad = 0.008;
            push_hud_quad(
                &mut verts,
                sx - pad / aspect,
                base_y - pad,
                sx + slot_w + pad / aspect,
                base_y + slot_h + pad,
                [1.0, 1.0, 1.0, 0.95],
                None,
            );
        }

        push_hud_quad(
            &mut verts,
            sx,
            base_y,
            sx + slot_w,
            base_y + slot_h,
            [0.12, 0.12, 0.14, 0.78],
            None,
        );

        let tile = block.texture_tile(Face::North);
        let col = (tile % 4) as f32;
        let row = (tile / 4) as f32;
        let pad = 0.002;
        let u0 = col / ATLAS_GRID + pad;
        let u1 = (col + 1.0) / ATLAS_GRID - pad;
        let v0 = row / ATLAS_GRID + pad;
        let v1 = (row + 1.0) / ATLAS_GRID - pad;

        let inset_x = slot_w * 0.16;
        let inset_y = slot_h * 0.16;
        push_hud_quad(
            &mut verts,
            sx + inset_x,
            base_y + inset_y,
            sx + slot_w - inset_x,
            base_y + slot_h - inset_y,
            [1.0, 1.0, 1.0, 1.0],
            Some([u0, v0, u1, v1]),
        );
    }

    verts
}
