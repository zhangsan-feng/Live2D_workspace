//! Depth-tested 3D workbench renderer with 3D-to-2D NPR cel shading, outline, and skeleton overlay.
mod camera;
mod gizmo;
mod materials;
mod streaming;
use crate::lighting::LightUniforms;
use avatar_core::{
    DisplayMode,
    scene3d::{
        MeshVertex3D, Scene3D, ShadingStyle3D, add, bone_display_segments, camera_frustum_segments,
        dot, evaluate_skeleton_with_motion, light_gizmo_segments, scale,
        skin_model_vertices_with_morphs, sub, transform_gizmo_segments,
    },
};
use avatar_render_engine::{DynamicBuffer, EngineContext, FrameSurface, UniformBuffer, wgpu};
use bytemuck::{Pod, Zeroable};
use camera::{Camera, pack_camera};
use materials::{Draw, MaterialBindings};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    normal: [f32; 3],
    color: [f32; 3],
    uv: [f32; 2],
}
impl From<MeshVertex3D> for Vertex {
    fn from(v: MeshVertex3D) -> Self {
        Self {
            position: v.position,
            normal: v.normal,
            color: v.color,
            uv: v.uv,
        }
    }
}
impl Vertex {
    const ATTR: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32x2];
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTR,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BoneVertex {
    position: [f32; 3],
    color: [f32; 3],
}
impl BoneVertex {
    const ATTR: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![0=>Float32x3, 1=>Float32x3];
    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTR,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RenderStyleGpu {
    mode_flags: [f32; 4],
    toon_params: [f32; 4],
    shadow_tint_pad: [f32; 4],
    outline_color_pad: [f32; 4],
}

fn vec4(v: [f32; 3], w: f32) -> [f32; 4] {
    [v[0], v[1], v[2], w]
}

fn shading_code(style: ShadingStyle3D) -> f32 {
    match style {
        ShadingStyle3D::Toon2D => 0.0,
        ShadingStyle3D::Standard => 1.0,
        ShadingStyle3D::FlatUnlit => 2.0,
        ShadingStyle3D::Clay => 3.0,
    }
}

pub struct Pipeline3D {
    format: wgpu::TextureFormat,
    grid: wgpu::RenderPipeline,
    gizmo: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    outline: wgpu::RenderPipeline,
    skeleton_xray: wgpu::RenderPipeline,
    skeleton_depth: wgpu::RenderPipeline,
    camera: UniformBuffer<Camera>,
    lights: UniformBuffer<LightUniforms>,
    style: UniformBuffer<RenderStyleGpu>,
    bind: wgpu::BindGroup,
    materials: MaterialBindings,
    draws: Vec<Draw>,
    models: DynamicBuffer,
    model_count: u32,
    bones_buf: DynamicBuffer,
    bone_vertex_count: u32,
    camera_gizmo_buf: DynamicBuffer,
    transform_gizmo_buf: DynamicBuffer,
    revision: Option<u64>,
    depth: Option<(u32, u32, wgpu::TextureView)>,
}

impl Pipeline3D {
    pub(crate) fn stream_materials(
        &mut self,
        ctx: &EngineContext<'_>,
        wake: std::sync::Arc<dyn Fn() + Send + Sync>,
    ) {
        self.materials.start_streaming(ctx, wake);
    }

    pub fn new(ctx: &EngineContext<'_>, format: wgpu::TextureFormat) -> Self {
        let shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("scene3d"),
                source: wgpu::ShaderSource::Wgsl(include_str!("scene3d.wgsl").into()),
            });
        let skeleton_shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("skeleton3d"),
                source: wgpu::ShaderSource::Wgsl(include_str!("skeleton.wgsl").into()),
            });
        let uniform = |binding, visibility| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("3d globals"),
                entries: &[
                    uniform(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                    uniform(1, wgpu::ShaderStages::FRAGMENT),
                    uniform(2, wgpu::ShaderStages::VERTEX_FRAGMENT),
                ],
            });
        let materials = MaterialBindings::new(ctx);
        let pl = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("3d layout"),
                bind_group_layouts: &[Some(&layout), Some(&materials.layout)],
                immediate_size: 0,
            });
        let grid_layout = ctx
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("infinite grid layout"),
                bind_group_layouts: &[Some(&layout)],
                immediate_size: 0,
            });
        let grid_shader = ctx
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("infinite ground grid"),
                source: wgpu::ShaderSource::Wgsl(include_str!("grid.wgsl").into()),
            });
        let mesh_buffers = [Some(Vertex::layout())];
        let bone_buffers = [Some(BoneVertex::layout())];

        let make_mesh = |label, vs, fs, cull| {
            ctx.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pl),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some(vs),
                        compilation_options: Default::default(),
                        buffers: &mesh_buffers,
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: cull,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        };

        let grid = ctx
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("fs_grid"),
                layout: Some(&grid_layout),
                vertex: wgpu::VertexState {
                    module: &grid_shader,
                    entry_point: Some("vs_grid"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &grid_shader,
                    entry_point: Some("fs_grid"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });

        let make_skeleton = |label, compare| {
            ctx.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&grid_layout),
                    vertex: wgpu::VertexState {
                        module: &skeleton_shader,
                        entry_point: Some("vs_bone"),
                        compilation_options: Default::default(),
                        buffers: &bone_buffers,
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &skeleton_shader,
                        entry_point: Some("fs_bone"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::LineList,
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(false),
                        depth_compare: Some(compare),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
        };

        let gizmo = gizmo::create(ctx, &grid_layout, format);
        let solid = make_mesh("fs_mesh", "vs_main", "fs_mesh", None);
        let outline = make_mesh(
            "fs_outline",
            "vs_outline",
            "fs_outline",
            Some(wgpu::Face::Front),
        );
        let skeleton_xray = make_skeleton("skeleton_xray", wgpu::CompareFunction::Always);
        let skeleton_depth = make_skeleton("skeleton_depth", wgpu::CompareFunction::GreaterEqual);

        let camera = UniformBuffer::new(ctx, "3d camera", &Camera::zeroed());
        let lights = UniformBuffer::new(ctx, "3d lights", &LightUniforms::default());
        let style = UniformBuffer::new(ctx, "3d style", &RenderStyleGpu::zeroed());
        let bind = ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3d uniforms"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: camera.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: lights.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: style.as_entire_binding(),
                },
            ],
        });
        Self {
            format,
            grid,
            gizmo,
            solid,
            outline,
            skeleton_xray,
            skeleton_depth,
            camera,
            lights,
            style,
            bind,
            materials,
            draws: Vec::new(),
            models: DynamicBuffer::new(ctx, "3d meshes", wgpu::BufferUsages::VERTEX, 65536),
            model_count: 0,
            bones_buf: DynamicBuffer::new(ctx, "3d bones", wgpu::BufferUsages::VERTEX, 4096),
            bone_vertex_count: 0,
            camera_gizmo_buf: DynamicBuffer::new(
                ctx,
                "3d camera frustum",
                wgpu::BufferUsages::VERTEX,
                256,
            ),
            transform_gizmo_buf: DynamicBuffer::new(
                ctx,
                "3d transform gizmo",
                wgpu::BufferUsages::VERTEX,
                256,
            ),
            revision: None,
            depth: None,
        }
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    /// Clean 3D-to-2D Render Preview pass for the embedded right-panel preview `gpu_view()`.
    pub fn render_preview_2d(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear: wgpu::Color,
        lights: &LightUniforms,
        scene: &Scene3D,
    ) {
        self.render_internal(
            ctx,
            encoder,
            surface,
            clear,
            lights,
            scene,
            DisplayMode::Studio,
            true,
        );
    }

    pub fn render(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear: wgpu::Color,
        lights: &LightUniforms,
        scene: &Scene3D,
        mode: DisplayMode,
    ) {
        self.render_internal(
            ctx,
            encoder,
            surface,
            clear,
            lights,
            scene,
            mode,
            scene.render_options.preview_2d_mode,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn render_internal(
        &mut self,
        ctx: &EngineContext<'_>,
        encoder: &mut wgpu::CommandEncoder,
        surface: &FrameSurface<'_>,
        clear: wgpu::Color,
        lights: &LightUniforms,
        scene: &Scene3D,
        mode: DisplayMode,
        clean_preview: bool,
    ) {
        let camera = if clean_preview {
            scene.active_preview_camera()
        } else {
            scene.camera
        };
        let opts = scene.render_options;
        let is_srgb = surface.format.is_srgb();
        self.camera.write(
            ctx,
            &pack_camera(camera, surface.aspect_ratio(), is_srgb, surface.height),
        );
        self.lights.write(ctx, lights);

        let effective_shading = opts.shading;
        let draw_outline = opts.outline_enabled && effective_shading != ShadingStyle3D::Clay;
        self.style.write(
            ctx,
            &RenderStyleGpu {
                mode_flags: [
                    shading_code(effective_shading),
                    if opts.textures_enabled || clean_preview {
                        1.0
                    } else {
                        0.0
                    },
                    opts.outline_width.clamp(0.0, 0.04),
                    opts.rim_strength.clamp(0.0, 1.5),
                ],
                toon_params: [
                    opts.toon_threshold.clamp(0.05, 0.95),
                    opts.toon_softness.clamp(0.005, 0.4),
                    if clean_preview { 1.0 } else { 0.0 },
                    0.0,
                ],
                shadow_tint_pad: vec4(opts.toon_shadow_tint, 1.0),
                outline_color_pad: vec4(opts.outline_color, 1.0),
            },
        );

        if self.revision != Some(scene.revision) {
            let mut v = Vec::new();
            let mut bone_verts = Vec::new();
            self.draws.clear();
            for object in scene.objects.iter().filter(|o| o.visible) {
                let offset = v.len() as u32;
                let has_pose = (!object.bone_rotations_deg.is_empty()
                    || !object.motion_pose.is_empty())
                    && !object.model.bones.is_empty();
                let posed = if !object.model.bones.is_empty() {
                    Some(evaluate_skeleton_with_motion(
                        &object.model.bones,
                        &object.bone_rotations_deg,
                        &object.motion_pose,
                    ))
                } else {
                    None
                };
                let xform = object.transform;
                let has_xform = !xform.is_identity();
                if has_pose || !object.evaluated_morphs.is_empty() {
                    let skinned = skin_model_vertices_with_morphs(
                        &object.model,
                        if has_pose {
                            posed.as_deref().unwrap_or(&[])
                        } else {
                            &[]
                        },
                        &object.evaluated_morphs,
                    );
                    v.extend(skinned.into_iter().map(|mut mv| {
                        if has_xform {
                            mv.position = xform.apply_point(mv.position);
                            mv.normal = xform.apply_normal(mv.normal);
                        }
                        Vertex::from(mv)
                    }));
                } else {
                    v.extend(object.model.vertices.iter().copied().map(|mut mv| {
                        if has_xform {
                            mv.position = xform.apply_point(mv.position);
                            mv.normal = xform.apply_normal(mv.normal);
                        }
                        Vertex::from(mv)
                    }));
                }
                for (mat_idx, material) in object.model.materials.iter().enumerate() {
                    if !object
                        .material_visible
                        .get(mat_idx)
                        .copied()
                        .unwrap_or(true)
                    {
                        continue;
                    }
                    self.draws.push(Draw {
                        vertices: (offset + material.vertices.start)
                            ..(offset + material.vertices.end),
                        albedo: object.effective_albedo(mat_idx),
                    });
                }
                if let Some(posed) = posed.as_ref() {
                    for (mut a, mut b, selected) in
                        bone_display_segments(&object.model.bones, posed, object.selected_bone)
                    {
                        if has_xform {
                            a = xform.apply_point(a);
                            b = xform.apply_point(b);
                        }
                        let color = if selected {
                            [1.0, 0.56, 0.14]
                        } else {
                            [0.32, 0.86, 1.0]
                        };
                        bone_verts.push(BoneVertex { position: a, color });
                        bone_verts.push(BoneVertex { position: b, color });
                        if selected {
                            let s = 0.028;
                            for axis in [[s, 0., 0.], [0., s, 0.], [0., 0., s]] {
                                bone_verts.push(BoneVertex {
                                    position: [a[0] - axis[0], a[1] - axis[1], a[2] - axis[2]],
                                    color: [1.0, 0.82, 0.25],
                                });
                                bone_verts.push(BoneVertex {
                                    position: [a[0] + axis[0], a[1] + axis[1], a[2] + axis[2]],
                                    color: [1.0, 0.82, 0.25],
                                });
                            }
                        }
                    }
                }
            }
            self.materials.sync(ctx, &self.draws);
            self.models.write(ctx, &v);
            self.model_count = v.len() as u32;
            self.bones_buf.write(ctx, &bone_verts);
            self.bone_vertex_count = bone_verts.len() as u32;
            self.revision = Some(scene.revision);
        }

        // A completed texture wakes a static viewport without changing scene revision.
        self.materials.receive();
        let (w, h) = (surface.width.max(1), surface.height.max(1));
        if self
            .depth
            .as_ref()
            .is_none_or(|(dw, dh, _)| *dw != w || *dh != h)
        {
            let depth = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("3d depth"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.depth = Some((w, h, depth.create_view(&Default::default())));
        }

        let camera_gizmo_verts = if mode == DisplayMode::Studio
            && !clean_preview
            && (opts.show_camera_gizmo || opts.show_light_gizmos)
        {
            let mut verts = Vec::with_capacity(256);
            if opts.show_camera_gizmo {
                for (a, b, color) in camera_frustum_segments(scene.render_camera) {
                    verts.push(BoneVertex { position: a, color });
                    verts.push(BoneVertex { position: b, color });
                }
            }
            if opts.show_light_gizmos {
                let (scene_center, scene_radius) = scene
                    .visible_bounds()
                    .map(|(min, max)| {
                        let c = scale(add(min, max), 0.5);
                        let d = sub(max, min);
                        (c, (dot(d, d).sqrt() * 0.5).max(0.7))
                    })
                    .unwrap_or(([0.0, 0.0, 0.85], 1.1));
                let enabled = lights.key_color_enabled[3] > 0.5;
                let key_dir = [
                    lights.key_dir_intensity[0],
                    lights.key_dir_intensity[1],
                    lights.key_dir_intensity[2],
                ];
                let key_color = [
                    lights.key_color_enabled[0],
                    lights.key_color_enabled[1],
                    lights.key_color_enabled[2],
                ];
                let count = (lights.counts_pad[0] as usize).min(lights.point_lights.len());
                let pts: Vec<([f32; 3], [f32; 3])> = lights.point_lights[..count]
                    .iter()
                    .map(|p| {
                        (
                            [
                                p.position_radius[0],
                                p.position_radius[1],
                                p.position_radius[2],
                            ],
                            [
                                p.color_intensity[0],
                                p.color_intensity[1],
                                p.color_intensity[2],
                            ],
                        )
                    })
                    .collect();
                for (a, b, color) in light_gizmo_segments(
                    enabled,
                    key_dir,
                    key_color,
                    &pts,
                    scene_center,
                    scene_radius,
                ) {
                    verts.push(BoneVertex { position: a, color });
                    verts.push(BoneVertex { position: b, color });
                }
            }
            if !verts.is_empty() {
                self.camera_gizmo_buf.write(ctx, &verts);
            }
            verts.len() as u32
        } else {
            0
        };

        let transform_gizmo_verts = if mode == DisplayMode::Studio
            && !clean_preview
            && let Some(sel) = scene.selected_object
            && let Some(obj) = scene.objects.get(sel)
            && obj.visible
        {
            let segs =
                transform_gizmo_segments(camera, obj.world_bounds(), scene.active_gizmo_axis);
            let mut verts = Vec::with_capacity(segs.len() * 2);
            for (a, b, color) in segs {
                verts.push(BoneVertex { position: a, color });
                verts.push(BoneVertex { position: b, color });
            }
            if !verts.is_empty() {
                self.transform_gizmo_buf.write(ctx, &verts);
            }
            verts.len() as u32
        } else {
            0
        };

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("3d workbench"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth.as_ref().unwrap().2,
                depth_ops: Some(wgpu::Operations {
                    // Reverse-Z: the far plane is zero, the near plane is one.
                    load: wgpu::LoadOp::Clear(0.),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        if self.model_count > 0 {
            pass.set_vertex_buffer(0, self.models.raw().slice(..));
            if draw_outline && opts.outline_width > 1e-5 {
                pass.set_pipeline(&self.outline);
                for draw in &self.draws {
                    pass.set_bind_group(1, self.materials.get(draw), &[]);
                    pass.draw(draw.vertices.clone(), 0..1);
                }
            }
            pass.set_pipeline(&self.solid);
            for draw in &self.draws {
                pass.set_bind_group(1, self.materials.get(draw), &[]);
                pass.draw(draw.vertices.clone(), 0..1);
            }
        }
        if mode == DisplayMode::Studio && !clean_preview {
            pass.set_pipeline(&self.grid);
            pass.draw(0..3, 0..1);
            if camera_gizmo_verts > 0 {
                pass.set_pipeline(&self.skeleton_depth);
                pass.set_vertex_buffer(0, self.camera_gizmo_buf.raw().slice(..));
                pass.draw(0..camera_gizmo_verts, 0..1);
            }
            if opts.show_bones && self.bone_vertex_count > 0 {
                pass.set_pipeline(if opts.bones_xray {
                    &self.skeleton_xray
                } else {
                    &self.skeleton_depth
                });
                pass.set_vertex_buffer(0, self.bones_buf.raw().slice(..));
                pass.draw(0..self.bone_vertex_count, 0..1);
            }
            if transform_gizmo_verts > 0 {
                pass.set_pipeline(&self.skeleton_xray);
                pass.set_vertex_buffer(0, self.transform_gizmo_buf.raw().slice(..));
                pass.draw(0..transform_gizmo_verts, 0..1);
            }
            if w >= 100 && h >= 100 {
                pass.set_pipeline(&self.gizmo);
                pass.draw(0..6, 0..1);
            }
        }
    }
}

#[cfg(test)]
mod tests;
