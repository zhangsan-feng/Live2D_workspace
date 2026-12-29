//! Headless `wgpu` smoke test verifying `live2d.wgsl` compilation, clipping mask passes,
//! bangs shadow, lash-through-bangs, and wireframe overlay on a synthetic multi-part rig.

use std::path::PathBuf;

use avatar_asset::live2d::{LoadedLive2DRig, LoadedPartTexture, parse_rig_manifest_str};
use avatar_core::live2d::{Live2DDeformState, Live2DFrameOutput, Live2DParams};
use avatar_render_engine::{EngineContext, FrameSurface, OffscreenTarget, wgpu};
use avatar_render_pipeline::Live2DRenderer;

fn solid_tex(part_id: &str, w: u32, h: u32, rgba: [u8; 4]) -> LoadedPartTexture {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        data.extend_from_slice(&rgba);
    }
    LoadedPartTexture {
        part_id: part_id.to_owned(),
        width: w,
        height: h,
        rgba8_premul: data,
    }
}

#[test]
fn live2d_renderer_compiles_and_renders_clipped_multipass_frame() {
    let instance = wgpu::Instance::default();
    let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .ok()
    else {
        // Headless CI without GPU/WARP adapter skips gracefully.
        return;
    };

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("live2d_smoke_device"),
        ..Default::default()
    }))
    .expect("request wgpu device");

    let json = r#"{
        "schema": 2,
        "modelName": "smoke_live2d",
        "displayName": "Smoke",
        "canvasWidth": 512,
        "canvasHeight": 512,
        "headPivot": [256, 256],
        "neckPivot": [256, 360],
        "eyeLCenter": [300, 240],
        "eyeRCenter": [212, 240],
        "mouthCenter": [256, 300],
        "render": { "bangsShadow": { "alpha": 0.2, "offsetY": 8 } },
        "parts": [
            {
                "id": "face_base",
                "group": "face",
                "zIndex": 10,
                "pivot": [256, 256],
                "meshCols": 4,
                "meshRows": 4,
                "src": "./parts/face_base.png",
                "bounds": { "x": 128, "y": 128, "w": 256, "h": 256 }
            },
            {
                "id": "eye_L_sclera",
                "group": "eyes",
                "zIndex": 20,
                "pivot": [300, 240],
                "meshCols": 3,
                "meshRows": 3,
                "src": "./parts/sclera.png",
                "bounds": { "x": 270, "y": 215, "w": 60, "h": 50 }
            },
            {
                "id": "eye_L_iris",
                "group": "eyes",
                "zIndex": 25,
                "pivot": [300, 240],
                "clipBy": "eye_L_sclera",
                "meshCols": 3,
                "meshRows": 3,
                "src": "./parts/iris.png",
                "bounds": { "x": 280, "y": 220, "w": 40, "h": 40 }
            },
            {
                "id": "eye_L_lashes_upper",
                "group": "eyes",
                "zIndex": 30,
                "pivot": [300, 220],
                "meshCols": 3,
                "meshRows": 2,
                "src": "./parts/lash.png",
                "bounds": { "x": 270, "y": 210, "w": 60, "h": 16 }
            },
            {
                "id": "hair_bangs",
                "group": "hair",
                "zIndex": 40,
                "pivot": [256, 150],
                "meshCols": 4,
                "meshRows": 4,
                "src": "./parts/bangs.png",
                "bounds": { "x": 140, "y": 110, "w": 232, "h": 150 }
            }
        ]
    }"#;

    let manifest = parse_rig_manifest_str(json, "smoke").expect("parse manifest");
    let rig = LoadedLive2DRig {
        manifest: manifest.clone(),
        textures: vec![
            solid_tex("face_base", 8, 8, [245, 220, 200, 255]),
            solid_tex("eye_L_sclera", 8, 8, [255, 255, 255, 255]),
            solid_tex("eye_L_iris", 8, 8, [60, 120, 240, 255]),
            solid_tex("eye_L_lashes_upper", 8, 8, [40, 30, 50, 255]),
            solid_tex("hair_bangs", 8, 8, [180, 150, 220, 255]),
        ],
        source_path: PathBuf::from("smoke/rig.json"),
    };

    let ctx = EngineContext {
        device: &device,
        queue: &queue,
    };
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = OffscreenTarget::new(&ctx, "live2d_smoke_target", 128, 128, format, false);

    let mut deformer = Live2DDeformState::new(manifest);
    let mut renderer = Live2DRenderer::new(&ctx, format);
    renderer.upload_rig(
        &ctx,
        &rig,
        deformer.static_indices(),
        deformer.static_wire_indices(),
    );

    let mut params = Live2DParams::default();
    params.set("ParamAngleX", 12.0);
    params.set("ParamEyeBallX", 0.4);
    let mut frame = Live2DFrameOutput::default();
    deformer.evaluate(&params, 0.5, true, &[], &mut frame);
    assert_eq!(frame.draw_items.len(), 5);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("live2d_smoke_encoder"),
    });
    let surface = FrameSurface {
        target: &target.color_view,
        width: target.width,
        height: target.height,
        format,
    };
    renderer.render(
        &ctx,
        &mut encoder,
        &surface,
        wgpu::Color {
            r: 0.972,
            g: 0.976,
            b: 0.988,
            a: 1.0,
        },
        0, // WhiteGrid procedural background + character
        1.0,
        [0.0, 0.0],
        0.5,
        [1.0, 1.0, 1.0, 1.0],
        false,
        true,
        &frame,
    );

    // Read back rendered pixels to verify BOTH WhiteGrid background AND character pixels.
    let bytes_per_row = 128 * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("live2d_smoke_readback"),
        size: (bytes_per_row * 128) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.color_texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(128),
            },
        },
        wgpu::Extent3d {
            width: 128,
            height: 128,
            depth_or_array_layers: 1,
        },
    );

    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    let mapped = slice.get_mapped_range().expect("map readback");
    // Corner pixel (4, 4) should be the light WhiteGrid background (~248, 249, 252).
    let corner_idx = (4 * 128 + 4) * 4;
    let corner = &mapped[corner_idx..corner_idx + 4];
    assert!(
        corner[3] == 255 && corner[0] > 220 && corner[1] > 220 && corner[2] > 220,
        "expected WhiteGrid corner pixel, got BGRA={corner:?}"
    );
    // Center region should contain rendered character pixels distinct from the light background.
    let character_pixels = mapped
        .chunks_exact(4)
        .filter(|px| px[3] == 255 && (px[0] < 225 || px[1] < 225 || px[2] < 225))
        .count();
    assert!(
        character_pixels > 1000,
        "expected visible Live2D character pixels over WhiteGrid, got {character_pixels}"
    );
}

// An unloaded workspace must show only its procedural background (no prototype mesh).
#[test]
fn empty_workspace_renders_grid_without_character() {
    use avatar_core::SceneState;
    use avatar_render_engine::StageRenderer;
    use avatar_render_pipeline::{AvatarRenderPipeline, Live2DRigSlot};
    use std::sync::{Arc, Mutex};

    let instance = wgpu::Instance::default();
    let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
    else {
        eprintln!("Skipping empty workspace GPU check: no adapter");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = OffscreenTarget::new(&ctx, "empty_workspace", 128, 128, format, false);
    let surface = FrameSurface {
        target: &target.color_view,
        width: 128,
        height: 128,
        format,
    };
    let mut pipeline = AvatarRenderPipeline::new_with_live2d(
        Arc::new(Mutex::new(SceneState::default())),
        Arc::new(Mutex::new(Live2DRigSlot::default())),
    );
    pipeline.prepare(&ctx);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    pipeline.render(&ctx, &mut encoder, &surface, 1.0 / 60.0);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("empty_workspace_readback"),
        size: 128 * 128 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.color_texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(128 * 4),
                rows_per_image: Some(128),
            },
        },
        wgpu::Extent3d {
            width: 128,
            height: 128,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let pixels = slice.get_mapped_range().unwrap();
    assert!(
        pixels
            .chunks_exact(4)
            .all(|px| px[3] == 255 && px[..3].iter().all(|v| *v > 225))
    );
    assert_ne!(
        &pixels[..4],
        &pixels[(4 * 128 + 4) * 4..(4 * 128 + 4) * 4 + 4]
    );
    assert!(pipeline.frame_interval().is_none());
}

// A recreated native GPU viewport must reload the selected source after the
// initial renderer consumed (and released) the CPU texture payload.
#[test]
fn recreated_viewport_recovers_consumed_rig() {
    use avatar_asset::live2d::load_live2d_rig_from_path;
    use avatar_core::SceneState;
    use avatar_render_engine::StageRenderer;
    use avatar_render_pipeline::{AvatarRenderPipeline, Live2DRigSlot};
    use std::{
        fs,
        sync::{Arc, Mutex},
    };

    let instance = wgpu::Instance::default();
    let Some(adapter) =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()
    else {
        eprintln!("Skipping remount GPU check: no adapter");
        return;
    };
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let dir = std::env::temp_dir().join(format!("live2d_remount_{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rig.json");
    fs::write(
        &path,
        r#"{
        "schema": 2, "modelName": "remount", "displayName": "Remount",
        "canvasWidth": 512, "canvasHeight": 512,
        "parts": [{
            "id": "face_base", "group": "face", "zIndex": 1,
            "pivot": [256, 256], "meshCols": 2, "meshRows": 2,
            "src": "./face.png", "bounds": {"x":128,"y":128,"w":256,"h":256}
        }]
    }"#,
    )
    .unwrap();
    let png = dir.join("face.png");
    image::RgbaImage::from_pixel(16, 16, image::Rgba([40, 70, 180, 255]))
        .save(&png)
        .unwrap();
    let rig = load_live2d_rig_from_path(&path).unwrap();
    let slot = Arc::new(Mutex::new(Live2DRigSlot {
        revision: 1,
        source_path: Some(path.clone()),
        pending_rig: Some(rig),
        ..Default::default()
    }));
    let scene = Arc::new(Mutex::new(SceneState::default()));
    let ctx = EngineContext::new(&device, &queue);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = OffscreenTarget::new(&ctx, "remount", 128, 128, format, false);
    let surface = FrameSurface {
        target: &target.color_view,
        width: 128,
        height: 128,
        format,
    };
    let mut first = AvatarRenderPipeline::new_with_live2d(scene.clone(), slot.clone());
    first.prepare(&ctx);
    let mut encoder = device.create_command_encoder(&Default::default());
    first.render(&ctx, &mut encoder, &surface, 1.0 / 60.0);
    queue.submit(Some(encoder.finish()));
    assert!(slot.lock().unwrap().pending_rig.is_none());
    drop(first);

    let mut second = AvatarRenderPipeline::new_with_live2d(scene, slot.clone());
    second.prepare(&ctx);
    let mut encoder = device.create_command_encoder(&Default::default());
    second.render(&ctx, &mut encoder, &surface, 1.0 / 60.0);
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("remount readback"),
        size: 128 * 128 * 4,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.color_texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(512),
                rows_per_image: Some(128),
            },
        },
        wgpu::Extent3d {
            width: 128,
            height: 128,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    let pixels = slice.get_mapped_range().unwrap();
    assert!(
        pixels.chunks_exact(4).any(|px| px[0] > 100 && px[2] < 100),
        "the selected character must remain visible after recreating the GPU pipeline"
    );
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&png);
    let _ = fs::remove_dir(&dir);
}

#[test]
fn live2d_renderer_draws_cel_shaded_3d_hand_pixels() {
    use avatar_core::live2d::hand3d::{Hand3DPlacement, Hand3DSide};

    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
        ..Default::default()
    })) else {
        return;
    };
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("live2d_hand3d_smoke_device"),
        ..Default::default()
    }))
    .expect("request wgpu device");

    let json = r#"{
        "schema": 2,
        "modelName": "hand3d_smoke",
        "displayName": "Hand3D",
        "canvasWidth": 512,
        "canvasHeight": 512,
        "headPivot": [256, 256],
        "neckPivot": [256, 360],
        "eyeLCenter": [300, 240],
        "eyeRCenter": [212, 240],
        "mouthCenter": [256, 300],
        "parts": [
            {
                "id": "hand_R",
                "group": "arms",
                "zIndex": 10,
                "pivot": [40, 40],
                "meshCols": 2,
                "meshRows": 2,
                "src": "./parts/hand_R.png",
                "bounds": { "x": 8, "y": 8, "w": 80, "h": 80 }
            }
        ]
    }"#;
    let manifest = parse_rig_manifest_str(json, "hand3d").expect("parse manifest");
    // Place the 2D hand strip in the top-left corner with warm skin so we can verify
    // the 2D strip is completely replaced (top-left stays white) while the 3D hand renders center.
    let rig = LoadedLive2DRig {
        manifest: manifest.clone(),
        textures: vec![solid_tex("hand_R", 8, 8, [246, 212, 198, 255])],
        source_path: PathBuf::from("hand3d/rig.json"),
    };
    let ctx = EngineContext {
        device: &device,
        queue: &queue,
    };
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = OffscreenTarget::new(&ctx, "hand3d_smoke_target", 256, 256, format, false);

    let mut deformer = Live2DDeformState::new(manifest);
    let mut renderer = Live2DRenderer::new(&ctx, format);
    renderer.upload_rig(
        &ctx,
        &rig,
        deformer.static_indices(),
        deformer.static_wire_indices(),
    );

    let mut frame = Live2DFrameOutput::default();
    deformer.evaluate(&Live2DParams::default(), 0.25, true, &[], &mut frame);
    assert_eq!(frame.draw_items.len(), 1);
    assert_eq!(frame.draw_items[0].hand3d_side, Some(0));
    frame.hand3d[0] = Some(Hand3DPlacement {
        side: Hand3DSide::Right,
        wrist: [256.0, 390.0],
        dir: [0.0, -1.0],
        hand_len: 260.0,
        across_scale: 1.0,
        gesture: 4.0, // Peace sign
        arm_lift: 0.7,
        wrist_twist: 0.1,
        opacity: 1.0,
        blend: 1.0,
    });

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("hand3d_smoke_encoder"),
    });
    let surface = FrameSurface {
        target: &target.color_view,
        width: target.width,
        height: target.height,
        format,
    };
    renderer.render(
        &ctx,
        &mut encoder,
        &surface,
        wgpu::Color::WHITE,
        1, // solid clear background
        1.0,
        [0.0, 0.0],
        0.25,
        [1.0, 1.0, 1.0, 1.0],
        false,
        true,
        &frame,
    );

    let bytes_per_row = 256 * 4;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("hand3d_smoke_readback"),
        size: (bytes_per_row * 256) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        target.color_texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes_per_row),
                rows_per_image: Some(256),
            },
        },
        wgpu::Extent3d {
            width: 256,
            height: 256,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    let _ = device.poll(wgpu::PollType::wait_indefinitely());

    let mapped = slice.get_mapped_range().expect("map readback");
    // Top-left corner (where the replaced 2D hand_R bounds lived) must remain pure white.
    let corner_idx = (16 * 256 + 16) * 4;
    assert_eq!(
        &mapped[corner_idx..corner_idx + 4],
        &[255, 255, 255, 255],
        "replaced 2D hand strip in top-left corner must not be drawn"
    );
    // Bgra8Unorm -> px = [B, G, R, A]
    let mut warm_skin_px = 0usize;
    let mut ink_px = 0usize;
    for px in mapped.chunks_exact(4) {
        let (b, g, r) = (px[0], px[1], px[2]);
        if r > 200 && g > 150 && r > b.saturating_add(12) {
            warm_skin_px += 1;
        }
        if r < 195 && g < 160 && b < 160 {
            ink_px += 1;
        }
    }
    assert!(
        warm_skin_px > 500,
        "expected visible cel-shaded 3D hand skin pixels, got {warm_skin_px}"
    );
    assert!(
        ink_px > 60,
        "expected visible delicate anime ink outline pixels, got {ink_px}"
    );
}
