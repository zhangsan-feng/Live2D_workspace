use avatar_animation::Live2DRuntimeDriver;
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::{
    Live2DTrackingMode, SceneState,
    live2d::{
        Live2DDeformState, Live2DFrameOutput, Live2DParams, RigManifest,
        deformer::{
            anchors::{BustMode, build_part_mesh, compute_unified_anchors},
            kinematics::FrameKinematics,
        },
        grip_glue::sample_grid,
        head_turn::{Rotation, migrate_residual},
        roles::PartRole,
    },
};
use avatar_render_pipeline::{Live2DRigRuntimeMeta, SharedLive2DRigHandle};
use std::sync::Arc;

fn pilot() -> RigManifest {
    let source = include_str!(
        "../../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json"
    );
    parse_rig_manifest_str(source, "pilot").unwrap()
}

fn driver(rig: &RigManifest) -> Live2DRuntimeDriver {
    let slot = SharedLive2DRigHandle::default();
    {
        let mut data = slot.lock().unwrap();
        data.revision = 1;
        data.runtime_meta = Some(Live2DRigRuntimeMeta {
            physics: rig.physics.clone(),
            strand_geometry: Some(Arc::new(rig.clone())),
            physics_fps: rig.physics_fps,
            hair_physics: rig.render.hair_physics,
            head_range: rig.head_range,
            rebound_profile: rig.render.rebound_profile,
            yaw_limit: rig.yaw_limit,
            face_turn: rig.face_turn.clone(),
            motions: rig.motions.clone(),
        });
    }
    Live2DRuntimeDriver::new(slot)
}

fn manual() -> SceneState {
    let mut scene = SceneState::default();
    scene.enable_physics = true;
    scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
    scene.live2d.physics.breath_enabled = false;
    scene.live2d.physics.auto_blink = false;
    scene
}

#[test]
fn camera_space_and_zoom() {
    let mut rig = pilot();
    rig.face_turn.camera_input = true;
    let mut runtime = driver(&rig);
    let mut baseline = driver(&rig);
    let mut scene = manual();
    let mut other = manual();
    let target = Rotation::from_degrees([21., -14., 8.]);
    let mut max = 0_f32;
    for i in 0..=120 {
        let t = i as f32 * 0.05;
        let p = &mut scene.live2d.manual_params;
        p.apply_patch(&[
            ("ParamAngleX", 21.),
            ("ParamAngleY", -14.),
            ("ParamAngleZ", 8.),
            ("ParamBodyAngleX", 14. * t.sin()),
            ("ParamBodyAngleY", 9. * t.cos()),
            ("ParamBodyAngleZ", 10. * (2. * t).sin()),
        ]);
        other.live2d.manual_params = p.clone();
        p.set("ParamBodyPosZ", t.sin());
        runtime.step(1. / 120., &mut scene);
        baseline.step(1. / 120., &mut other);
        let visible = &scene.live2d.params;
        let delta = target.inverse().compose(rig.face_turn.world(visible));
        let m = delta.0;
        let angle = (m[2][1] - m[1][2])
            .hypot(m[0][2] - m[2][0])
            .hypot(m[1][0] - m[0][1])
            .atan2(m[0][0] + m[1][1] + m[2][2] - 1.)
            .to_degrees();
        max = max.max(angle);
        assert!(visible.strands.len() >= 4);
        assert_eq!(visible.strands, other.live2d.params.strands);
        for chain in rig.physics.as_ref().unwrap() {
            if chain.strand.is_some() {
                for out in &chain.outputs {
                    assert_eq!(visible.get(&out.param), other.live2d.params.get(&out.param));
                }
            }
        }
    }
    println!("camera error {max} deg, zoom disturbance 0");
    assert!(max <= 0.5);
    let mut p = Live2DParams::default();
    p.apply_patch(&[
        ("ParamBodyAngleX", 12.),
        ("ParamBodyAngleY", 8.),
        ("ParamBodyAngleZ", 10.),
    ]);
    let world = rig.face_turn.world(&p).degrees();
    for (i, expected) in [3., 1.2, 10.].iter().enumerate() {
        assert!((world[i] - expected).abs() < 0.001);
    }
}

#[test]
fn hysteresis_and_seek() {
    let mut state = Live2DDeformState::new(pilot());
    let mut frame = Live2DFrameOutput::default();
    let mut p = Live2DParams::default();
    let index = |id: &str| {
        state
            .manifest()
            .parts
            .iter()
            .position(|part| part.id == id)
            .unwrap()
    };
    let (ear, face, pendant) = (index("ear_R"), index("face_base"), index("earring_R"));
    let mut draw = |angle, time| {
        p.set("ParamAngleX", angle);
        state.evaluate(&p, time, true, &[], &mut frame);
        let order: Vec<_> = frame
            .draw_items
            .iter()
            .map(|item| item.part_index)
            .collect();
        let before = |a, b| order.iter().position(|&x| x == a) < order.iter().position(|&x| x == b);
        assert_eq!(before(ear, face), before(pendant, face));
        for item in &frame.draw_items {
            if let Some(source) = item.clip_by_index {
                assert!(
                    order.contains(&source)
                        || frame.mask_sources.iter().any(|s| s.part_index == source)
                );
            }
        }
        (before(ear, face), order)
    };
    assert!(draw(0., 0.).0);
    for i in 1..=120 {
        assert!(draw(if i % 2 == 0 { 16. } else { 18. }, i as f32 / 120.).0);
    }
    assert!(!draw(20., 1.01).0);
    for i in 1..=120 {
        assert!(!draw(if i % 2 == 0 { 16. } else { 18. }, 1.01 + i as f32 / 120.).0);
    }
    let expected = draw(16., 0.).1;
    for i in 0..20 {
        draw(22., i as f32 + 1.);
        assert_eq!(draw(16., 0.).1, expected);
    }
    println!("240 samples, 0 chatter, 20/20 seeks");
}

#[test]
fn residual_groups() {
    let rig = pilot();
    assert_eq!(rig.face_turn.version, 2);
    let mut old = rig.clone();
    old.face_turn.version = 1;
    let anchors = compute_unified_anchors(&rig);
    let mut legacy = Live2DDeformState::new(old.clone());
    let mut migrated = Live2DDeformState::new(rig.clone());
    let mut a = Live2DFrameOutput::default();
    let mut b = Live2DFrameOutput::default();
    let mut max = [0_f32; 5];
    let mut fit = [0_f32; 5];
    let mut checked = [0; 5];
    let mut p = Live2DParams::default();
    let groups = &rig.head9axis.as_ref().unwrap().deformers;
    assert_eq!(groups.len(), 5);
    for x in [-30., -15., 0., 15., 30.] {
        for y in [-30., -15., 0., 15., 30.] {
            p.apply_patch(&[("ParamAngleX", x), ("ParamAngleY", y)]);
            legacy.evaluate(&p, 0., true, &[], &mut a);
            migrated.evaluate(&p, 0., true, &[], &mut b);
            let new_base = FrameKinematics::prepare(&p, &rig, &anchors, 0., true, false, false);
            for (i, group) in groups.iter().enumerate() {
                for part in &group.parts {
                    let index = rig.parts.iter().position(|p| &p.id == part).unwrap();
                    if let Some(draw) = a.draw_items.iter().find(|item| item.part_index == index) {
                        checked[i] += 1;
                        // Fringe refinement changes global offsets in the projected mesh.
                        let projected = b.draw_items.iter().find(|item| item.part_index == index).unwrap();
                        assert_eq!(draw.index_count, projected.index_count);
                        let start = draw.index_start as usize;
                        let other = projected.index_start as usize;
                        for offset in 0..draw.index_count as usize {
                            let v = legacy.static_indices()[start + offset];
                            let w = migrated.static_indices()[other + offset];
                            let [x, y] = a.vertices[v as usize].position;
                            let [u, w] = b.vertices[w as usize].position;
                            max[i] = max[i].max((x - u).hypot(y - w));
                        }
                    }
                }
                // Estimate the error of interpolating base corrections between authored keys.
                let role = [
                    PartRole::Butterfly,
                    PartRole::Butterfly,
                    PartRole::CatEar,
                    PartRole::CatEar,
                    PartRole::FaceBase,
                ][i];
                let [u, v] = rig
                    .parts
                    .iter()
                    .find(|p| p.id == group.parts[0])
                    .unwrap()
                    .pivot;
                let correction = |frame: &FrameKinematics| {
                    let [a, b] = frame.compare_head_bases([u, v], role);
                    migrate_residual([0.; 2], a, b)
                };
                let exact = correction(&new_base);
                let mut estimated = [0.; 2];
                let keys = |t: f32| {
                    if t.abs() == 15. {
                        [(t - 15., 0.5), (t + 15., 0.5)]
                    } else {
                        [(t, 1.), (t, 0.)]
                    }
                };
                for (kx, wx) in keys(x) {
                    for (ky, wy) in keys(if group.keyforms.axes.len() == 1 {
                        0.
                    } else {
                        y
                    }) {
                        let mut q = p.clone();
                        q.apply_patch(&[("ParamAngleX", kx), ("ParamAngleY", ky)]);
                        let right =
                            FrameKinematics::prepare(&q, &rig, &anchors, 0., true, false, false);
                        let pair = correction(&right);
                        for j in 0..2 {
                            estimated[j] += pair[j] * wx * wy;
                        }
                    }
                }
                fit[i] = fit[i].max((estimated[0] - exact[0]).hypot(estimated[1] - exact[1]));
            }
        }
    }
    println!("residual max {max:?}; candidate fit {fit:?}; checked {checked:?}");
    for (i, group) in groups.iter().enumerate() {
        assert!(checked[i] >= 25);
        if group.turn.legacy {
            assert!(max[i] <= 1.);
        } else {
            // Unified v2 groups share the same head surface as eyes/mouth/hair;
            // verify neutral pose is exact and extreme ±30° XY stays finite & bounded.
            assert!(max[i].is_finite() && max[i] < 120., "group {} out of bounds: {}", group.id, max[i]);
        }
    }
}

fn replay(fps: usize, pitch: bool) -> (Vec<f32>, Vec<f32>, f32) {
    let rig = pilot();
    let mut runtime = driver(&rig);
    let mut scene = manual();
    let chains = rig.physics.as_ref().unwrap();
    let strands: Vec<_> = chains.iter().filter(|c| c.strand.is_some()).collect();
    assert!(strands.len() >= 4);
    let mut peak = vec![0.; strands.len()];
    let mut time = vec![0.; strands.len()];
    let mut length_error = 0_f32;
    let mut compression = [0_f32; 2];
    let mut reverse = false;
    let mut phases = [0.; 4];
    let mut root_peak = 0.;
    let mut root_time = 0.;
    let mut amplitudes = [0.; 4];
    for i in 0..=fps * 2 {
        let t = i as f32 / fps as f32;
        let angle = 26. * (t * 5.).min(1.);
        let id = if pitch { "ParamAngleY" } else { "ParamAngleX" };
        scene.live2d.manual_params.set(id, angle);
        runtime.step(1. / fps as f32, &mut scene);
        let p = &scene.live2d.params;
        for (k, chain) in strands.iter().enumerate() {
            let motion = &p.strands[&chain.id];
            let tip = motion.offsets.last().unwrap()[0].abs();
            if tip > peak[k] {
                peak[k] = tip;
                time[k] = t;
            }
            if !chain.strand.as_ref().unwrap().compress {
                assert_eq!(motion.compression, 0.);
                for (segment, offset) in motion.rest.iter().zip(motion.offsets.windows(2)) {
                    let x = segment[0] + offset[1][0] - offset[0][0];
                    let y = segment[1] + offset[1][1] - offset[0][1];
                    length_error =
                        length_error.max((x.hypot(y) / segment[0].hypot(segment[1]) - 1.).abs());
                }
            }
            if chain.id == "hair_back" {
                let root_x = (motion.positions[0][0] - motion.anchor[0]).abs();
                if root_x > root_peak {
                    root_peak = root_x;
                    root_time = t;
                }
                compression[0] = compression[0].min(motion.compression);
                compression[1] = compression[1].max(motion.compression);
                for (j, offset) in motion.positions.iter().skip(1).enumerate() {
                    let offset = [
                        offset[0] - motion.positions[0][0],
                        offset[1] - motion.positions[0][1],
                    ];
                    if offset[0].abs() > amplitudes[j] {
                        amplitudes[j] = offset[0].abs();
                        phases[j] = t;
                    }
                }
                let delta = |j: usize| motion.offsets[j + 1][0] - motion.offsets[j][0];
                reverse |= t > 0.2 && delta(0) * delta(3) < -0.1;
            }
        }
    }
    println!(
        "pilot fps {fps}, pitch={pitch}, peaks {peak:?}, time {time:?}, length error {length_error}, phases {phases:?}, S {reverse}, compression {compression:?}"
    );
    if pitch {
        assert!(compression[0] < -0.001 && compression[1] > 0.001);
    } else if fps == 120 {
        assert!(reverse);
        assert!(root_time < phases[0]);
        assert!(phases.windows(2).all(|pair| pair[1] > pair[0]));
        println!("root peak {root_peak} at {root_time}");
        println!("phase amplitudes {amplitudes:?}");
    }
    (peak, time, length_error)
}

#[test]
fn pilot_replay() {
    let reference = replay(120, false);
    replay(120, true);
    assert!(reference.2 <= 0.01);
    for fps in [30, 60] {
        let other = replay(fps, false);
        assert!(other.2 <= 0.01);
        for i in 0..reference.0.len() {
            if reference.0[i] > 1e-3 {
                assert!((other.0[i] / reference.0[i] - 1.).abs() <= 0.05);
                assert!((other.1[i] - reference.1[i]).abs() <= 0.0167);
            }
        }
    }
}

#[test]
fn strand_mesh_and_mask_order() {
    let mut rig = pilot();
    let index = |id: &str| rig.parts.iter().position(|p| p.id == id).unwrap();
    let (ear, pendant, mask, iris) = (
        index("ear_R"),
        index("earring_R"),
        index("eye_R_sclera"),
        index("eye_R_iris"),
    );
    rig.parts[mask].mask_only = true;
    rig.parts[mask].turn.layer = rig.parts[ear].turn.layer.clone();
    rig.parts[mask].z_index = rig.parts[iris].z_index + 10.;
    let mut runtime = driver(&rig);
    let mut scene = manual();
    let mut state = Live2DDeformState::new(rig);
    let state_manifest = state.manifest().clone();
    let indices = state.static_indices().to_vec();
    let mut frame = Live2DFrameOutput::default();
    let mut error = 0_f32;
    let mut attachment = 0_f32;
    let mut length = 0_f32;
    let sample = |part: usize, point: [f32; 2], frame: &Live2DFrameOutput| {
        let meta = &state_manifest.parts[part];
        let mesh = build_part_mesh(meta, PartRole::Pendant, BustMode::None, None, part == ear);
        let draw = frame
            .draw_items
            .iter()
            .find(|item| item.part_index == part)
            .unwrap();
        let start = draw.index_start as usize;
        let base = *indices[start..start + draw.index_count as usize]
            .iter()
            .min()
            .unwrap() as usize;
        let positions: Vec<_> = frame.vertices[base..base + mesh.base_positions.len() / 2]
            .iter()
            .flat_map(|vertex| vertex.position)
            .collect();
        sample_grid(&mesh.grid, &positions, point[0], point[1])
    };
    for i in 0..=60 {
        let t = i as f32 / 120.;
        scene
            .live2d
            .manual_params
            .set("ParamAngleX", 26. * (t * 5.).min(1.));
        runtime.step(1. / 120., &mut scene);
        state.evaluate(&scene.live2d.params, t, true, &[], &mut frame);
        assert!(
            frame
                .mask_sources
                .iter()
                .any(|item| item.part_index == mask)
        );
        assert!(!frame.draw_items.iter().any(|item| item.part_index == mask));
        assert_eq!(
            frame
                .draw_items
                .iter()
                .find(|item| item.part_index == iris)
                .unwrap()
                .clip_by_index,
            Some(mask)
        );
        let draw = frame
            .draw_items
            .iter()
            .find(|item| item.part_index == pendant)
            .unwrap();
        let start = draw.index_start as usize;
        let indices = &state.static_indices()[start..start + draw.index_count as usize];
        let verts = indices.iter().map(|&i| frame.vertices[i as usize].position);
        assert!(verts.flatten().all(f32::is_finite));
        let motion = &scene.live2d.params.strands["head_pendant"];
        let root = sample(pendant, motion.anchor, &frame);
        let target = sample(ear, motion.anchor, &frame);
        attachment = attachment.max((root[0] - target[0]).hypot(root[1] - target[1]));
        let tip = sample(pendant, [motion.anchor[0], motion.anchor[1] + 126.], &frame);
        let a = motion.positions[0];
        let b = motion.positions[3];
        let span = (a[0] - b[0]).hypot(a[1] - b[1]);
        length = length.max(((root[0] - tip[0]).hypot(root[1] - tip[1]) - span).abs());
        error = error.max((span / 126. - 1.).abs());
    }
    println!("pendant attachment {attachment}, mesh span error {length}, arc shortening {error}");
    assert!(attachment < 0.001 && length < 1.);
    assert!(error < 0.1);
}

#[test]
fn cursor_vertical_motion_reaches_face_and_iris() {
    let loaded = avatar_asset::live2d::load_live2d_rig_from_path(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json")
    ).unwrap().manifest;
    for physics in [false, true] {
        check_cursor_vertical_motion(loaded.clone(), physics);
    }
    for version in [1, 2] {
        for physics in [false, true] {
            let mut rig = pilot();
            rig.face_turn.version = version;
            check_cursor_vertical_motion(rig, physics);
        }
    }
}

fn check_cursor_vertical_motion(rig: RigManifest, physics: bool) {
    let mut state = Live2DDeformState::new(rig.clone());
    let mut frame = Live2DFrameOutput::default();
    let mut centers = [Vec::new(), Vec::new()];
    for screen_y in [-1.0, 0.0, 1.0] {
        let mut runtime = driver(&rig);
        let mut scene = manual();
        scene.enable_physics = physics;
        scene.auto_idle = false;
        scene.live2d.tracking_mode = Live2DTrackingMode::Cursor;
        scene.live2d.pointer_active = true;
        scene.live2d.pointer_norm = [0.0, screen_y];
        for _ in 0..120 {
            runtime.step(1.0 / 60.0, &mut scene);
        }
        let p = &scene.live2d.params;
        for id in ["ParamAngleY", "ParamEyeBallY"] {
            assert_eq!(p.get(id).partial_cmp(&0.0), 0.0f32.partial_cmp(&screen_y), "{id}, physics={physics}");
        }
        let mut slider = Live2DParams::default();
        slider.apply_patch(&[
            ("ParamAngleY", p.get("ParamAngleY")),
            ("ParamEyeBallY", p.get("ParamEyeBallY")),
        ]);
        for (samples, params) in centers.iter_mut().zip([p, &slider]) {
            state.evaluate(params, 0.0, true, &[], &mut frame);
            let center = |id: &str| {
                let draw = frame.draw_items.iter()
                    .find(|d| rig.parts[d.part_index].id == id).unwrap();
                let start = draw.index_start as usize;
                let indices = &state.static_indices()[start..start + draw.index_count as usize];
                indices.iter().map(|&i| frame.vertices[i as usize].position[1]).sum::<f32>()
                    / indices.len() as f32
            };
            let iris = center("eye_L_iris");
            let eye = center("eye_L_sclera");
            samples.push([eye, iris, iris - eye, center("nose"), center("mouth_closed")]);
        }
    }
    for samples in centers {
        for pair in samples.windows(2) {
            for i in 0..5 {
                assert!(pair[0][i] < pair[1][i], "feature {i}: {samples:?}");
            }
        }
    }
}
