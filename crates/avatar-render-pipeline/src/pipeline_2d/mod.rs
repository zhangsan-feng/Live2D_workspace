//! 2D deformable artmesh + texture + real-time normal/rim lighting render pass,
//! plus native wgpu Live2D multi-pass renderer.

pub(crate) mod frame_pacing;
pub mod live2d;
pub(crate) mod transition;

use std::collections::HashMap;

use avatar_core::{DeformedMesh2D, MaterialDesc, ShadingModel, TextureId, Vertex2D};
use bytemuck::{Pod, Zeroable};
use avatar_render_engine::{
    DynamicBuffer, EngineContext, FrameSurface, TextureCache, UniformBuffer, wgpu,
};

use crate::lighting::LightUniforms;

/// GPU vertex format matching `mesh2d.wgsl` (`@location(0..=3)`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuVertex2D {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub normal: [f32; 3],
    pub color: [f32; 4],
}

impl From<Vertex2D> for GpuVertex2D {
    fn from(v: Vertex2D) -> Self {
        Self {
            position: v.position,
            uv: v.uv,
            normal: v.normal,
            color: v.color,
        }
    }
}

impl GpuVertex2D {
    const ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
        0 => Float32x2,
        1 => Float32x2,
        2 => Float32x3,
        3 => Float32x4
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Camera2DUniform {
    view_params: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Material2DUniform {
    tint: [f32; 4],
    emissive_normal: [f32; 4],
    rim_color_strength: [f32; 4],
    flags: [u32; 4],
}

struct GpuMaterial2D {
    _uniform: UniformBuffer<Material2DUniform>,
    bind_group: wgpu::BindGroup,
}

/// Self-contained 2D deformable textured & lit render pipeline.
pub struct Pipeline2D {
    target_format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    material_bgl: wgpu::BindGroupLayout,
    global_bg: wgpu::BindGroup,
    camera_uniform: UniformBuffer<Camera2DUniform>,
    light_uniform: UniformBuffer<LightUniforms>,
    vertex_buffer: DynamicBuffer,
    index_buffer: DynamicBuffer,
    materials: HashMap<u32, GpuMaterial2D>,
    scratch_vertices: Vec<GpuVertex2D>,
}

impl Pipeline2D {
    pub fn new(ctx: &EngineContext<'_>, target_format: wgpu::TextureFormat) -> Self {
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("avatar_mesh2d_wgsl"),
                source: wgpu::ShaderSource::Wgsl(include_str!("mesh2d.wgsl").into()),
            });

        let global_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pipeline2d_global_bgl"),
                entries: &[
                    uniform_bgl_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                    uniform_bgl_entry(1, wgpu::ShaderStages::FRAGMENT),
                ],
            });

        let material_bgl = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("pipeline2d_material_bgl"),
                entries: &[
                    texture_bgl_entry(0),
                    texture_bgl_entry(1),
                    texture_bgl_entry(2),
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    uniform_bgl_entry(4, wgpu::ShaderStages::FRAGMENT),
                ],
            });

        let pipeline_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("pipeline2d_layout"),
                bind_group_layouts: &[Some(&global_bgl), Some(&material_bgl)],
                immediate_size: 0,
            });

        let pipeline = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("pipeline2d_main"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[Some(GpuVertex2D::layout())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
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
            });

        let camera_uniform = UniformBuffer::new(
            ctx,
            "pipeline2d_camera",
            &Camera2DUniform {
                view_params: [1.0, 1.0, 0.0, 0.0],
            },
        );
        let light_uniform = UniformBuffer::new(ctx, "pipeline2d_lights", &LightUniforms::default());

        let global_bg = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pipeline2d_global_bg"),
            layout: &global_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera_uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: light_uniform.as_entire_binding(),
                },
            ],
        });

        let vertex_buffer = DynamicBuffer::new(
            ctx,
            "pipeline2d_vertices",
            wgpu::BufferUsages::VERTEX,
            64 * 1024,
        );
        let index_buffer = DynamicBuffer::new(
            ctx,
            "pipeline2d_indices",
            wgpu::BufferUsages::INDEX,
            16 * 1024,
        );

        Self {
            target_format,
            pipeline,
            material_bgl,
            global_bg,
            camera_uniform,
            light_uniform,
            vertex_buffer,
            index_buffer,
            materials: HashMap::new(),
            scratch_vertices: Vec::new(),
        }
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Rebuilds per-material texture/uniform bind groups against `textures`.
    pub fn sync_materials(
        &mut self,
        ctx: &EngineContext<'_>,
        materials: &[MaterialDesc],
        textures: &TextureCache,
    ) {
        self.materials.clear();
        for mat in materials {
            let Some(albedo) = textures.get_or_fallback(mat.albedo_tex, TextureId::WHITE_ALBEDO)
            else {
                continue;
            };
            let Some(normal) = textures.get_or_fallback(mat.normal_tex, TextureId::FLAT_NORMAL)
            else {
                continue;
            };
            let Some(emissive) =
                textures.get_or_fallback(mat.emissive_tex, TextureId::BLACK_EMISSIVE)
            else {
                continue;
            };

            let u = Material2DUniform {
                tint: mat.tint,
                emissive_normal: [
                    mat.emissive_factor[0],
                    mat.emissive_factor[1],
                    mat.emissive_factor[2],
                    mat.normal_strength,
                ],
                rim_color_strength: [
                    mat.rim_color[0],
                    mat.rim_color[1],
                    mat.rim_color[2],
                    mat.rim_strength,
                ],
                flags: [u32::from(mat.shading != ShadingModel::Unlit), 0, 0, 0],
            };
            let uniform = UniformBuffer::new(ctx, &mat.name, &u);
            let bind_group = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&mat.name),
                layout: &self.material_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&albedo.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&normal.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(&emissive.view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Sampler(&albedo.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: uniform.as_entire_binding(),
                    },
                ],
            });
            self.materials.insert(
                mat.id,
                GpuMaterial2D {
                    _uniform: uniform,
                    bind_group,
                },
            );
        }
    }

    /// Uploads deformed vertices, camera, and lights, then encodes all 2D material draw batches.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear_color: wgpu::Color,
        zoom: f32,
        offset: [f32; 2],
        lights: &LightUniforms,
        mesh: &DeformedMesh2D,
    ) {
        let aspect_scale = 1.0 / surface.aspect_ratio().max(0.01);
        self.camera_uniform.write(
            ctx,
            &Camera2DUniform {
                view_params: [aspect_scale, zoom.clamp(0.25, 4.0), offset[0], offset[1]],
            },
        );
        self.light_uniform.write(ctx, lights);

        self.scratch_vertices.clear();
        self.scratch_vertices
            .extend(mesh.vertices.iter().copied().map(GpuVertex2D::from));

        self.vertex_buffer.write(ctx, &self.scratch_vertices);
        self.index_buffer.write(ctx, &mesh.indices);

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("avatar_pipeline2d_pass"),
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

        if mesh.indices.is_empty() {
            return;
        }

        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.global_bg, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.raw().slice(..));
        pass.set_index_buffer(self.index_buffer.raw().slice(..), wgpu::IndexFormat::Uint16);

        for batch in &mesh.batches {
            if let Some(mat) = self.materials.get(&batch.material_id) {
                pass.set_bind_group(1, &mat.bind_group, &[]);
                pass.draw_indexed(
                    batch.index_start..(batch.index_start + batch.index_count),
                    0,
                    0..1,
                );
            }
        }
    }
}

fn uniform_bgl_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_bgl_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
