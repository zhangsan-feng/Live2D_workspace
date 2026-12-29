use std::path::{Path, PathBuf};
use std::sync::Arc;

use avatar_animation::{
    Live2DRuntimeDriver,
    skeleton2d::{evaluate_driven_pose, evaluate_ik},
};
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::{
    Live2DMotionPlayer, Live2DParams, Live2DTrackingMode, SceneState,
    live2d::{
        Live2DDeformState, Live2DFrameOutput,
        skeleton2d::{SkeletonRig, bind_hand_fingers, generate_default_skeleton},
    },
};

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn qingxiao_rig_paths() -> [PathBuf; 2] {
    let root = workspace_root();
    [
        root.join(
            "models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json",
        ),
        root.join(
            "models/Live2D/清宵/067540fa-7c09-469c-add6-76036df8e7f6/工程/package/model/rig.json",
        ),
    ]
}

#[test]
#[ignore]
fn export_qingxiao_skeleton2d_packages() {
    for rig_path in qingxiao_rig_paths() {
        let raw = std::fs::read_to_string(&rig_path)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", rig_path.display()));
        let manifest = parse_rig_manifest_str(&raw, "清宵").expect("parse rig.json");
        let skeleton = generate_default_skeleton(&manifest);
        assert!(
            skeleton.valid(),
            "generated skeleton invalid for {}",
            rig_path.display()
        );

        let out_path = rig_path.parent().unwrap().join("skeleton2d.json");
        let json = serde_json::to_string_pretty(&skeleton).expect("serialize skeleton2d");
        std::fs::write(&out_path, format!("{json}\n")).expect("write skeleton2d.json");

        println!(
            "Exported {} ({} bones, {} bound layers, {} colliders)",
            out_path.display(),
            skeleton.bones.len(),
            skeleton.layers.len(),
            skeleton.colliders.len()
        );
        for (i, b) in skeleton.bones.iter().enumerate() {
            println!(
                "  [{i:2}] {:<8} parent={:?} head=({:.1},{:.1}) tail=({:.1},{:.1}) dyn={} anchor={:?} driver={:?}",
                b.name,
                b.parent,
                b.head[0],
                b.head[1],
                b.tail[0],
                b.tail[1],
                b.dynamic,
                b.anchor,
                b.driver
                    .as_ref()
                    .map(|d| (&d.param, d.positive_rad, d.negative_rad))
            );
        }
    }
}

#[test]
fn qingxiao_bundled_skeleton2d_loads_and_binds_all_layers() {
    for rig_path in qingxiao_rig_paths() {
        if !rig_path.exists() {
            continue;
        }
        let raw = std::fs::read_to_string(&rig_path).expect("read rig.json");
        let manifest = parse_rig_manifest_str(&raw, "清宵").expect("parse rig.json");
        let skel_path = rig_path.parent().unwrap().join("skeleton2d.json");
        assert!(
            skel_path.exists(),
            "missing bundled skeleton2d.json at {}",
            skel_path.display()
        );
        let skel_raw = std::fs::read_to_string(&skel_path).expect("read skeleton2d.json");
        let rig: SkeletonRig = serde_json::from_str(&skel_raw).expect("parse skeleton2d.json");
        assert!(
            rig.valid(),
            "invalid skeleton2d.json at {}",
            skel_path.display()
        );
        assert_eq!(
            rig.layers.len(),
            manifest.parts.len(),
            "every part in {} should be bound",
            rig_path.display()
        );

        for expected in ["右上臂", "右前臂", "右手", "左上臂", "左前臂", "左手"] {
            assert!(
                rig.bones
                    .iter()
                    .any(|b| b.name == expected && b.driver.is_some()),
                "missing parameter-driven bone {expected} in {}",
                skel_path.display()
            );
        }
        let hand_r_idx = rig.bones.iter().position(|b| b.name == "右手").unwrap();
        let hand_l_idx = rig.bones.iter().position(|b| b.name == "左手").unwrap();
        for id in [
            "hand_R",
            "hand_R_open",
            "hand_R_point",
            "hand_R_fist",
            "hand_R_peace",
        ] {
            if let Some(skin) = rig.layers.get(id) {
                assert!(
                    (skin.weight(0, hand_r_idx) - 1.0).abs() < 1e-5,
                    "{id} should bind rigidly to 右手"
                );
            }
        }
        for id in [
            "hand_L",
            "hand_L_open",
            "hand_L_point",
            "hand_L_fist",
            "hand_L_peace",
        ] {
            if let Some(skin) = rig.layers.get(id) {
                assert!(
                    (skin.weight(0, hand_l_idx) - 1.0).abs() < 1e-5,
                    "{id} should bind rigidly to 左手"
                );
            }
        }
        assert!(
            manifest
                .motions
                .iter()
                .any(|m| m.id == "qingxiao_hand_dance"),
            "qingxiao_hand_dance motion missing in {}",
            rig_path.display()
        );
    }
}

#[test]
fn qingxiao_hand_dance_articulates_arms_without_double_ffd() {
    let rig_path = qingxiao_rig_paths()[0].clone();
    if !rig_path.exists() {
        return;
    }
    let manifest =
        parse_rig_manifest_str(&std::fs::read_to_string(&rig_path).unwrap(), "清宵").unwrap();
    let skel: SkeletonRig = serde_json::from_str(
        &std::fs::read_to_string(rig_path.parent().unwrap().join("skeleton2d.json")).unwrap(),
    )
    .unwrap();
    let skel_arc = Arc::new(skel);
    let authored = evaluate_ik(&skel_arc);

    let mut deformer = Live2DDeformState::new(manifest.clone());
    deformer.sync_shared_skeleton(&skel_arc);

    // 1. Neutral pose: zero displacement from authored bind positions.
    let neutral_params = Live2DParams::default();
    let mut rest_frame = Live2DFrameOutput::default();
    deformer.evaluate(&neutral_params, 0.0, true, &[], &mut rest_frame);
    let mut driven = Vec::new();
    assert!(evaluate_driven_pose(
        &skel_arc,
        &authored,
        &neutral_params,
        &mut driven
    ));
    let before_skin = rest_frame.vertices.clone();
    deformer.apply_shared_skeleton(&skel_arc, &driven, &mut rest_frame);
    for (a, b) in before_skin.iter().zip(&rest_frame.vertices) {
        assert!(
            (a.position[0] - b.position[0]).abs() < 1e-3
                && (a.position[1] - b.position[1]).abs() < 1e-3,
            "neutral pose should introduce zero skinning drift"
        );
    }

    // 2. Sample wave beat of qingxiao_hand_dance (t = 3.1s: ParamArmR=0.72, ParamElbowR=0.96, Gesture=1)
    let mut player = Live2DMotionPlayer::default();
    player.set_clips_with_rig(&manifest.motions);
    player.set_speed(1.0);
    let mut params = Live2DParams::default();
    for _ in 0..62 {
        params = player.step(0.05, &Live2DParams::default());
    }
    assert!(params.get("ParamArmR") > 0.65);
    assert!(params.get("ParamElbowR") > 0.90);
    assert_eq!(params.get("ParamHandRGesture").round() as u8, 1);

    let mut wave_frame = Live2DFrameOutput::default();
    // Advance the gesture crossfade through its 150 ms interval before sampling.
    for i in 0..=10 {
        deformer.evaluate(&params, 3.1 - (10 - i) as f32 / 60.0, true, &[], &mut wave_frame);
    }
    assert!(evaluate_driven_pose(
        &skel_arc,
        &authored,
        &params,
        &mut driven
    ));
    deformer.apply_shared_skeleton(&skel_arc, &driven, &mut wave_frame);

    let hand_open_idx = manifest
        .parts
        .iter()
        .position(|p| p.id == "hand_R_open")
        .unwrap();
    let hand_item = wave_frame
        .draw_items
        .iter()
        .find(|d| d.part_index == hand_open_idx)
        .expect("hand_R_open must be drawn during wave beat");
    assert!(hand_item.opacity > 0.9);

    let hand_bone = skel_arc
        .bones
        .iter()
        .position(|b| b.name == "右手")
        .unwrap();
    let rest_wrist_y = skel_arc.bones[hand_bone].head[1];
    let raised_wrist_y = driven[hand_bone].head[1];
    assert!(
        raised_wrist_y < rest_wrist_y - 450.0,
        "right hand should lift substantially toward face level (rest_y={rest_wrist_y}, raised_y={raised_wrist_y})"
    );
    assert!(
        wave_frame
            .vertices
            .iter()
            .all(|v| v.position[0].is_finite() && v.position[1].is_finite())
    );
}

#[test]
fn driver_and_physics_articulate_arms_and_sleeve_drape() {
    let rig_path = qingxiao_rig_paths()[0].clone();
    if !rig_path.exists() {
        return;
    }
    let skel: SkeletonRig = serde_json::from_str(
        &std::fs::read_to_string(rig_path.parent().unwrap().join("skeleton2d.json")).unwrap(),
    )
    .unwrap();
    let authored = Arc::new(evaluate_ik(&skel));
    let hand_r_idx = skel.bones.iter().position(|b| b.name == "右手").unwrap();
    let drape_r_idx = skel.bones.iter().position(|b| b.name == "右袖纱").unwrap();

    let mut scene = SceneState::default();
    scene.live2d.skeleton = Arc::new(skel);
    scene.live2d.skeleton_authored = authored.clone();
    scene.live2d.skeleton_pose = authored;
    scene.live2d.tracking_mode = Live2DTrackingMode::Cursor;
    scene.auto_idle = true;
    scene.enable_physics = true;

    let mut driver = Live2DRuntimeDriver::new(Default::default());
    for _ in 0..90 {
        driver.step(1.0 / 60.0, &mut scene);
    }
    assert!(
        scene.live2d.skeleton_pose[hand_r_idx].angle.abs() > 0.02,
        "idle hand breathing should articulate right hand bone"
    );
    assert!(
        scene.live2d.skeleton_pose[drape_r_idx].angle.is_finite(),
        "sleeve drape dynamic bone must stay finite"
    );
}

#[test]
fn driven_arm_layers_share_elbow_and_wrist_under_body_projection() {
    // Different legacy followBody values used to give adjacent layers different
    // transforms even though they belonged to the exact same arm skeleton.
    let manifest = parse_rig_manifest_str(
        r#"{
        "schema":2,"canvasWidth":400,"canvasHeight":600,
        "headPivot":[200,100],"neckPivot":[200,140],
        "parts":[
            {"id":"arm_R","group":"body","pivot":[100,200],"meshCols":2,"meshRows":2,
             "followBody":1,"bounds":{"x":80,"y":200,"w":40,"h":100}},
            {"id":"arm_R_forearm","group":"body","pivot":[100,300],"meshCols":2,"meshRows":2,
             "followBody":0,"bounds":{"x":80,"y":300,"w":40,"h":100}},
            {"id":"hand_R","group":"body","pivot":[100,400],"meshCols":2,"meshRows":2,
             "followBody":0.5,"bounds":{"x":80,"y":400,"w":40,"h":60}},
            {"id":"hand_R_open","group":"body","pivot":[100,400],"meshCols":2,"meshRows":2,
             "visible":false,"bounds":{"x":70,"y":400,"w":60,"h":70}}
        ]
    }"#,
        "arm seam fixture",
    )
    .unwrap();
    let skeleton = Arc::new(generate_default_skeleton(&manifest));
    assert!(skeleton.valid());
    let authored = evaluate_ik(&skeleton);
    let mut deformer = Live2DDeformState::new(manifest.clone());
    deformer.sync_shared_skeleton(&skeleton);
    let mut pose = Vec::new();
    let mut frame = Live2DFrameOutput::default();
    let point = |frame: &Live2DFrameOutput, deformer: &Live2DDeformState, id: &str, v: f32| {
        let part = manifest.parts.iter().position(|p| p.id == id).unwrap();
        let draw = frame
            .draw_items
            .iter()
            .find(|d| d.part_index == part)
            .unwrap();
        let start = draw.index_start as usize;
        let end = start + draw.index_count as usize;
        deformer.static_indices()[start..end]
            .iter()
            .map(|&i| frame.vertices[i as usize])
            .find(|vertex| (vertex.uv[0] - 0.5).abs() < 1e-5 && (vertex.uv[1] - v).abs() < 1e-5)
            .expect("joint vertex must exist")
            .position
    };
    for gesture in [0., 1.] {
        let mut params = Live2DParams::default();
        params.set("ParamArmR", 0.65);
        params.set("ParamElbowR", 0.85);
        params.set("ParamWristR", -0.85);
        params.set("ParamBodyAngleX", 12.0);
        params.set("ParamBodyAngleZ", 11.0);
        params.set("ParamBodyPosX", 0.8);
        params.set("ParamBodyPosZ", 0.9);
        params.set("ParamHandRGesture", gesture);
        assert!(evaluate_driven_pose(
            &skeleton, &authored, &params, &mut pose
        ));
        deformer.evaluate(&params, 0.0, true, &[], &mut frame);
        deformer.apply_shared_skeleton(&skeleton, &pose, &mut frame);
        let hand = if gesture == 0.0 {
            "hand_R"
        } else {
            "hand_R_open"
        };
        for (a, b) in [("arm_R", "arm_R_forearm"), ("arm_R_forearm", hand)] {
            let p = point(&frame, &deformer, a, 1.0);
            let q = point(&frame, &deformer, b, 0.0);
            let error = (p[0] - q[0]).hypot(p[1] - q[1]);
            assert!(error < 0.01, "{a} -> {b} seam drift: {error}");
        }
    }
}

#[test]
fn qingxiao_motion_sweep_keeps_arm_hinges_and_wrists_bounded() {
    use avatar_core::live2d::skeleton2d::{angle_between, length, sub};
    for path in qingxiao_rig_paths() {
        if !path.exists() {
            continue;
        }
        let manifest =
            parse_rig_manifest_str(&std::fs::read_to_string(&path).unwrap(), "fixture").unwrap();
        let skeleton: SkeletonRig = serde_json::from_str(
            &std::fs::read_to_string(path.with_file_name("skeleton2d.json")).unwrap(),
        )
        .unwrap();
        let authored = evaluate_ik(&skeleton);
        let mut player = Live2DMotionPlayer::default();
        player.set_clips_with_rig(&manifest.motions);
        let mut pose = Vec::new();
        for _ in 0..750 {
            let params = player.step(1.0 / 60.0, &Live2DParams::default());
            assert!(evaluate_driven_pose(
                &skeleton, &authored, &params, &mut pose
            ));
            for (i, bone) in skeleton.bones.iter().enumerate() {
                let Some(driver) = &bone.driver else {
                    continue;
                };
                let p = bone.parent.unwrap();
                let parent = pose[p];
                let current = pose[i];
                assert!(current.angle.is_finite());
                assert!(
                    (length(sub(current.tail, current.head)) - length(sub(bone.tail, bone.head)))
                        .abs()
                        < 0.002
                );
                if driver.param.starts_with("ParamElbow") || driver.param.starts_with("ParamWrist")
                {
                    assert!(length(sub(parent.tail, current.head)) < 0.002);
                    let a = angle_between(
                        sub(parent.tail, parent.head),
                        sub(current.tail, current.head),
                    );
                    if driver.param.starts_with("ParamElbow") {
                        let sign = driver.positive_rad.signum();
                        let bind = angle_between(
                            sub(authored[p].tail, authored[p].head),
                            sub(authored[i].tail, authored[i].head),
                        ) * sign;
                        // Some painted base poses already have a slightly reversed elbow.
                        // Neutral must preserve that artwork; motion may not worsen it.
                        let min = (-5.0f32.to_radians()).min(bind) - 0.1f32.to_radians();
                        assert!(
                            a * sign >= min,
                            "{}: bend={} min={}",
                            driver.param,
                            (a * sign).to_degrees(),
                            min.to_degrees()
                        );
                        assert!(
                            a.abs() <= 135.1f32.to_radians().max(bind.abs() + 0.1f32.to_radians())
                        );
                    } else {
                        let bind = angle_between(
                            sub(authored[p].tail, authored[p].head),
                            sub(authored[i].tail, authored[i].head),
                        );
                        assert!(
                            a.abs() <= 42.1f32.to_radians().max(bind.abs() + 0.1f32.to_radians())
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn qingxiao_front_arm_projection_and_authored_skirt_are_independent() {
    use avatar_animation::skeleton2d::project_front_arms;
    use avatar_core::live2d::skeleton2d::{forward, length, sub};
    for path in qingxiao_rig_paths() {
        if !path.exists() {
            continue;
        }
        let manifest =
            parse_rig_manifest_str(&std::fs::read_to_string(&path).unwrap(), "fixture").unwrap();
        let rig: Arc<SkeletonRig> = Arc::new(
            serde_json::from_str(
                &std::fs::read_to_string(path.with_file_name("skeleton2d.json")).unwrap(),
            )
            .unwrap(),
        );
        let authored = evaluate_ik(&rig);
        let mut params = Live2DParams::default();
        params.set("ParamArmR", 0.72);
        params.set("ParamElbowR", 0.96);
        params.set("ParamWristR", 0.52);
        params.set("ParamHandRGesture", 1.0);
        let mut driven = Vec::new();
        assert!(evaluate_driven_pose(&rig, &authored, &params, &mut driven));
        let upper = rig
            .bones
            .iter()
            .position(|b| b.driver.as_ref().is_some_and(|d| d.param == "ParamArmR"))
            .unwrap();
        let hand = rig
            .bones
            .iter()
            .position(|b| b.driver.as_ref().is_some_and(|d| d.param == "ParamWristR"))
            .unwrap();
        let skirt = rig
            .bones
            .iter()
            .position(|b| b.name.starts_with("\u{88d9}"))
            .unwrap();
        let shoulder = authored[upper].head;
        let bind_len = length(sub(rig.bones[upper].tail, rig.bones[upper].head));
        let skirt_before = driven[skirt];
        project_front_arms(&rig, &authored, &params, &mut driven);
        assert_eq!(driven[skirt], skirt_before);
        let proj_len = length(sub(driven[upper].tail, driven[upper].head));
        assert!(
            (bind_len * 0.68..bind_len * 0.96).contains(&proj_len),
            "upper arm should foreshorten naturally without crushing (bind={bind_len}, proj={proj_len})"
        );
        assert!(
            driven[upper].tail[0] < shoulder[0] - 110.0,
            "right elbow should abduct outward away from ribs (elbow_x={}, shoulder_x={})",
            driven[upper].tail[0],
            shoulder[0]
        );
        assert!(driven[hand].head[1] < shoulder[1]);
        assert!(driven[hand].projection.unwrap().across_scale > 1.0);
        // With the rig's original Physics3 skirt chain, a generic skirt bone
        // spring must not overwrite the authored cloth deformation.
        let mut deformer = Live2DDeformState::new(manifest.clone());
        deformer.sync_shared_skeleton(&rig);
        let part = manifest
            .parts
            .iter()
            .position(|p| p.id == "skirt_pleated")
            .unwrap();
        let mut still = Live2DFrameOutput::default();
        let mut cloth = Live2DFrameOutput::default();
        let mut extra = Live2DFrameOutput::default();
        let mut local: Vec<_> = rig.bones.iter().map(|b| b.rotation).collect();
        local[skirt] = 0.25;
        let mut simulated = Vec::new();
        forward(&rig, &local, &mut simulated);
        deformer.evaluate(&params, 0.0, true, &[], &mut still);
        deformer.apply_shared_skeleton_with_authored(&rig, &authored, &authored, &mut still);
        params.set("ParamSkirtSway", 0.8);
        params.set("ParamSkirtSway2", 0.6);
        deformer.evaluate(&params, 0.0, true, &[], &mut cloth);
        deformer.apply_shared_skeleton_with_authored(&rig, &authored, &authored, &mut cloth);
        deformer.evaluate(&params, 0.0, true, &[], &mut extra);
        deformer.apply_shared_skeleton_with_authored(&rig, &simulated, &authored, &mut extra);
        let item = cloth
            .draw_items
            .iter()
            .find(|d| d.part_index == part)
            .unwrap();
        let (start, end) = (
            item.index_start as usize,
            (item.index_start + item.index_count) as usize,
        );
        let vertex_ids = &deformer.static_indices()[start..end];
        assert!(
            vertex_ids.iter().any(
                |&i| still.vertices[i as usize].position != cloth.vertices[i as usize].position
            ),
            "authored skirt sway must stay active"
        );
        assert!(
            vertex_ids.iter().all(
                |&i| cloth.vertices[i as usize].position == extra.vertices[i as usize].position
            ),
            "generic skirt spring must not override the original cloth physics"
        );
    }
}

#[test]
fn legacy_skeleton2d_json_deserializes_with_safe_defaults() {
    let legacy = r#"{
        "bones": [{
            "name": "legacy",
            "parent": null,
            "head": [0.0, 0.0],
            "tail": [0.0, 50.0],
            "rotation": 0.0,
            "min_angle": -1.0,
            "max_angle": 1.0,
            "dynamic": true,
            "radius": 4.0,
            "spring": {"stiffness": 26.0, "damping": 4.8, "wind": 1.0, "gravity": 0.0},
            "driver": {"param": "ParamArmL", "positive_rad": 1.0, "negative_rad": -0.5}
        }],
        "layers": {},
        "ik": [],
        "colliders": []
    }"#;
    let parsed: SkeletonRig = serde_json::from_str(legacy).expect("legacy json parses");
    assert!(parsed.valid());
    assert_eq!(parsed.bones[0].scale, [1.0, 1.0]);
    assert_eq!(parsed.bones[0].translation, [0.0, 0.0]);
    assert_eq!(parsed.bones[0].spring.stretch, 0.0);
    assert!(!parsed.bones[0].driver.as_ref().unwrap().has_spring());
}

#[test]
fn qingxiao_legacy_packages_keep_feathered_slices_united_and_sway_forearm() {
    for path in qingxiao_rig_paths() {
        if !path.exists() {
            continue;
        }
        let manifest = parse_rig_manifest_str(&std::fs::read_to_string(&path).unwrap(), "清宵").unwrap();
        let mut rig: SkeletonRig = serde_json::from_slice(
            &std::fs::read(path.with_file_name("skeleton2d.json")).unwrap(),
        ).unwrap();
        let original = rig.clone();
        bind_hand_fingers(&mut rig, &manifest.parts);
        assert!(rig.valid());
        assert_eq!(rig.bones[..original.bones.len()], original.bones);
        for side in ['L', 'R'] {
            let wrist = rig.layers[&format!("hand_{side}")].points[0][0].bone;
            // Qingxiao's hand_*_3/4/5 are co-bounded feathered slices of a single hand canvas,
            // so they must stay united on the wrist bone to prevent feathered seam tearing.
            for group in [2, 3, 4, 5] {
                let id = format!("hand_{side}_{group}");
                assert_eq!(rig.layers[&id].points[0][0].bone, wrist);
            }
            for suffix in ["", "_2", "_open", "_peace"] {
                let id = format!("hand_{side}{suffix}");
                assert_eq!(rig.layers.get(&id), original.layers.get(&id));
            }
        }
        let rig = Arc::new(rig);
        let authored = evaluate_ik(&rig);
        let mut pose_left = Vec::new();
        let mut pose_right = Vec::new();
        let mut deformer = Live2DDeformState::new(manifest);
        deformer.sync_shared_skeleton(&rig);
        let mut frame = Live2DFrameOutput::default();
        let mut params = Live2DParams::default();
        params.set("ParamArmR", 0.8);
        params.set("ParamElbowR", 0.94);
        params.set("ParamForearmSwayR", -0.6);
        evaluate_driven_pose(&rig, &authored, &params, &mut pose_left);
        avatar_animation::skeleton2d::project_front_arms(&rig, &authored, &params, &mut pose_left);
        params.set("ParamForearmSwayR", 0.6);
        evaluate_driven_pose(&rig, &authored, &params, &mut pose_right);
        avatar_animation::skeleton2d::project_front_arms(&rig, &authored, &params, &mut pose_right);
        let wrist = rig.layers["hand_R"].points[0][0].bone;
        assert!(
            pose_right[wrist].head[0] - pose_left[wrist].head[0] > 40.0,
            "ParamForearmSwayR must swing the raised forearm + wrist together"
        );
        deformer.evaluate(&params, 0., true, &[], &mut frame);
        deformer.apply_shared_skeleton(&rig, &pose_right, &mut frame);
        assert!(frame.hand3d.iter().all(Option::is_none));
        assert!(frame.vertices.iter().all(|v| v.position.iter().all(|x| x.is_finite())));
    }
}
