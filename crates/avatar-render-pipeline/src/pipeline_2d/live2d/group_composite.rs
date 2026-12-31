//! Optional nested isolated group passes. Ordinary pass-through layers keep the single-pass path.
use super::planner::{FramePlan, PlannedDraw};
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy)]
enum Entry {
    Draw(PlannedDraw),
    Group(usize),
}
struct Branch {
    opacity: f32,
    entries: Vec<Entry>,
}
struct GroupTarget {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}
pub(super) struct GroupCompositor {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    targets: HashMap<usize, GroupTarget>,
    extent: [u32; 2],
}
impl GroupCompositor {
    pub(super) fn new(ctx: &EngineContext<'_>, format: wgpu::TextureFormat) -> Self {
        let layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("isolated group layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("isolated group compositor"),
                source: wgpu::ShaderSource::Wgsl(include_str!("group_composite.wgsl").into()),
            });
        let pipeline_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let pipeline = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("isolated group composite"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
        Self {
            pipeline,
            layout,
            targets: HashMap::new(),
            extent: [0; 2],
        }
    }
    pub(super) fn clear_unused(&mut self) {
        self.targets.clear();
    }
    fn target(
        &mut self,
        ctx: &EngineContext<'_>,
        format: wgpu::TextureFormat,
        id: usize,
        opacity: f32,
    ) {
        let [width, height] = self.extent;
        let entry = self.targets.entry(id).or_insert_with(|| {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("isolated group surface"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let uniform = ctx.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("group opacity"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: uniform.as_entire_binding(),
                    },
                ],
            });
            GroupTarget {
                _texture: texture,
                view,
                uniform,
                bind,
            }
        });
        let mut bytes = [0u8; 16];
        bytes[..4].copy_from_slice(&opacity.to_le_bytes());
        ctx.queue.write_buffer(&entry.uniform, 0, &bytes);
    }
}

impl Live2DRenderer {
    pub(super) fn render_isolated(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear: wgpu::Color,
        background: bool,
        frame: &Live2DFrameOutput,
        plan: &FramePlan,
    ) {
        let extent = [surface.width.max(1), surface.height.max(1)];
        if self.groups.extent != extent {
            self.groups.targets.clear();
            self.groups.extent = extent;
        }
        let mut branches = HashMap::<usize, Branch>::new();
        let mut root = Vec::new();
        let mut visited = HashSet::new();
        for d in &plan.main_draws {
            let chain = frame
                .isolated_groups
                .get(d.part_index)
                .map_or(&[][..], Vec::as_slice);
            let mut parent = None;
            for &(id, opacity) in chain {
                if visited.insert(id) {
                    let entries = parent.map_or(&mut root, |p| {
                        &mut branches.get_mut(&p).expect("parent group").entries
                    });
                    entries.push(Entry::Group(id));
                    branches.insert(
                        id,
                        Branch {
                            opacity,
                            entries: Vec::new(),
                        },
                    );
                }
                parent = Some(id);
            }
            let entries = parent.map_or(&mut root, |p| {
                &mut branches.get_mut(&p).expect("group").entries
            });
            entries.push(Entry::Draw(*d));
        }
        self.groups.targets.retain(|id, _| visited.contains(id));
        for (&id, b) in &branches {
            self.groups.target(ctx, self.target_format, id, b.opacity);
        }
        let global = self.global_bg_main.as_ref().expect("global group main");
        self.render_branch(
            encoder,
            surface.target,
            clear,
            background,
            &root,
            &branches,
            global,
        );
    }

    fn render_branch(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clear: wgpu::Color,
        background: bool,
        entries: &[Entry],
        branches: &HashMap<usize, Branch>,
        global: &wgpu::BindGroup,
    ) {
        for entry in entries {
            if let Entry::Group(id) = *entry {
                self.render_branch(
                    encoder,
                    &self.groups.targets[&id].view,
                    wgpu::Color::TRANSPARENT,
                    false,
                    &branches[&id].entries,
                    branches,
                    global,
                );
            }
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("live2d isolated composition"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if background {
            pass.set_pipeline(&self.pipelines.bg);
            pass.set_bind_group(0, global, &[0]);
            pass.draw(0..3, 0..1);
        }
        for entry in entries {
            match *entry {
                Entry::Group(id) => {
                    pass.set_pipeline(&self.groups.pipeline);
                    pass.set_bind_group(0, &self.groups.targets[&id].bind, &[]);
                    pass.draw(0..3, 0..1);
                }
                Entry::Draw(d) => {
                    if let DrawKind::Hand3D(side) = d.kind {
                        self.hand3d.draw_in_main_pass(&mut pass, global, side);
                        continue;
                    }
                    let Some(part) = self.parts.get(d.part_index) else {
                        continue;
                    };
                    let (pipe, buffer) = match d.kind {
                        DrawKind::Normal => (&self.pipelines.normal, &self.index_buffer),
                        DrawKind::Multiply => (&self.pipelines.multiply, &self.index_buffer),
                        DrawKind::Shadow => (&self.pipelines.shadow, &self.index_buffer),
                        DrawKind::Wireframe if self.has_wire_indices => {
                            (&self.pipelines.wireframe, &self.wire_index_buffer)
                        }
                        _ => continue,
                    };
                    pass.set_pipeline(pipe);
                    pass.set_vertex_buffer(0, self.vertex_buffer.raw().slice(..));
                    pass.set_index_buffer(buffer.raw().slice(..), wgpu::IndexFormat::Uint32);
                    pass.set_bind_group(0, global, &[d.uniform_offset]);
                    pass.set_bind_group(1, &part.bind_group, &[]);
                    pass.draw_indexed(d.index_start..d.index_start + d.index_count, 0, 0..1);
                }
            }
        }
    }
}
