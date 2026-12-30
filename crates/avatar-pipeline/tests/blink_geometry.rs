use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::live2d::{Live2DDeformState, Live2DFrameOutput, params::Live2DParams};
use std::path::Path;
fn path() -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/Live2D");
    for folder in root.read_dir().unwrap().flatten() {
        for model in folder.path().read_dir().into_iter().flatten().flatten() {
            if model.file_name().to_string_lossy().starts_with("048bd674") {
                return model
                    .path()
                    .read_dir()
                    .unwrap()
                    .flatten()
                    .map(|f| f.path().join("package/model/rig.json"))
                    .find(|p| p.exists())
                    .unwrap();
            }
        }
    }
    panic!("missing fixture")
}
#[test]
fn legacy() {
    let mut source: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path()).unwrap()).unwrap();
    // Exercise the legacy eyelid path without the optional M1/M2 configuration.
    source["faceTurn"].as_object_mut().unwrap().remove("version");
    for part in source["parts"].as_array_mut().unwrap() {
        let part = part.as_object_mut().unwrap();
        part.remove("hairMode");
        part.remove("strand");
        part.remove("depth");
        part.remove("zShiftByAngleX");
    }
    let render = source["render"].as_object_mut().unwrap();
    render.remove("eyeLids");
    render.remove("reboundProfile");
    let manifest = parse_rig_manifest_str(&source.to_string(), "test").unwrap();
    assert!(manifest.render.eye_lids.is_none());
    assert_eq!(manifest.render.rebound_profile, Default::default());
    let mut state = Live2DDeformState::new(manifest);
    let mut frame = Live2DFrameOutput::default();
    let mut values = vec![];
    for i in 0..=10 {
        let mut p = Live2DParams::default();
        let o = i as f32 / 10.;
        p.apply_patch(&[
            ("ParamEyeLOpen", o),
            ("ParamEyeROpen", 1. - o),
            ("ParamEyeLSmile", o),
            ("ParamAngleX", 30. * o - 15.),
            ("ParamAngleY", 10. * o),
        ]);
        state.evaluate(&p, o, true, &[], &mut frame);
        for v in &frame.vertices {
            for x in v.position {
                values.extend(x.to_le_bytes());
            }
        }
    }
    // FNV-1a of 11 full meshes, including the corrected legacy head and neck placement.
    let hash = values.iter().fold(0xcbf29ce484222325_u64, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(1099511628211)
    });
    assert_eq!(hash, 0xf787d21d1e9c0030);
    println!("legacy vertex drift 0 px, {} vertices", values.len() / 8);
}

use avatar_asset::live2d::{load_live2d_rig_from_path, loader::LoadedPartTexture};
use avatar_core::live2d::deformer::Live2DVertex;

fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn ink(texture: &LoadedPartTexture, vertices: &[Live2DVertex], indices: &[u32]) -> Vec<[f32; 2]> {
    let mut points = vec![];
    for x in 0..texture.width {
        let mut sum = 0.;
        let mut total = 0.;
        for y in 0..texture.height {
            let i = 4 * (x + y * texture.width) as usize;
            let p = &texture.rgba8_premul[i..i + 4];
            if p[3] > 100 && (p[0] as f32) < 0.4 * p[3] as f32 {
                sum += y as f32 + 0.5;
                total += 1.;
            }
        }
        if total == 0. {
            continue;
        }
        let uv = [
            (x as f32 + 0.5) / texture.width as f32,
            sum / total / texture.height as f32,
        ];
        for tri in indices.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| vertices[i as usize]);
            let area = cross(a.uv, b.uv, c.uv);
            let u = cross(uv, b.uv, c.uv) / area;
            let v = cross(a.uv, uv, c.uv) / area;
            let w = 1. - u - v;
            if u.min(v).min(w) >= -0.0001 {
                points.push(std::array::from_fn(|i| {
                    u * a.position[i] + v * b.position[i] + w * c.position[i]
                }));
                break;
            }
        }
    }
    points
}

fn height(points: &[[f32; 2]], x: f32) -> Option<f32> {
    points.windows(2).find_map(|p| {
        let t = (x - p[0][0]) / (p[1][0] - p[0][0]);
        (0.0..=1.0)
            .contains(&t)
            .then(|| p[0][1] + t * (p[1][1] - p[0][1]))
    })
}

#[test]
fn scan() {
    let asset = load_live2d_rig_from_path(path()).unwrap();
    let mut state = Live2DDeformState::new(asset.manifest);
    let mut frame = Live2DFrameOutput::default();
    let mut errors = vec![];
    let mut worst_p95 = 0_f32;
    let mut flips = 0;
    let mut closed_area = 0_f32;
    let mut triangles = 0;
    let mut leak = 0;
    let mut coverage = vec![];
    for smile in [0., 0.5, 1.] {
        for step in 0..=50 {
            let o = step as f32 * 0.02;
            let mut p = Live2DParams::default();
            p.apply_patch(&[
                ("ParamEyeLOpen", o),
                ("ParamEyeROpen", o),
                ("ParamEyeLSmile", smile),
                ("ParamEyeRSmile", smile),
                ("ParamEyeStarry", 1.),
            ]);
            state.evaluate(&p, 0., true, &[], &mut frame);
            for side in ["L", "R"] {
                let prefix = format!("eye_{side}_");
                let mut pair = vec![];
                let mut raster = vec![0.; 160 * 100 * 16];
                if step == 0 {
                    let sclera = state
                        .manifest()
                        .parts
                        .iter()
                        .position(|part| part.id == format!("{prefix}sclera"))
                        .unwrap();
                    let mut open = Live2DFrameOutput::default();
                    state.evaluate(&Live2DParams::default(), 0., true, &[], &mut open);
                    let mask = open
                        .draw_items
                        .iter()
                        .find(|item| item.part_index == sclera)
                        .unwrap();
                    let start = mask.index_start as usize;
                    for tri in state.static_indices()[start..start + mask.index_count as usize]
                        .chunks_exact(3)
                    {
                        let [a, b, c] =
                            [tri[0], tri[1], tri[2]].map(|i| frame.vertices[i as usize].position);
                        closed_area += cross(a, b, c).abs() * 0.5;
                    }
                }
                for draw in &frame.draw_items {
                    let id = &state.manifest().parts[draw.part_index].id;
                    if !id.starts_with(&prefix) {
                        continue;
                    }
                    if step == 0
                        && (id.contains("iris")
                            || id.contains("highlight")
                            || id.contains("starry")
                            || id.contains("sclera"))
                    {
                        leak += 1;
                    }
                    let start = draw.index_start as usize;
                    let indices = &state.static_indices()[start..start + draw.index_count as usize];
                    for tri in indices.chunks_exact(3) {
                        let [a, b, c] =
                            [tri[0], tri[1], tri[2]].map(|i| frame.vertices[i as usize]);
                        triangles += 1;
                        if cross(a.position, b.position, c.position) * cross(a.uv, b.uv, c.uv) < 0.
                        {
                            flips += 1;
                        }
                    }
                    if (2..=6).contains(&step)
                        && (id.ends_with("lashes_upper") || id.ends_with("closed"))
                    {
                        let texture = asset.textures.iter().find(|t| t.part_id == *id).unwrap();
                        pair.push(ink(texture, &frame.vertices, indices));
                        rasterize(
                            &mut raster,
                            texture,
                            &frame.vertices,
                            indices,
                            draw.opacity,
                            if side == "L" { 750. } else { 630. },
                        );
                    }
                }
                if (2..=6).contains(&step) {
                    coverage.push(raster.iter().sum::<f32>() / 16.);
                }
                if (3..=5).contains(&step) {
                    assert_eq!(pair.len(), 2);
                    let mut distances = vec![];
                    for pt in &pair[1] {
                        if let Some(y) = height(&pair[0], pt[0]) {
                            distances.push((y - pt[1]).abs());
                        }
                    }
                    assert!(distances.len() > 40);

                    distances.sort_by(f32::total_cmp);
                    worst_p95 = worst_p95.max(distances[distances.len() * 95 / 100]);
                    errors.extend(distances);
                }
            }
        }
    }
    errors.sort_by(f32::total_cmp);
    let p95 = errors[errors.len() * 95 / 100];
    println!(
        "triangles={triangles}, flips={flips}, leak={leak}, p95={p95}, samples={}",
        errors.len()
    );

    let variation = coverage
        .chunks_exact(10)
        .map(|group| {
            group.iter().copied().fold(0., f32::max)
                / group.iter().copied().fold(f32::MAX, f32::min)
                - 1.
        })
        .fold(0., f32::max);
    println!("coverage variation={variation}");
    assert!(variation <= 0.1);
    println!("closed sclera area {closed_area}");
    assert_eq!(closed_area, 0.);
    assert_eq!(leak, 0);
    assert_eq!(flips, 0);
    assert!(p95 <= 0.75);
    println!("worst per-eye, per-pose P95={worst_p95}");
    assert!(worst_p95 <= 0.75);
}

fn rasterize(
    out: &mut [f32],
    texture: &LoadedPartTexture,
    vertices: &[Live2DVertex],
    indices: &[u32],
    opacity: f32,
    origin: f32,
) {
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| vertices[i as usize]);
        let positions = [a.position, b.position, c.position]
            .map(|p| [(p[0] - origin) * 4., (p[1] - 330.) * 4.]);
        let [p, q, r] = positions;
        let area = cross(p, q, r);
        let range = |axis: usize| {
            let coords = positions.map(|pt| pt[axis]);
            coords.into_iter().fold(f32::MAX, f32::min).floor() as usize
                ..coords.into_iter().fold(0., f32::max).ceil() as usize
        };
        for x in range(0) {
            for y in range(1) {
                let sample = [x as f32 + 0.5, y as f32 + 0.5];
                let u = cross(sample, q, r) / area;
                let v = cross(p, sample, r) / area;
                let w = 1. - u - v;
                if u.min(v).min(w) < 0. {
                    continue;
                }
                let uv = |i: usize| u * a.uv[i] + v * b.uv[i] + w * c.uv[i];
                let tx = (uv(0) * texture.width as f32) as usize;
                let ty = (uv(1) * texture.height as f32) as usize;
                let alpha = texture.rgba8_premul[(ty * texture.width as usize + tx) * 4 + 3] as f32
                    / 255.
                    * opacity;
                let pixel = &mut out[x + 640 * y];
                *pixel += (1. - *pixel) * alpha;
            }
        }
    }
}

#[test]
fn motion_arbitration() {
    use avatar_core::{Live2DMotionPlayer, Live2DTrackingMode, SceneState};
    use avatar_render_pipeline::{Live2DRigRuntimeMeta, SharedLive2DRigHandle};
    let asset = load_live2d_rig_from_path(path()).unwrap();
    let mut player = Live2DMotionPlayer::studio_with_rig(&asset.manifest.motions);
    let index = |name: &str| {
        player
            .clips()
            .iter()
            .position(|clip| clip.id == name)
            .unwrap()
    };
    let wink = index("qingxiao_wave_greeting");
    let bounce = index("qingxiao_skeleton_bounce");
    let pose = index("qingxiao_pose_show");
    player.select_clip(wink, None);
    assert_eq!(player.controlled_eyes(), [true, false]);
    let params = Live2DParams::default();
    player.select_clip(bounce, Some(&params));
    assert_eq!(player.controlled_eyes(), [true, false]);
    for _ in 0..8 {
        player.step(0.05, &params);
    }
    assert_eq!(player.controlled_eyes(), [false, false]);
    player.select_clip(wink, Some(&params));
    assert_eq!(player.controlled_eyes(), [false, false]);
    player.step(0.01, &params);
    assert_eq!(player.controlled_eyes(), [true, false]);
    player.set_playing(false);
    player.step(0., &params);
    assert_eq!(player.controlled_eyes(), [true, false]);
    for idx in [bounce, pose, wink] {
        let run = || {
            let slot = SharedLive2DRigHandle::default();
            {
                let mut data = slot.lock().unwrap();
                data.revision = 1;
                data.runtime_meta = Some(Live2DRigRuntimeMeta::from_rig(&asset));
            }
            let mut driver = avatar_animation::Live2DRuntimeDriver::new(slot);
            let mut scene = SceneState::default();
            scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
            scene.live2d.active_motion_index = idx;
            scene.live2d.physics.blink_interval = 1.5;
            let mut counts = [0; 2];
            let mut last = [false; 2];
            let mut authored = Live2DMotionPlayer::new(vec![player.clips()[idx].clone()]);
            authored.set_speed(1.);
            for frame in 0..1200 {
                driver.step(0.01, &mut scene);
                let raw = authored.step(0.01, &params);
                for (i, id) in ["ParamEyeLOpen", "ParamEyeROpen"].iter().enumerate() {
                    let o = scene.live2d.params.get(id);
                    if frame > 40 && idx == wink && i == 0 {
                        assert!((raw.get(id) - o).abs() < 0.001);
                    }
                    let closed = o < 0.01;
                    if closed && !last[i] {
                        counts[i] += 1;
                    }
                    last[i] = closed;
                }
            }
            counts
        };
        let counts = run();
        println!("{} {counts:?}", player.clips()[idx].id);
        assert_eq!(counts, run());
        assert!(counts[1] > 0 && (idx == wink || counts[0] > 0));
    }
}

#[test]
fn short_loop_keeps_blink_clock() {
    use avatar_core::{Live2DMotionPlayer, Live2DTrackingMode, SceneState};
    use avatar_render_pipeline::{Live2DRigRuntimeMeta, SharedLive2DRigHandle};
    let asset = load_live2d_rig_from_path(path()).unwrap();
    let mut meta = Live2DRigRuntimeMeta::from_rig(&asset);
    let mut clip = asset.manifest.motions[0].clone();
    clip.id = "short_loop".into();
    clip.duration = 0.5;
    clip.looping = true;
    clip.tracks.clear();
    meta.motions = vec![clip];
    let player = Live2DMotionPlayer::studio_with_rig(&meta.motions);
    let slot = SharedLive2DRigHandle::default();
    {
        let mut data = slot.lock().unwrap();
        data.revision = 1;
        data.runtime_meta = Some(meta);
    }
    let mut driver = avatar_animation::Live2DRuntimeDriver::new(slot);
    let mut scene = SceneState::default();
    scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
    scene.live2d.active_motion_index = player
        .clips()
        .iter()
        .position(|clip| clip.id == "short_loop")
        .unwrap();
    let mut closed = false;
    for _ in 0..400 {
        driver.step(0.01, &mut scene);
        closed |= scene.live2d.params.get("ParamEyeLOpen") < 0.01;
    }
    assert!(closed);
}
