use avatar_asset::live2d::load_live2d_rig_from_path;
use avatar_core::live2d::{Live2DDeformState, Live2DFrameOutput, Live2DParams};
use avatar_render_engine::{EngineContext, FrameSurface, OffscreenTarget, wgpu};
use avatar_render_pipeline::Live2DRenderer;
use std::path::PathBuf;

/// Manually render head-pose contact sheets for any locally provided rig.
/// Run with LIVE2D_PREVIEW_RIG and LIVE2D_PREVIEW_DIR set.
#[test]
#[ignore = "requires a local character and GPU adapter"]
fn render_head_pose_previews() {
    let rig_path = PathBuf::from(std::env::var_os("LIVE2D_PREVIEW_RIG").expect("rig path"));
    let output = PathBuf::from(std::env::var_os("LIVE2D_PREVIEW_DIR").expect("output directory"));
    std::fs::create_dir_all(&output).expect("create preview directory");
    let mut rig = load_live2d_rig_from_path(&rig_path).expect("load local character");
    let instance = wgpu::Instance::default();
    let adapter =
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("GPU adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("GPU device");
    let ctx = EngineContext {
        device: &device,
        queue: &queue,
    };
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let (width, height) = (640, 512);
    let target = OffscreenTarget::new(&ctx, "head_pose", width, height, format, false);
    let surface = FrameSurface {
        target: &target.color_view,
        width,
        height,
        format,
    };
    let center = rig.manifest.head_pivot;
    let canvas_height = rig.manifest.canvas_height;
    let canvas_width = rig.manifest.canvas_width;
    let zoom = 3.5;
    let model_aspect = canvas_width / canvas_height;
    let viewport_aspect = width as f32 / height as f32;
    let pan = [
        -(center[0] / canvas_width * 2.0 - 1.0) * (model_aspect / viewport_aspect).min(1.0) * zoom,
        -(1.0 - (center[1] - canvas_height * 0.015) / canvas_height * 2.0)
            * (viewport_aspect / model_aspect).min(1.0)
            * zoom,
    ];
    let mut deformer = Live2DDeformState::new(rig.manifest);
    let mut renderer = Live2DRenderer::new(&ctx, format);
    renderer.upload_rig_consuming(
        &ctx,
        &mut rig.textures,
        deformer.static_indices(),
        deformer.static_wire_indices(),
    );
    let mut frame = Live2DFrameOutput::default();
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("head_pose_readback"),
        size: (width * height * 4) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    for (label, yaw, pitch, roll, body_yaw, gaze) in [
        ("neutral", 0.0, 0.0, 0.0, 0.0, 0.0),
        ("left", -18.0, 0.0, 0.0, -3.0, -0.7),
        ("right", 18.0, 0.0, 0.0, 3.0, 0.7),
        ("cursor_left", -18.0, 0.0, 0.0, -3.0, -0.3),
        ("cursor_right", 18.0, 0.0, 0.0, 3.0, 0.3),
        ("eyes_only_left", 0.0, 0.0, 0.0, 0.0, -0.7),
        ("eyes_only_right", 0.0, 0.0, 0.0, 0.0, 0.7),
        ("intentional_roll", 0.0, 0.0, 18.0, 0.0, 0.0),
        ("up", 0.0, 30.0, 0.0, 0.0, 0.0),
        ("down", 0.0, -30.0, 0.0, 0.0, 0.0),
        ("left_down", -30.0, -30.0, 0.0, 0.0, 0.0),
        ("right_up", 30.0, 30.0, 0.0, 0.0, 0.0),
        ("left_up_roll", -30.0, 30.0, -24.0, 0.0, 0.0),
        ("right_down_roll", 30.0, -30.0, 24.0, 0.0, 0.0),
    ] {
        let mut p = Live2DParams::default();
        p.set("ParamBreath", 0.0);
        p.set("ParamAngleX", yaw);
        p.set("ParamAngleY", pitch);
        p.set("ParamAngleZ", roll);
        p.set("ParamBodyAngleX", body_yaw);
        p.set("ParamEyeBallX", gaze);
        deformer.evaluate(&p, 0.0, true, &[], &mut frame);
        assert!(!frame.draw_items.is_empty());
        assert!(
            frame
                .vertices
                .iter()
                .all(|v| v.position.iter().all(|p| p.is_finite()))
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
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
            0,
            zoom,
            pan,
            0.0,
            [1.0; 4],
            false,
            true,
            &frame,
        );
        encoder.copy_texture_to_buffer(
            target.color_texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = device.poll(wgpu::PollType::wait_indefinitely());
        let mut rgba = slice.get_mapped_range().expect("map readback").to_vec();
        readback.unmap();
        for px in rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        image::save_buffer(
            output.join(format!("{label}.png")),
            &rgba,
            width,
            height,
            image::ColorType::Rgba8,
        )
        .expect("save preview");
    }
}
