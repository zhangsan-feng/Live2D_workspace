use super::*;
use avatar_core::scene3d::OrbitCamera;
use avatar_render_engine::OffscreenTarget;
use std::path::{Path, PathBuf};

const WIDTH: u32 = 1280;
const HEIGHT: u32 = 704;
const BACKGROUND: [u8; 4] = [48, 48, 51, 255];

fn capture(
    ctx: &EngineContext<'_>,
    pipeline: &mut Pipeline3D,
    target: &OffscreenTarget,
    readback: &wgpu::Buffer,
    scene: &Scene3D,
    mode: DisplayMode,
) -> Vec<u8> {
    let surface = FrameSurface {
        target: &target.color_view,
        width: WIDTH,
        height: HEIGHT,
        format: target.format,
    };
    let mut encoder = ctx.device.create_command_encoder(&Default::default());
    pipeline.render(
        ctx,
        &mut encoder,
        &surface,
        wgpu::Color {
            r: 0.19,
            g: 0.19,
            b: 0.20,
            a: 1.0,
        },
        &LightUniforms::default(),
        scene,
        mode,
    );
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: &target.color_texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH * 4),
                rows_per_image: Some(HEIGHT),
            },
        },
        wgpu::Extent3d {
            width: WIDTH,
            height: HEIGHT,
            depth_or_array_layers: 1,
        },
    );
    ctx.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        tx.send(result).unwrap();
    });
    ctx.device
        .poll(wgpu::PollType::wait_indefinitely())
        .unwrap();
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range().unwrap().to_vec();
    readback.unmap();
    data
}

fn first_pmx(path: &Path) -> Option<PathBuf> {
    for entry in std::fs::read_dir(path).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = first_pmx(&path) {
                return Some(found);
            }
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pmx"))
        {
            return Some(path);
        }
    }
    None
}

/// Run explicitly on a GPU-equipped machine to validate WGSL and depth/bindings.
#[test]
#[ignore = "requires a working GPU adapter"]
fn renders_adaptive_grid_and_local_model() {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = OffscreenTarget::new(&ctx, "3d smoke target", WIDTH, HEIGHT, format, false);
    let mut pipeline = Pipeline3D::new(&ctx, format);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("3d smoke readback"),
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut scene = Scene3D::default();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/3D/Daniya_MMD");
    if let Some(path) = first_pmx(&root) {
        scene
            .insert(avatar_asset::model3d::load_model(&path).unwrap())
            .unwrap();
    }
    let framed_camera = scene.camera;
    // Model preview, zoomed out/in, a rotated camera, and aligned views.
    let cases = [
        (
            1.0,
            framed_camera.yaw,
            framed_camera.pitch,
            false,
            DisplayMode::Studio,
            "preview",
        ),
        (
            0.22,
            framed_camera.yaw,
            framed_camera.pitch,
            false,
            DisplayMode::Studio,
            "close",
        ),
        (
            7.0,
            framed_camera.yaw,
            framed_camera.pitch,
            false,
            DisplayMode::Studio,
            "far",
        ),
        (1.0, 0.85, 0.65, false, DisplayMode::Studio, "orbit"),
        // Match the reference's steeper viewing angle and fourfold zoom-out.
        (
            3.0,
            -0.45,
            0.78,
            false,
            DisplayMode::Studio,
            "reference-near",
        ),
        (
            12.0,
            -0.45,
            0.78,
            false,
            DisplayMode::Studio,
            "reference-far",
        ),
        (
            1.0,
            -std::f32::consts::FRAC_PI_2,
            0.0,
            true,
            DisplayMode::Studio,
            "front",
        ),
        (1.0, 0.0, 0.0, true, DisplayMode::Studio, "side"),
        (
            1.0,
            framed_camera.yaw,
            framed_camera.pitch,
            false,
            DisplayMode::Broadcast,
            "broadcast",
        ),
    ];
    for (zoom, yaw, pitch, orthographic, mode, label) in cases {
        scene.camera = framed_camera;
        scene.camera.distance *= zoom;
        scene.camera.yaw = yaw;
        scene.camera.pitch = pitch;
        scene.camera.orthographic = orthographic;
        let data = capture(&ctx, &mut pipeline, &target, &readback, &scene, mode);
        if mode == DisplayMode::Studio || !scene.objects.is_empty() {
            assert!(data.chunks_exact(4).filter(|p| *p != BACKGROUND).count() > 1000);
        }
        // The gizmo occupies the upper-right 88 px square, has stand-out
        // colored endpoint discs and must be absent in broadcast mode.
        let mut colors = [0usize; 3];
        for y in 4..94 {
            for x in WIDTH as usize - 94..WIDTH as usize - 4 {
                let p = &data[(y * WIDTH as usize + x) * 4..][..4];
                if p[0] > 145 && p[0] > p[1].saturating_add(55) && p[0] > p[2].saturating_add(45) {
                    colors[0] += 1;
                }
                if p[1] > 145 && p[1] > p[0].saturating_add(35) && p[1] > p[2].saturating_add(55) {
                    colors[1] += 1;
                }
                if p[2] > 145 && p[2] > p[0].saturating_add(55) && p[2] > p[1].saturating_add(30) {
                    colors[2] += 1;
                }
            }
        }
        if mode == DisplayMode::Studio {
            assert!(
                colors.iter().all(|n| *n > 15),
                "{label}: missing axis colors {colors:?}"
            );
        } else {
            assert!(
                colors.iter().all(|n| *n < 15),
                "gizmo leaked into broadcast: {colors:?}"
            );
        }
        if let Some(path) = std::env::var_os("AVATAR_GPU_SMOKE_PNG") {
            let path = PathBuf::from(path);
            let output = if label == "preview" {
                path
            } else {
                path.with_file_name(format!("grid-{label}.png"))
            };
            image::save_buffer(output, &data, WIDTH, HEIGHT, image::ColorType::Rgba8).unwrap();
        }
    }
    // Isolate world-space LOD in a top-aligned empty scene. Unlike the
    // perspective floor, orthographic views must show sub-unit subdivisions.
    let mut grid_scene = Scene3D::default();
    grid_scene.camera.target = [0.; 3];
    grid_scene.camera.yaw = -std::f32::consts::FRAC_PI_2;
    grid_scene.camera.pitch = 1.569;
    let mut measurements = Vec::new();
    for ortho in [false, true] {
        grid_scene.camera.orthographic = ortho;
        grid_scene.camera.distance = HEIGHT as f32 * 0.5 * 2.4142136 / 320.0;
        let data = capture(
            &ctx,
            &mut pipeline,
            &target,
            &readback,
            &grid_scene,
            DisplayMode::Studio,
        );
        let y = (HEIGHT as f32 * 0.5 - 0.233 * 320.0).round() as usize;
        let contrast = |world_x: f32| {
            let x = (WIDTH as f32 * 0.5 + world_x * 320.0).round() as usize;
            (x - 2..=x + 2)
                .map(|px| data[(y * WIDTH as usize + px) * 4].saturating_sub(BACKGROUND[0]))
                .max()
                .unwrap()
        };
        measurements.push((contrast(0.1), contrast(1.0)));
        if let Some(path) = std::env::var_os("AVATAR_GPU_SMOKE_PNG") {
            let name = if ortho {
                "grid-ortho-subunits.png"
            } else {
                "grid-perspective-units.png"
            };
            image::save_buffer(
                PathBuf::from(path).with_file_name(name),
                &data,
                WIDTH,
                HEIGHT,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
    let [(persp_minor, persp_unit), (ortho_minor, ortho_unit)] = measurements[..] else {
        unreachable!()
    };
    eprintln!(
        "perspective subunit/unit contrast: {persp_minor}/{persp_unit}; ortho: {ortho_minor}/{ortho_unit}"
    );
    assert!(
        persp_minor <= 2 && persp_unit > 5,
        "perspective floor must not add subunit lines"
    );
    assert!(
        ortho_minor > 5 && ortho_unit > 5,
        "orthographic grid must allow subunits"
    );

    // At known pixel scales, the same unit line gradually disappears but
    // the ten-unit line remains. This tests actual shader output, not a
    // duplicate of the LOD formula on CPU.
    grid_scene.camera.orthographic = true;
    let mut measurements = Vec::new();
    for pixels_per_unit in [32.0f32, 8.0, 2.0] {
        grid_scene.camera.distance = HEIGHT as f32 * 0.5 * 2.4142136 / pixels_per_unit;
        let data = capture(
            &ctx,
            &mut pipeline,
            &target,
            &readback,
            &grid_scene,
            DisplayMode::Studio,
        );
        let y = (HEIGHT as f32 * 0.5 - 2.33 * pixels_per_unit).round() as usize;
        let line_contrast = |world_x: f32| {
            let x = (WIDTH as f32 * 0.5 + world_x * pixels_per_unit).round() as usize;
            (x - 1..=x + 1)
                .map(|px| data[(y * WIDTH as usize + px) * 4].saturating_sub(BACKGROUND[0]))
                .max()
                .unwrap()
        };
        measurements.push((line_contrast(3.0), line_contrast(10.0)));
    }
    let [
        (near_fine, near_major),
        (middle_fine, middle_major),
        (far_fine, far_major),
    ] = measurements[..]
    else {
        unreachable!()
    };
    eprintln!(
        "grid unit/ten-unit contrast: near {near_fine}/{near_major}, middle {middle_fine}/{middle_major}, far {far_fine}/{far_major}"
    );
    assert!(near_fine > 5 && middle_fine < near_fine);
    assert!(far_fine <= 2);
    assert!(near_major > near_fine && middle_major > middle_fine && far_major > 5);
}

#[test]
#[ignore = "requires a working GPU adapter and local Daniya PMX model"]
fn renders_daniya_toon2d_outline_bones_and_preview() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/3D/Daniya_MMD");
    let Some(pmx_path) = first_pmx(&root) else {
        return;
    };
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = OffscreenTarget::new(&ctx, "daniya 3d2d target", WIDTH, HEIGHT, format, false);
    let mut pipeline = Pipeline3D::new(&ctx, format);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("daniya readback"),
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });

    let mut scene = Scene3D::default();
    let model = avatar_asset::model3d::load_model(&pmx_path).unwrap();
    assert!(!model.bones.is_empty());
    scene.insert(model).unwrap();
    // Face Daniya front-3/4 angle so face, hair, and outfit are clearly visible.
    scene.camera.yaw = -std::f32::consts::FRAC_PI_2 + 0.22;
    scene.camera.pitch = 0.08;
    scene.camera.distance *= 0.82;

    let default_lights = crate::lighting::pack_light_rig(&avatar_core::LightRig::default());
    let render_and_dump = |pipeline: &mut Pipeline3D,
                           scene: &Scene3D,
                           clear: wgpu::Color,
                           file_name: &str|
     -> Vec<u8> {
        let surface = FrameSurface {
            target: &target.color_view,
            width: WIDTH,
            height: HEIGHT,
            format: target.format,
        };
        let mut encoder = ctx.device.create_command_encoder(&Default::default());
        pipeline.render(
            &ctx,
            &mut encoder,
            &surface,
            clear,
            &default_lights,
            scene,
            DisplayMode::Studio,
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(WIDTH * 4),
                    rows_per_image: Some(HEIGHT),
                },
            },
            wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
        );
        ctx.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
        ctx.device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range().unwrap().to_vec();
        readback.unmap();
        if let Ok(out_dir) = std::env::var("DANIYA_OUT_DIR") {
            let _ = std::fs::create_dir_all(&out_dir);
            image::save_buffer(
                Path::new(&out_dir).join(file_name),
                &data,
                WIDTH,
                HEIGHT,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
        data
    };

    let dark_clear = wgpu::Color {
        r: 0.19,
        g: 0.19,
        b: 0.20,
        a: 1.0,
    };
    let paper_clear = wgpu::Color {
        r: 0.94,
        g: 0.95,
        b: 0.98,
        a: 1.0,
    };

    // 1. Default FollowViewport mode: right-panel render_preview_2d mirrors the user's 3D viewport angle.
    scene.render_options.shading = ShadingStyle3D::Toon2D;
    scene.render_options.outline_enabled = true;
    scene.render_options.preview_camera_source =
        avatar_core::scene3d::PreviewCameraSource3D::FollowViewport;
    scene.camera.yaw = -std::f32::consts::FRAC_PI_2 + 0.72;
    scene.camera.pitch = 0.22;
    let toon_img = render_and_dump(&mut pipeline, &scene, dark_clear, "daniya_toon2d.png");

    // Front-facing zoom-out checks the fine hair and layered outfit at small pixel scales.
    let saved_camera = scene.camera;
    scene.camera.yaw = -std::f32::consts::FRAC_PI_2;
    scene.camera.pitch = 0.0;
    scene.camera.distance *= 1.65;
    let remote = render_and_dump(&mut pipeline, &scene, dark_clear, "daniya_distant.png");
    scene.render_options.outline_enabled = false;
    let remote_no_outline = render_and_dump(
        &mut pipeline,
        &scene,
        dark_clear,
        "daniya_distant_no_outline.png",
    );
    assert_ne!(remote, remote_no_outline);
    scene.render_options.outline_enabled = true;
    scene.camera = saved_camera;

    // Embedded preview pass in FollowViewport mode renders the exact same viewport angle cleanly.
    let render_preview_and_dump =
        |pipeline: &mut Pipeline3D, scene: &Scene3D, file_name: &str| -> Vec<u8> {
            let surface = FrameSurface {
                target: &target.color_view,
                width: WIDTH,
                height: HEIGHT,
                format: target.format,
            };
            let mut encoder = ctx.device.create_command_encoder(&Default::default());
            pipeline.render_preview_2d(
                &ctx,
                &mut encoder,
                &surface,
                paper_clear,
                &default_lights,
                scene,
            );
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &target.color_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(WIDTH * 4),
                        rows_per_image: Some(HEIGHT),
                    },
                },
                wgpu::Extent3d {
                    width: WIDTH,
                    height: HEIGHT,
                    depth_or_array_layers: 1,
                },
            );
            ctx.queue.submit([encoder.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            let slice = readback.slice(..);
            slice.map_async(wgpu::MapMode::Read, move |r| tx.send(r).unwrap());
            ctx.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            rx.recv().unwrap().unwrap();
            let data = slice.get_mapped_range().unwrap().to_vec();
            readback.unmap();
            if let Ok(out_dir) = std::env::var("DANIYA_OUT_DIR") {
                let _ = std::fs::create_dir_all(&out_dir);
                image::save_buffer(
                    Path::new(&out_dir).join(file_name),
                    &data,
                    WIDTH,
                    HEIGHT,
                    image::ColorType::Rgba8,
                )
                .unwrap();
            }
            data
        };

    let follow_preview =
        render_preview_and_dump(&mut pipeline, &scene, "daniya_preview_follow.png");
    assert_ne!(toon_img, follow_preview);

    // 2. CustomCamera mode: main 3D editor shows golden camera frustum, preview renders custom UpperBody camera.
    scene.render_options.preview_camera_source =
        avatar_core::scene3d::PreviewCameraSource3D::CustomCamera;
    scene.render_options.show_camera_gizmo = true;
    scene.apply_render_camera_framing(avatar_core::scene3d::CameraFraming3D::UpperBody);
    let custom_editor = render_and_dump(
        &mut pipeline,
        &scene,
        dark_clear,
        "daniya_custom_editor.png",
    );
    let custom_preview =
        render_preview_and_dump(&mut pipeline, &scene, "daniya_preview_custom.png");
    assert_ne!(follow_preview, custom_preview);
    assert_ne!(toon_img, custom_editor);

    // 3. Skeleton X-Ray + Posed head/arm bones
    scene.render_options.preview_2d_mode = false;
    scene.render_options.show_bones = true;
    scene.render_options.bones_xray = true;
    if let Some(obj) = scene.objects.first_mut() {
        let head = obj
            .model
            .bones
            .iter()
            .position(|b| {
                b.name.contains("頭")
                    || b.name.contains("头")
                    || b.name_en.eq_ignore_ascii_case("head")
            })
            .unwrap_or(0);
        obj.selected_bone = Some(head);
        obj.bone_rotations_deg.insert(head, [12.0, -18.0, 10.0]);
    }
    scene.bump_revision();
    let bones_img = render_and_dump(&mut pipeline, &scene, dark_clear, "daniya_bones_posed.png");
    assert_ne!(toon_img, bones_img);
}

/// Two almost coincident surfaces must remain ordered at a distant camera.
#[test]
#[ignore = "requires a working GPU adapter"]
fn distant_surfaces_keep_depth_order() {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = OffscreenTarget::new(&ctx, "reverse-z target", WIDTH, HEIGHT, format, false);
    let mut pipeline = Pipeline3D::new(&ctx, format);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("reverse-z readback"),
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut vertices = Vec::new();
    for (y, color) in [(-0.0001, [1., 0., 0.]), (0., [0., 1., 0.])] {
        for (x, z) in [(-1., -1.), (1., -1.), (0., 1.)] {
            vertices.push(MeshVertex3D {
                position: [x, y, z],
                normal: [0., -1., 0.],
                color,
                uv: [0.; 2],
            });
        }
    }
    let mut scene = Scene3D::default();
    scene
        .insert(avatar_core::scene3d::Model3D::new("depth layers".into(), vertices).unwrap())
        .unwrap();
    scene.camera = OrbitCamera {
        target: [0.; 3],
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: 0.,
        distance: 12.,
        orthographic: false,
    };
    scene.render_options.outline_enabled = false;
    scene.render_options.shading = ShadingStyle3D::FlatUnlit;
    let data = capture(
        &ctx,
        &mut pipeline,
        &target,
        &readback,
        &scene,
        DisplayMode::Broadcast,
    );
    let center = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
    let pixel = &data[center..center + 4];
    assert!(
        pixel[0] > 240 && pixel[1] < 10,
        "far layer overwrote near layer: {pixel:?}"
    );
}

#[test]
#[ignore = "requires a working GPU adapter"]
fn streamed_texture_replaces_fallback_without_scene_revision() {
    use std::sync::{Arc, mpsc};
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let target = OffscreenTarget::new(&ctx, "stream target", WIDTH, HEIGHT, format, false);
    let mut pipeline = Pipeline3D::new(&ctx, format);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stream readback"),
        size: u64::from(WIDTH * HEIGHT * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let (wake, frames) = mpsc::channel();
    pipeline.stream_materials(
        &ctx,
        Arc::new(move || {
            let _ = wake.send(std::thread::current().id());
        }),
    );
    let path = std::env::temp_dir().join(format!("avatar-stream-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 255, 0, 255]))
        .save(&path)
        .unwrap();
    let vertices = [(-1., -1.), (1., -1.), (0., 1.)].map(|(x, z)| MeshVertex3D {
        position: [x, 0., z],
        normal: [0., -1., 0.],
        color: [1.; 3],
        uv: [0.5; 2],
    });
    let mut model = avatar_core::scene3d::Model3D::new("stream".into(), vertices.to_vec()).unwrap();
    model.materials[0].albedo = Some(path.clone());
    let mut scene = Scene3D::default();
    scene.insert(model).unwrap();
    scene.camera = OrbitCamera {
        target: [0.; 3],
        yaw: -std::f32::consts::FRAC_PI_2,
        pitch: 0.,
        distance: 4.,
        orthographic: false,
    };
    scene.render_options.outline_enabled = false;
    scene.render_options.shading = ShadingStyle3D::FlatUnlit;
    let frame = |p: &mut Pipeline3D| {
        let data = capture(&ctx, p, &target, &readback, &scene, DisplayMode::Broadcast);
        let center = ((HEIGHT / 2 * WIDTH + WIDTH / 2) * 4) as usize;
        data[center..center + 3].to_vec()
    };
    assert_eq!(frame(&mut pipeline), [255, 255, 255]);
    let worker = frames
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert_ne!(worker, std::thread::current().id());
    std::fs::remove_file(path).unwrap();
    assert_eq!(frame(&mut pipeline), [0, 255, 0]);
    assert_eq!(frame(&mut pipeline), [0, 255, 0]);
    assert!(frames.try_recv().is_err());
}
