//! GPU vertex/uniform structs, dynamic uniform pool, and wgpu pipeline builders for Live2D.

use avatar_core::live2d::Live2DVertex;
use bytemuck::{Pod, Zeroable};
use avatar_render_engine::{EngineContext, wgpu};

/// 16-byte GPU vertex matching `live2d.wgsl` (`@location(0)` pos, `@location(1)` uv).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuLive2DVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

impl From<Live2DVertex> for GpuLive2DVertex {
    fn from(v: Live2DVertex) -> Self {
        Self {
            position: v.position,
            uv: v.uv,
        }
    }
}

impl GpuLive2DVertex {
    const ATTRS: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// Frame-wide uniform (`@group(0) @binding(0)`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct FrameUniform {
    pub canvas_size: [f32; 2],
    pub viewport_size: [f32; 2],
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub time: f32,
    pub ambient_tint: [f32; 4],
    pub bg_params: [u32; 4],
}

/// Per-draw dynamic uniform (`@group(0) @binding(1)`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct DrawUniform {
    pub offset_and_clip: [f32; 4],
    pub fx0: [f32; 4],
    pub shadow_col: [f32; 4],
    pub multiply: [f32;4],
    pub screen: [f32;4],
    /// `[mode, use_clip, mask_layer, reserved]`
    pub flags: [u32; 4],
}

/// Single dynamic uniform buffer holding all per-draw uniforms for a frame with device alignment.
pub struct DrawUniformPool {
    stride: usize,
    staging: Vec<u8>,
    count: usize,
    buffer: wgpu::Buffer,
    capacity_slots: usize,
}

impl DrawUniformPool {
    pub fn new(ctx: &EngineContext<'_>, initial_slots: usize) -> Self {
        let align = ctx
            .device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(64) as usize;
        let raw_size = std::mem::size_of::<DrawUniform>();
        let stride = ((raw_size + align - 1) / align) * align;
        let cap = initial_slots.max(64);
        let buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("live2d_draw_uniform_pool"),
            size: (cap * stride) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            stride,
            staging: Vec::with_capacity(cap * stride),
            count: 0,
            buffer,
            capacity_slots: cap,
        }
    }

    pub fn clear(&mut self) {
        self.staging.clear();
        self.count = 0;
    }

    /// Appends one `DrawUniform` and returns its dynamic byte offset.
    pub fn push(&mut self, u: DrawUniform) -> u32 {
        let offset = self.count * self.stride;
        let bytes = bytemuck::bytes_of(&u);
        self.staging.extend_from_slice(bytes);
        let pad = self.stride - bytes.len();
        if pad > 0 {
            self.staging.resize(self.staging.len() + pad, 0);
        }
        self.count += 1;
        offset as u32
    }

    /// Uploads all queued draw uniforms in a single `queue.write_buffer`.
    /// Returns `true` if the backing GPU buffer was reallocated (bind groups must be rebuilt).
    pub fn upload(&mut self, ctx: &EngineContext<'_>) -> bool {
        let mut reallocated = false;
        if self.count > self.capacity_slots {
            let new_cap = self.count.next_power_of_two().max(self.capacity_slots * 2);
            self.buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("live2d_draw_uniform_pool"),
                size: (new_cap * self.stride) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_slots = new_cap;
            reallocated = true;
        }
        if !self.staging.is_empty() {
            ctx.queue.write_buffer(&self.buffer, 0, &self.staging);
        }
        reallocated
    }

    pub fn binding_resource(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding {
            buffer: &self.buffer,
            offset: 0,
            size: std::num::NonZeroU64::new(std::mem::size_of::<DrawUniform>() as u64),
        })
    }
}

pub struct Live2DPipelines {
    pub global_bgl: wgpu::BindGroupLayout,
    pub part_bgl: wgpu::BindGroupLayout,
    pub bg: wgpu::RenderPipeline,
    pub normal: wgpu::RenderPipeline,
    pub multiply: wgpu::RenderPipeline,
    pub shadow: wgpu::RenderPipeline,
    pub mask_aa: wgpu::RenderPipeline,
    pub mask_soft: wgpu::RenderPipeline,
    pub wireframe: wgpu::RenderPipeline,
}

impl Live2DPipelines {
    pub fn new(ctx: &EngineContext<'_>, target_format: wgpu::TextureFormat) -> Self {
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("live2d_wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("live2d.wgsl").into()),
            });

        let global_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("live2d_global_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: true,
                            min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<
                                DrawUniform,
                            >(
                            )
                                as u64),
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });

        let part_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("live2d_part_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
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

        let bg_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("live2d_bg_pipeline_layout"),
                bind_group_layouts: &[Some(&global_bgl)],
                immediate_size: 0,
            });

        let bg = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("live2d_bg_grid"),
                layout: Some(&bg_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_bg"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_bg"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("live2d_pipeline_layout"),
                bind_group_layouts: &[Some(&global_bgl), Some(&part_bgl)],
                immediate_size: 0,
            });

        let multiply_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            // Preserve destination alpha so multiply shadow/blush layers never paint
            // opaque dark fringes onto alpha=0 transparent desktop-pet pixels.
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };

        let normal = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_normal",
            "fs_normal",
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let multiply = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_multiply",
            "fs_normal",
            target_format,
            multiply_blend,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let shadow = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_shadow",
            "fs_shadow",
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let mask_aa = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_mask_aa",
            "fs_mask_aa",
            wgpu::TextureFormat::R8Unorm,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let mask_soft = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_mask_soft",
            "fs_mask_soft",
            wgpu::TextureFormat::R8Unorm,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::TriangleList,
        );
        let wireframe = create_pipeline(
            ctx,
            &layout,
            &shader,
            "live2d_wireframe",
            "fs_wire",
            target_format,
            wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING,
            wgpu::PrimitiveTopology::LineList,
        );

        Self {
            global_bgl,
            part_bgl,
            bg,
            normal,
            multiply,
            shadow,
            mask_aa,
            mask_soft,
            wireframe,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn create_pipeline(
    ctx: &EngineContext<'_>,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    label: &str,
    fs_entry: &str,
    format: wgpu::TextureFormat,
    blend: wgpu::BlendState,
    topology: wgpu::PrimitiveTopology,
) -> wgpu::RenderPipeline {
    ctx.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(GpuLive2DVertex::layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(fs_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        })
}
