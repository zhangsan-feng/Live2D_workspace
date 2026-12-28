use super::streaming::Stream;
use avatar_render_engine::{EngineContext, GpuTexture, wgpu};
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct MaterialBindings {
    pub layout: wgpu::BindGroupLayout,
    fallback: wgpu::BindGroup,
    textures: HashMap<PathBuf, wgpu::BindGroup>,
    stream: Option<Stream<Option<wgpu::BindGroup>>>,
    in_flight: HashSet<PathBuf>,
    failed: bool,
}
pub(super) struct Draw {
    pub vertices: Range<u32>,
    pub albedo: Option<PathBuf>,
}
impl MaterialBindings {
    pub fn new(ctx: &EngineContext<'_>) -> Self {
        let layout = ctx
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("3d base color"),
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
        let white = GpuTexture::from_asset(ctx, &avatar_asset::default_white_albedo());
        let fallback = Self::bind(ctx, &layout, &white);
        Self {
            layout,
            fallback,
            textures: HashMap::new(),
            stream: None,
            in_flight: HashSet::new(),
            failed: false,
        }
    }
    fn bind(
        ctx: &EngineContext<'_>,
        layout: &wgpu::BindGroupLayout,
        tex: &GpuTexture,
    ) -> wgpu::BindGroup {
        ctx.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("3d albedo binding"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&tex.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&tex.sampler),
                },
            ],
        })
    }
    fn load(
        ctx: &EngineContext<'_>,
        layout: &wgpu::BindGroupLayout,
        path: &Path,
    ) -> Option<wgpu::BindGroup> {
        let asset = avatar_asset::texture::load_model_albedo(path).ok()?;
        let limit = ctx.device.limits().max_texture_dimension_2d;
        if asset.width > limit || asset.height > limit {
            return None;
        }
        let texture = GpuTexture::from_asset_mipmapped(ctx, &asset);
        Some(Self::bind(ctx, layout, &texture))
    }

    pub fn start_streaming(&mut self, ctx: &EngineContext<'_>, wake: Arc<dyn Fn() + Send + Sync>) {
        let device = ctx.device.clone();
        let queue = ctx.queue.clone();
        let layout = self.layout.clone();
        match Stream::new(
            move |path| {
                let ctx = EngineContext::new(&device, &queue);
                Self::load(&ctx, &layout, &path)
            },
            wake,
        ) {
            Ok(stream) => self.stream = Some(stream),
            Err(error) => {
                log::error!("Could not start material loader: {error}");
                self.failed = true;
            }
        }
    }

    pub fn sync(&mut self, ctx: &EngineContext<'_>, draws: &[Draw]) {
        let mut needed = HashSet::new();
        let mut ordered = Vec::new();
        for path in draws.iter().filter_map(|d| d.albedo.as_ref()) {
            if needed.insert(path.clone()) {
                ordered.push(path.clone());
            }
        }
        self.textures.retain(|path, _| needed.contains(path));
        if self.failed {
            return;
        }
        if let Some(stream) = &mut self.stream {
            if self.in_flight.iter().any(|path| !needed.contains(path)) {
                stream.invalidate();
                self.in_flight.clear();
            }
            let mut to_queue = Vec::new();
            for path in ordered {
                if self.textures.contains_key(&path) || self.in_flight.contains(&path) {
                    continue;
                }
                self.in_flight.insert(path.clone());
                to_queue.push(path);
            }
            if !to_queue.is_empty() && stream.enqueue(to_queue).is_err() {
                self.mark_failed();
            }
        } else {
            // Offline captures have no event loop and require a complete first frame.
            for path in ordered {
                if self.textures.contains_key(&path) {
                    continue;
                }
                let binding =
                    Self::load(ctx, &self.layout, &path).unwrap_or_else(|| self.fallback.clone());
                self.textures.insert(path, binding);
            }
        }
    }

    pub fn receive(&mut self) {
        let Some(stream) = &mut self.stream else {
            return;
        };
        match stream.drain() {
            Ok(batch) => {
                for (path, binding) in batch {
                    self.in_flight.remove(&path);
                    if binding.is_none() {
                        log::warn!("Could not load 3D texture {}", path.display());
                    }
                    self.textures
                        .insert(path, binding.unwrap_or_else(|| self.fallback.clone()));
                }
            }
            Err(()) => self.mark_failed(),
        }
    }

    fn mark_failed(&mut self) {
        log::error!("3D material worker stopped");
        self.failed = true;
        self.stream = None;
        self.in_flight.clear();
    }

    pub fn get(&self, draw: &Draw) -> &wgpu::BindGroup {
        draw.albedo
            .as_ref()
            .and_then(|p| self.textures.get(p))
            .unwrap_or(&self.fallback)
    }
}
