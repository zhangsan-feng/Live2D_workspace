use avatar_asset::live2d::load_live2d_rig_from_path;
use avatar_core::live2d::{Live2DDeformState, Live2DFrameOutput, Live2DParams};
use avatar_render_engine::{EngineContext, FrameSurface, OffscreenTarget, wgpu};
use avatar_render_pipeline::Live2DRenderer;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

/// Opt-in local performance probe; no independent application entry point.
/// Measures rendering without the NSH window/compositor or animation stepper.
#[test]
#[ignore = "requires a local rig and GPU adapter"]
fn local_frame_budget() {
    let path = PathBuf::from(std::env::var_os("AVATAR_BENCH_RIG").expect("AVATAR_BENCH_RIG"));
    let mut rig = load_live2d_rig_from_path(&path).expect("load rig");
    let mut deform = Live2DDeformState::new(rig.manifest);
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .expect("GPU adapter");
    println!("Adapter: {:?}", adapter.get_info());
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("GPU device");
    let ctx = EngineContext::new(&device, &queue);
    let (width, height) = (900, 800);
    let format = wgpu::TextureFormat::Bgra8Unorm;
    let target = OffscreenTarget::new(&ctx, "frame_budget", width, height, format, false);
    let surface = FrameSurface {
        target: &target.color_view,
        width,
        height,
        format,
    };
    let mut renderer = Live2DRenderer::new(&ctx, format);
    renderer.upload_rig_consuming(
        &ctx,
        &mut rig.textures,
        deform.static_indices(),
        deform.static_wire_indices(),
    );
    let mut deform_time = Duration::ZERO;
    let mut encode_time = Duration::ZERO;
    let mut submit_time = Duration::ZERO;
    let mut total_time = Duration::ZERO;
    const WARMUP: u32 = 12;
    const FRAMES: u32 = 90;
    for i in 0..WARMUP + FRAMES {
        let t = i as f32 / 120.0;
        params.set("ParamAngleX", (t * 5.0).sin() * 20.0);
        params.set("ParamAngleY", (t * 3.0).cos() * 12.0);
        params.set("ParamEyeBallX", (t * 5.0).sin() * 0.8);
        let a = Instant::now();
        deform.evaluate(&params, t, true, &[], &mut frame);
        let b = Instant::now();
        let mut encoder = device.create_command_encoder(&Default::default());
        renderer.render(
            &ctx,
            &mut encoder,
            &surface,
            wgpu::Color::WHITE,
            0,
            2.2,
            [0.0, -0.5],
            t,
            [1.0; 4],
            false,
            true,
            &frame,
        );
        let c = Instant::now();
        queue.submit(Some(encoder.finish()));
        let d = Instant::now();
        // Deliberately serialized: GPU completion wait includes queue/driver latency,
        // and is not the same thing as isolated GPU shader execution time.
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("GPU completion");
        let e = Instant::now();
        if i >= WARMUP {
            deform_time += b - a;
            encode_time += c - b;
            submit_time += d - c;
            total_time += e - a;
        }
    }
    let mean = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(FRAMES);
    println!(
        "Frame budget: {width}x{height}, zoom 220%, {FRAMES} frames, {} vertices, {} draw items",
        frame.vertices.len(),
        frame.draw_items.len()
    );
    println!(
        "mean ms: deform={:.3}, encode={:.3}, submit={:.3}, serialized_total={:.3}, serialized_fps={:.1}",
        mean(deform_time),
        mean(encode_time),
        mean(submit_time),
        mean(total_time),
        1000.0 / mean(total_time)
    );
    assert!(!frame.draw_items.is_empty());
}
