//! Native `wgpu` 2-pass cel-shaded 16-bone 3D anime hand renderer integrated directly
//! into `Live2DRenderer` (zero render-pass breaks in the main Live2D painter's stack).
use avatar_asset::live2d::LoadedPartTexture;
use avatar_core::live2d::hand3d::{
    Hand3DAnimator, Hand3DMesh, Hand3DPalette, Hand3DPlacement, Hand3DSide, SkinnedHand3DVertex,
    build_anime_hand_mesh, evaluate_hand_3d,
};
use avatar_render_engine::{DynamicBuffer, EngineContext, UniformBuffer, wgpu};
use bytemuck::{Pod, Zeroable};

const HAND_TEX_SIZE: u32 = 384;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct GpuHand3DVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    axis_mat: [f32; 2],
}

impl GpuHand3DVertex {
    const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x3,
        2 => Float32x2
    ];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SurfaceUniform {
    rect: [f32; 4],
    z_range: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct StageUniform {
    rect: [f32; 4],
    skin_light: [f32; 4],
    skin_shadow: [f32; 4],
    ink_color: [f32; 4],
}

struct HandSideGpu {
    mesh: Hand3DMesh,
    animator: Hand3DAnimator,
    skinned: Vec<SkinnedHand3DVertex>,
    gpu_verts: Vec<GpuHand3DVertex>,
    vertex_buffer: DynamicBuffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
    surface_uniform: UniformBuffer<SurfaceUniform>,
    stage_uniform: UniformBuffer<StageUniform>,
    surface_bg: wgpu::BindGroup,
    stage_bg: wgpu::BindGroup,
    _surface_tex: wgpu::Texture,
    surface_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    active: bool,
}

pub(crate) struct Hand3DRenderer {
    surface_pipeline: wgpu::RenderPipeline,
    stage_pipeline: wgpu::RenderPipeline,
    sides: [HandSideGpu; 2],
    palette: Hand3DPalette,
    last_time: Option<f32>,
    target_is_srgb: bool,
}

impl Hand3DRenderer {
    pub fn new(
        ctx: &EngineContext<'_>,
        global_bgl: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
    ) -> Self {
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("live2d_hand3d_shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("hand3d.wgsl").into()),
            });

        let surface_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("hand3d_surface_bgl"),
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

        let stage_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("hand3d_stage_bgl"),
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
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });

        let surface_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("hand3d_surface_layout"),
                bind_group_layouts: &[Some(&surface_bgl)],
                immediate_size: 0,
            });
        let surface_pipeline = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("hand3d_surface_pipeline"),
                layout: Some(&surface_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_surface"),
                    buffers: &[Some(GpuHand3DVertex::layout())],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_surface"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth24Plus,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let stage_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("hand3d_stage_layout"),
                bind_group_layouts: &[Some(global_bgl), Some(&stage_bgl)],
                immediate_size: 0,
            });
        let premul_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let stage_pipeline = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("hand3d_stage_pipeline"),
                layout: Some(&stage_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_stage"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_stage"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(premul_blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            });

        let sampler = ctx.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("hand3d_surface_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let right = build_side(ctx, Hand3DSide::Right, &surface_bgl, &stage_bgl, &sampler);
        let left = build_side(ctx, Hand3DSide::Left, &surface_bgl, &stage_bgl, &sampler);

        Self {
            surface_pipeline,
            stage_pipeline,
            sides: [right, left],
            palette: Hand3DPalette::default(),
            last_time: None,
            target_is_srgb: target_format.is_srgb(),
        }
    }

    pub fn reset_animators(&mut self) {
        self.last_time = None;
        for s in &mut self.sides {
            s.animator.reset();
            s.active = false;
        }
    }

    /// Samples skin or glove light, shadow, and dark ink outline colors from the character's
    /// hand/arm/face textures before CPU pixel buffers are released.
    pub fn sample_palette_from_textures(&mut self, textures: &[LoadedPartTexture]) {
        self.palette = super::hand3d_palette::sample_hand_palette(textures);
    }

    /// Skins active 3D hands, projects them to their exact 2D wrist anchors, and renders
    /// their depth-tested offscreen surface maps before the main Live2D render pass.
    pub fn prepare_and_render_surfaces(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        placements: &[Option<Hand3DPlacement>; 2],
        time_secs: f32,
    ) {
        let dt = match self.last_time {
            Some(prev) if time_secs >= prev => (time_secs - prev).clamp(0.0, 0.05),
            _ => 1.0 / 60.0,
        };
        self.last_time = Some(time_secs);

        let light = palette_color(self.palette.skin_light, self.target_is_srgb);
        let shadow = palette_color(self.palette.skin_shadow, self.target_is_srgb);
        let ink = palette_color(self.palette.ink_color, self.target_is_srgb);

        for side_idx in 0..2 {
            let side = &mut self.sides[side_idx];
            let Some(pl) = placements[side_idx] else {
                side.active = false;
                continue;
            };
            if pl.opacity <= 0.004 || pl.hand_len < 8.0 {
                side.active = false;
                continue;
            }
            let pose = side
                .animator
                .step(dt, pl.gesture, pl.arm_lift, pl.wrist_twist, pl.dir[1]);
            evaluate_hand_3d(&side.mesh, &pose, &mut side.skinned);

            // Project hand-local `(x, y, z)` to canvas coordinates anchored at `pl.wrist`:
            // `+Y_hand -> pl.dir`, `+X_hand -> perp = [-dir.y, dir.x]`, `+Z_hand -> +camera`.
            let dir = pl.dir;
            let perp = [-dir[1], dir[0]];
            let len = pl.hand_len;
            let across = pl.across_scale.clamp(0.8, 1.3);

            side.gpu_verts.clear();
            side.gpu_verts.reserve(side.skinned.len());
            let mut min_x = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut max_x = f32::NEG_INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            let mut min_z = f32::INFINITY;
            let mut max_z = f32::NEG_INFINITY;

            for v in &side.skinned {
                let lx = v.position[0] * len * across;
                let ly = v.position[1] * len;
                let lz = v.position[2] * len * across;
                let cx = pl.wrist[0] + perp[0] * lx + dir[0] * ly;
                let cy = pl.wrist[1] + perp[1] * lx + dir[1] * ly;
                let cz = lz;
                // Rotate normal into canvas-aligned 3D frame so lighting stays consistent
                // regardless of whether the hand hangs down or waves upward.
                let nx = perp[0] * v.normal[0] + dir[0] * v.normal[1];
                let ny = perp[1] * v.normal[0] + dir[1] * v.normal[1];
                let nz = v.normal[2];
                min_x = min_x.min(cx);
                min_y = min_y.min(cy);
                max_x = max_x.max(cx);
                max_y = max_y.max(cy);
                min_z = min_z.min(cz);
                max_z = max_z.max(cz);
                side.gpu_verts.push(GpuHand3DVertex {
                    pos: [cx, cy, cz],
                    normal: [nx, ny, nz],
                    axis_mat: [v.axis, v.material],
                });
            }

            // Square bounding box with generous padding for outer anime ink line.
            let pad = (len * 0.10).clamp(8.0, 28.0);
            let span = ((max_x - min_x).max(max_y - min_y) + pad * 2.0).max(16.0);
            let cx_mid = 0.5 * (min_x + max_x);
            let cy_mid = 0.5 * (min_y + max_y);
            let rect = [cx_mid - span * 0.5, cy_mid - span * 0.5, span, span];
            let z_near = max_z + len * 0.12;
            let z_far = min_z - len * 0.12;
            // Delicate anime outline thickness (~0.95 canvas pixels converted to offscreen texels).
            let outline_texels = (0.95 * (HAND_TEX_SIZE as f32) / span).clamp(0.85, 2.0);

            side.vertex_buffer.write(ctx, &side.gpu_verts);
            side.surface_uniform.write(
                ctx,
                &SurfaceUniform {
                    rect,
                    z_range: [z_near, z_far, 0.0, 0.0],
                },
            );
            side.stage_uniform.write(
                ctx,
                &StageUniform {
                    rect,
                    skin_light: [light[0], light[1], light[2], pl.opacity],
                    skin_shadow: [shadow[0], shadow[1], shadow[2], outline_texels],
                    ink_color: [ink[0], ink[1], ink[2], 1.15],
                },
            );

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("live2d_hand3d_surface_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &side.surface_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &side.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.surface_pipeline);
            pass.set_bind_group(0, &side.surface_bg, &[]);
            pass.set_vertex_buffer(0, side.vertex_buffer.raw().slice(..));
            pass.set_index_buffer(side.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..side.index_count, 0, 0..1);
            side.active = true;
        }
    }

    /// Composites one cel-shaded 3D hand inside the main Live2D render pass.
    pub fn draw_in_main_pass<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        global_bg: &'a wgpu::BindGroup,
        side_idx: usize,
    ) {
        let Some(side) = self.sides.get(side_idx) else {
            return;
        };
        if !side.active {
            return;
        }
        pass.set_pipeline(&self.stage_pipeline);
        pass.set_bind_group(0, global_bg, &[0]);
        pass.set_bind_group(1, &side.stage_bg, &[]);
        pass.draw(0..6, 0..1);
    }
}

fn build_side(
    ctx: &EngineContext<'_>,
    side: Hand3DSide,
    surface_bgl: &wgpu::BindGroupLayout,
    stage_bgl: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> HandSideGpu {
    let mesh = build_anime_hand_mesh(side);
    let index_count = mesh.indices.len() as u32;
    let index_buffer = ctx.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hand3d_indices"),
        size: (mesh.indices.len() * std::mem::size_of::<u32>()) as u64,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    ctx.queue
        .write_buffer(&index_buffer, 0, bytemuck::cast_slice(&mesh.indices));

    let vertex_buffer = DynamicBuffer::new(
        ctx,
        "hand3d_vertices",
        wgpu::BufferUsages::VERTEX,
        (mesh.vertices.len().max(64) * std::mem::size_of::<GpuHand3DVertex>()) as u64,
    );
    let surface_uniform = UniformBuffer::new(
        ctx,
        "hand3d_surface_uniform",
        &SurfaceUniform {
            rect: [0.0, 0.0, 100.0, 100.0],
            z_range: [100.0, -100.0, 0.0, 0.0],
        },
    );
    let stage_uniform = UniformBuffer::new(
        ctx,
        "hand3d_stage_uniform",
        &StageUniform {
            rect: [0.0, 0.0, 100.0, 100.0],
            skin_light: [1.0, 0.91, 0.87, 1.0],
            skin_shadow: [0.91, 0.74, 0.72, 2.0],
            ink_color: [0.36, 0.19, 0.18, 1.15],
        },
    );

    let surface_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hand3d_surface_tex"),
        size: wgpu::Extent3d {
            width: HAND_TEX_SIZE,
            height: HAND_TEX_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let surface_view = surface_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let depth_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("hand3d_depth_tex"),
        size: wgpu::Extent3d {
            width: HAND_TEX_SIZE,
            height: HAND_TEX_SIZE,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth24Plus,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let surface_bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hand3d_surface_bg"),
        layout: surface_bgl,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: surface_uniform.raw().as_entire_binding(),
        }],
    });
    let stage_bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hand3d_stage_bg"),
        layout: stage_bgl,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: stage_uniform.raw().as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&surface_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });

    HandSideGpu {
        mesh,
        animator: Hand3DAnimator::default(),
        skinned: Vec::new(),
        gpu_verts: Vec::new(),
        vertex_buffer,
        index_buffer,
        index_count,
        surface_uniform,
        stage_uniform,
        surface_bg,
        stage_bg,
        _surface_tex: surface_tex,
        surface_view,
        _depth_tex: depth_tex,
        depth_view,
        active: false,
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn palette_color(srgb: [f32; 3], target_is_srgb: bool) -> [f32; 3] {
    if target_is_srgb {
        [
            srgb_to_linear(srgb[0]),
            srgb_to_linear(srgb[1]),
            srgb_to_linear(srgb[2]),
        ]
    } else {
        srgb
    }
}
