//! Optimized native `wgpu` Live2D renderer:
//! - R8Unorm 2D-array clip masks (4x less bandwidth, deduplicated per frame)
//! - Single main render pass for all ArtMesh layers (zero target Load/Store breaks)
//! - Premultiplied mipmap chain generation for GPU texture-cache efficiency
//! - Pipeline & index-buffer state deduplication + procedural WhiteGrid/Transparent backdrop

pub mod gpu_types;
mod hand3d_gpu;
mod hand3d_palette;
mod planner;
mod group_composite;
mod texture_upload;
use texture_upload::{upload_texture_with_mips,build_global_bg};

use avatar_asset::live2d::LoadedLive2DRig;
use avatar_core::live2d::Live2DFrameOutput;
use avatar_render_engine::{DynamicBuffer, EngineContext, FrameSurface, UniformBuffer, wgpu};

use gpu_types::{DrawUniformPool, FrameUniform, GpuLive2DVertex, Live2DPipelines};
use planner::{DrawKind, MaskKind, plan_frame};

struct GpuLive2DPart {
    /// `None` when sharing the 1x1 transparent fallback texture (0 extra VRAM).
    _texture: Option<wgpu::Texture>,
    bind_group: wgpu::BindGroup,
}

struct ClipMaskArray {
    _texture: wgpu::Texture,
    array_view: wgpu::TextureView,
    layer_views: Vec<wgpu::TextureView>,
    width: u32,
    height: u32,
    layers: u32,
}

impl ClipMaskArray {
    fn new(ctx: &EngineContext<'_>, width: u32, height: u32, layers: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let count = layers.max(1);
        let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("live2d_clip_mask_r8_array"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: count,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let array_view = texture.create_view(&wgpu::TextureViewDescriptor {
            label: Some("live2d_clip_mask_array_view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layer_views = (0..count)
            .map(|layer| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("live2d_clip_mask_layer_view"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: layer,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self {
            _texture: texture,
            array_view,
            layer_views,
            width: w,
            height: h,
            layers: count,
        }
    }
}

/// Self-contained native `wgpu` renderer for loaded Live2D rigs.
pub struct Live2DRenderer {
    target_format: wgpu::TextureFormat,
    pipelines: Live2DPipelines,
    sampler: wgpu::Sampler,
    frame_uniform: UniformBuffer<FrameUniform>,
    draw_pool: DrawUniformPool,
    vertex_buffer: DynamicBuffer,
    index_buffer: DynamicBuffer,
    wire_index_buffer: DynamicBuffer,
    parts: Vec<GpuLive2DPart>,
    _dummy_mask_tex: wgpu::Texture,
    dummy_mask_view: wgpu::TextureView,
    clip_masks: Option<ClipMaskArray>,
    global_bg_main: Option<wgpu::BindGroup>,
    global_bg_mask: wgpu::BindGroup,
    scratch_vertices: Vec<GpuLive2DVertex>,
    item_by_part_scratch: Vec<Option<usize>>,
    has_indices: bool,
    has_wire_indices: bool,
    vertices_uploaded_once: bool,
    hand3d: hand3d_gpu::Hand3DRenderer,
    groups: group_composite::GroupCompositor,
}

impl Live2DRenderer {
    pub fn new(ctx: &EngineContext<'_>, target_format: wgpu::TextureFormat) -> Self {
        let pipelines = Live2DPipelines::new(ctx, target_format);
        let sampler = ctx.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("live2d_linear_mipmap_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let frame_uniform = UniformBuffer::new(
            ctx,
            "live2d_frame_uniform",
            &FrameUniform {
                canvas_size: [1530.0, 2720.0],
                viewport_size: [1280.0, 720.0],
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                time: 0.0,
                ambient_tint: [1.0, 1.0, 1.0, 1.0],
                bg_params: [0, 0, 0, 0],
            },
        );
        let draw_pool = DrawUniformPool::new(ctx, 512);
        let vertex_buffer = DynamicBuffer::new(
            ctx,
            "live2d_vertices",
            wgpu::BufferUsages::VERTEX,
            256 * 1024,
        );
        let index_buffer =
            DynamicBuffer::new(ctx, "live2d_indices", wgpu::BufferUsages::INDEX, 128 * 1024);
        let wire_index_buffer = DynamicBuffer::new(
            ctx,
            "live2d_wire_indices",
            wgpu::BufferUsages::INDEX,
            128 * 1024,
        );

        let dummy_mask_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("live2d_dummy_mask_r8_array"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            dummy_mask_tex.as_image_copy(),
            &[255u8],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(1),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let dummy_mask_view = dummy_mask_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let global_bg_mask = build_global_bg(
            ctx,
            &pipelines.global_bgl,
            &frame_uniform,
            &draw_pool,
            &dummy_mask_view,
            "live2d_global_bg_mask",
        );

        let hand3d = hand3d_gpu::Hand3DRenderer::new(ctx, &pipelines.global_bgl, target_format);

        Self {
            target_format,
            pipelines,
            sampler,
            frame_uniform,
            draw_pool,
            vertex_buffer,
            index_buffer,
            wire_index_buffer,
            parts: Vec::new(),
            _dummy_mask_tex: dummy_mask_tex,
            dummy_mask_view,
            clip_masks: None,
            global_bg_main: None,
            global_bg_mask,
            scratch_vertices: Vec::new(),
            item_by_part_scratch: Vec::new(),
            has_indices: false,
            has_wire_indices: false,
            vertices_uploaded_once: false,
            hand3d,
            groups: group_composite::GroupCompositor::new(ctx,target_format),
        }
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    pub fn has_rig(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Uploads all premultiplied RGBA8 part textures (with chunked staging flushes & smart mipmaps)
    /// and static mesh index buffers without mutating the caller's `rig`.
    pub fn upload_rig(
        &mut self,
        ctx: &EngineContext<'_>,
        rig: &LoadedLive2DRig,
        static_indices: &[u32],
        static_wire_indices: &[u32],
    ) {
        let mut cloned = rig.textures.clone();
        self.upload_rig_consuming(ctx, &mut cloned, static_indices, static_wire_indices);
    }

    /// Consumes and frees each CPU part texture buffer immediately as it is streamed to the GPU
    /// in <= 8 MB staging batches, preventing 200-500 MB CPU/staging spikes on 300+ layer rigs.
    pub fn upload_rig_consuming(
        &mut self,
        ctx: &EngineContext<'_>,
        textures: &mut Vec<avatar_asset::live2d::LoadedPartTexture>,
        static_indices: &[u32],
        static_wire_indices: &[u32],
    ) {
        // Release old rig GPU textures & poll before allocating the new rig so two models never overlap.
        if !self.parts.is_empty() {
            self.parts.clear();
            self.parts.shrink_to_fit();
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        }
        self.parts.reserve(textures.len());
        self.vertices_uploaded_once = false;
        self.hand3d.sample_palette_from_textures(textures);
        self.hand3d.reset_animators();
        let tex_format = if self.target_format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };

        // Shared 1x1 transparent fallback for empty/placeholder parts (0 extra texture allocations).
        let empty_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("live2d_empty_part_1x1"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: tex_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        ctx.queue.write_texture(
            empty_tex.as_image_copy(),
            &[0u8, 0, 0, 0],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4),
                rows_per_image: Some(1),
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        let empty_view = empty_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mut mip_a: Vec<u8> = Vec::new();
        let mut mip_b: Vec<u8> = Vec::new();
        let mut staged_bytes: usize = 0;
        const FLUSH_THRESHOLD_BYTES: usize = 8 * 1024 * 1024;

        for mut tex in textures.drain(..) {
            let pixels = std::mem::take(&mut tex.rgba8_premul);
            let w = tex.width.max(1);
            let h = tex.height.max(1);
            let is_empty =
                pixels.is_empty() || (w == 1 && h == 1 && pixels.len() >= 4 && pixels[3] == 0);

            if is_empty {
                let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&tex.part_id),
                    layout: &self.pipelines.part_bgl,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&empty_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
                self.parts.push(GpuLive2DPart {
                    _texture: None,
                    bind_group,
                });
                continue;
            }

            // Generate up to 3 mip levels only for larger textures (>= 256px) to balance cache hit rate & RAM.
            let mip_levels = if w.max(h) >= 256 {
                (32 - w.max(h).leading_zeros()).min(3)
            } else {
                1
            };
            let gpu_tex = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(&tex.part_id),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: mip_levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: tex_format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            staged_bytes += upload_texture_with_mips(
                ctx, &gpu_tex, &pixels, w, h, mip_levels, &mut mip_a, &mut mip_b,
            );
            drop(pixels);

            let view = gpu_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&tex.part_id),
                layout: &self.pipelines.part_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.parts.push(GpuLive2DPart {
                _texture: Some(gpu_tex),
                bind_group,
            });

            // Flush wgpu's staging belt every ~8 MB so staging memory never balloons across 330 parts.
            if staged_bytes >= FLUSH_THRESHOLD_BYTES {
                ctx.queue.submit(std::iter::empty());
                let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
                staged_bytes = 0;
            }
        }
        textures.shrink_to_fit();

        if staged_bytes > 0 {
            ctx.queue.submit(std::iter::empty());
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
        }

        self.has_indices = !static_indices.is_empty();
        if self.has_indices {
            self.index_buffer.write(ctx, static_indices);
        }
        self.has_wire_indices = !static_wire_indices.is_empty();
        if self.has_wire_indices {
            self.wire_index_buffer.write(ctx, static_wire_indices);
        }
    }

    pub(crate) fn upload_mesh_indices(&mut self,ctx:&EngineContext<'_>,indices:&[u32],wire:&[u32]){
        self.has_indices=!indices.is_empty();
        self.has_wire_indices=!wire.is_empty();
        if self.has_indices{self.index_buffer.write(ctx,indices);}
        if self.has_wire_indices{self.wire_index_buffer.write(ctx,wire);}
    }

    /// Renders one deformed Live2D frame into `surface` using upfront R8Unorm clip masks and
    /// a single uninterrupted main render pass.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear_color: wgpu::Color,
        bg_mode: u32,
        zoom: f32,
        pan: [f32; 2],
        time: f32,
        ambient_tint: [f32; 4],
        show_wireframe: bool,
        vertices_dirty: bool,
        frame: &Live2DFrameOutput,
    ) {
        self.frame_uniform.write(
            ctx,
            &FrameUniform {
                canvas_size: [frame.canvas_width, frame.canvas_height],
                viewport_size: [surface.width.max(1) as f32, surface.height.max(1) as f32],
                zoom: zoom.clamp(0.25, 4.5),
                pan_x: pan[0],
                pan_y: pan[1],
                time,
                ambient_tint,
                bg_params: [bg_mode, 0, 0, 0],
            },
        );

        if vertices_dirty || !self.vertices_uploaded_once {
            self.scratch_vertices.clear();
            self.scratch_vertices
                .extend(frame.vertices.iter().copied().map(GpuLive2DVertex::from));
            if !self.scratch_vertices.is_empty() {
                self.vertex_buffer.write(ctx, &self.scratch_vertices);
                self.vertices_uploaded_once = true;
            }
        }

        self.item_by_part_scratch.clear();
        self.item_by_part_scratch.resize(self.parts.len(), None);
        for (di, item) in frame.draw_items.iter().enumerate() {
            if item.part_index < self.item_by_part_scratch.len() {
                self.item_by_part_scratch[item.part_index] = Some(di);
            }
        }

        self.draw_pool.clear();
        let plan = plan_frame(
            &mut self.draw_pool,
            frame,
            &self.item_by_part_scratch,
            show_wireframe,
            self.has_wire_indices,
        );

        let needed_layers = (plan.mask_layers.len() as u32).max(1);
        let mut rebuild_bg = false;
        let need_new_masks = match self.clip_masks.as_ref() {
            Some(m) => {
                m.width != surface.width.max(1)
                    || m.height != surface.height.max(1)
                    || m.layers < needed_layers
                    || m.layers > needed_layers + 6
            }
            None => true,
        };
        if need_new_masks {
            self.clip_masks = Some(ClipMaskArray::new(
                ctx,
                surface.width,
                surface.height,
                needed_layers,
            ));
            rebuild_bg = true;
        }

        if self.draw_pool.upload(ctx) {
            self.global_bg_mask = build_global_bg(
                ctx,
                &self.pipelines.global_bgl,
                &self.frame_uniform,
                &self.draw_pool,
                &self.dummy_mask_view,
                "live2d_global_bg_mask",
            );
            rebuild_bg = true;
        }
        if rebuild_bg || self.global_bg_main.is_none() {
            let mask_view = &self.clip_masks.as_ref().expect("clip masks").array_view;
            self.global_bg_main = Some(build_global_bg(
                ctx,
                &self.pipelines.global_bgl,
                &self.frame_uniform,
                &self.draw_pool,
                mask_view,
                "live2d_global_bg_main",
            ));
        }

        let draw_procedural_bg = bg_mode == 0 || bg_mode == 2;
        let global_bg_main = self.global_bg_main.as_ref().expect("global_bg_main");

        if !self.has_indices || self.scratch_vertices.is_empty() || plan.main_draws.is_empty() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("live2d_clear_only"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: surface.target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear_color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if draw_procedural_bg {
                pass.set_pipeline(&self.pipelines.bg);
                pass.set_bind_group(0, global_bg_main, &[0]);
                pass.draw(0..3, 0..1);
            }
            return;
        }

        // 1. Pre-render all unique clip masks into lightweight R8Unorm array layers.
        let clip_masks = self.clip_masks.as_ref().expect("clip masks");
        for mask_plan in &plan.mask_layers {
            let layer_view = &clip_masks.layer_views[mask_plan.layer_index as usize];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("live2d_r8_mask_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: layer_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            let pipe = match mask_plan.kind {
                MaskKind::AntiAliased => &self.pipelines.mask_aa,
                MaskKind::SoftAlpha => &self.pipelines.mask_soft,
            };
            pass.set_pipeline(pipe);
            pass.set_vertex_buffer(0, self.vertex_buffer.raw().slice(..));
            pass.set_index_buffer(self.index_buffer.raw().slice(..), wgpu::IndexFormat::Uint32);
            for d in &mask_plan.draws {
                if let Some(part) = self.parts.get(d.part_index) {
                    pass.set_bind_group(0, &self.global_bg_mask, &[d.uniform_offset]);
                    pass.set_bind_group(1, &part.bind_group, &[]);
                    pass.draw_indexed(d.index_start..(d.index_start + d.index_count), 0, 0..1);
                }
            }
        }

        // 1b. Pre-render depth-tested 16-bone 3D hand surfaces before the main pass.
        self.hand3d
            .prepare_and_render_surfaces(ctx, encoder, &frame.hand3d, time);

        if frame.isolated_groups.iter().any(|chain|!chain.is_empty()) {
            self.render_isolated(ctx,encoder,surface,clear_color,draw_procedural_bg,frame,&plan);
            return;
        }

        self.groups.clear_unused();
        // 2. Render background + ALL Live2D parts in ONE uninterrupted main render pass.
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("live2d_single_main_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear_color),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if draw_procedural_bg {
            pass.set_pipeline(&self.pipelines.bg);
            pass.set_bind_group(0, global_bg_main, &[0]);
            pass.draw(0..3, 0..1);
        }

        pass.set_vertex_buffer(0, self.vertex_buffer.raw().slice(..));
        pass.set_index_buffer(self.index_buffer.raw().slice(..), wgpu::IndexFormat::Uint32);
        let mut current_wire = false;
        let mut active_kind: Option<DrawKind> = None;

        for d in &plan.main_draws {
            if let DrawKind::Hand3D(side) = d.kind {
                self.hand3d.draw_in_main_pass(&mut pass, global_bg_main, side);
                active_kind = Some(d.kind);
                continue;
            }
            let Some(part) = self.parts.get(d.part_index) else {
                continue;
            };
            let is_wire = d.kind == DrawKind::Wireframe;
            if is_wire && !self.has_wire_indices {
                continue;
            }
            if is_wire != current_wire {
                if is_wire {
                    pass.set_index_buffer(
                        self.wire_index_buffer.raw().slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                } else {
                    pass.set_index_buffer(
                        self.index_buffer.raw().slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                }
                current_wire = is_wire;
            }
            if active_kind != Some(d.kind) {
                let pipe = match d.kind {
                    DrawKind::Normal => &self.pipelines.normal,
                    DrawKind::Multiply => &self.pipelines.multiply,
                    DrawKind::Shadow => &self.pipelines.shadow,
                    DrawKind::Wireframe => &self.pipelines.wireframe,
                    DrawKind::Hand3D(_) => unreachable!(),
                };
                pass.set_pipeline(pipe);
                active_kind = Some(d.kind);
            }
            pass.set_bind_group(0, global_bg_main, &[d.uniform_offset]);
            pass.set_bind_group(1, &part.bind_group, &[]);
            pass.draw_indexed(d.index_start..(d.index_start + d.index_count), 0, 0..1);
        }
    }
}
