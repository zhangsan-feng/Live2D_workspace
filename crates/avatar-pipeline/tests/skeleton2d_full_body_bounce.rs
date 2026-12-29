use std::path::{Path, PathBuf};
use std::sync::Arc;

use avatar_animation::{Live2DRuntimeDriver, skeleton2d::evaluate_ik};
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::{
    Live2DMotionPlayer, Live2DParams, Live2DTrackingMode, SceneState,
    live2d::{
        Live2DDeformState, Live2DFrameOutput,
        skeleton2d::{SkeletonRig, generate_default_skeleton},
    },
};

fn qingxiao_048_rig_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json")
}

#[test]
#[ignore]
fn export_qingxiao_048_skeleton2d_and_bounce_motion() {
    let rig_path = qingxiao_048_rig_path();
    let raw = std::fs::read_to_string(&rig_path)
        .unwrap_or_else(|e| panic!("failed reading {}: {e}", rig_path.display()));
    let mut doc: serde_json::Value = serde_json::from_str(&raw).expect("parse rig json value");
    let bounce_clip = serde_json::json!({
        "id": "qingxiao_skeleton_bounce",
        "name": "Qingxiao Smooth Arm & Sleeve Showcase",
        "nameZh": "仙袂柔臂弹性秀",
        "description": "仿 remlab 柔弧屈肘与袖纱尾流演示：柔和起势 → 右臂轻抬挥手 → 左臂比耶呼应 → 双臂舒展拂袖 → 优雅归位（腿部保持原态）",
        "duration": 10.0,
        "loop": true,
        "beats": [
            {"t": 0.0, "label": "01 · 柔和起势"},
            {"t": 2.2, "label": "02 · 右臂柔弧挥手"},
            {"t": 4.8, "label": "03 · 左臂轻扬比耶"},
            {"t": 7.2, "label": "04 · 双臂舒展拂袖"},
            {"t": 8.9, "label": "05 · 优雅归位"}
        ],
        "tracks": {
            "ParamBodyPosY": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.0, "v": -0.10, "ease": "easeInOut"},
                {"t": 2.4, "v": 0.08, "ease": "easeInOut"},
                {"t": 4.8, "v": -0.08, "ease": "easeInOut"},
                {"t": 7.4, "v": 0.14, "ease": "easeInOut"},
                {"t": 8.8, "v": -0.04, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamBodyPosX": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 2.6, "v": -0.14, "ease": "easeInOut"},
                {"t": 5.2, "v": 0.14, "ease": "easeInOut"},
                {"t": 7.6, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamBodyAngleZ": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.2, "v": -2.5, "ease": "easeInOut"},
                {"t": 2.8, "v": 5.0, "ease": "easeInOut"},
                {"t": 5.4, "v": -5.0, "ease": "easeInOut"},
                {"t": 7.6, "v": 2.5, "ease": "easeInOut"},
                {"t": 9.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamBodyAngleX": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 2.8, "v": -6.0, "ease": "easeInOut"},
                {"t": 5.4, "v": 6.0, "ease": "easeInOut"},
                {"t": 7.6, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamAngleX": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.2, "v": -6.0, "ease": "easeInOut"},
                {"t": 2.9, "v": 11.0, "ease": "easeInOut"},
                {"t": 5.4, "v": -11.0, "ease": "easeInOut"},
                {"t": 7.6, "v": 3.0, "ease": "easeInOut"},
                {"t": 9.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamAngleY": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.0, "v": -5.0, "ease": "easeInOut"},
                {"t": 2.9, "v": 6.0, "ease": "easeInOut"},
                {"t": 5.4, "v": 7.0, "ease": "easeInOut"},
                {"t": 7.6, "v": 9.0, "ease": "easeInOut"},
                {"t": 9.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamAngleZ": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.2, "v": -6.0, "ease": "easeInOut"},
                {"t": 2.9, "v": 9.0, "ease": "easeInOut"},
                {"t": 5.4, "v": -10.0, "ease": "easeInOut"},
                {"t": 7.6, "v": 5.0, "ease": "easeInOut"},
                {"t": 9.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamArmR": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.1, "v": 0.18, "ease": "easeInOut"},
                {"t": 2.6, "v": 0.64, "ease": "easeInOut"},
                {"t": 4.2, "v": 0.58, "ease": "easeInOut"},
                {"t": 5.2, "v": 0.12, "ease": "easeInOut"},
                {"t": 7.4, "v": 0.50, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.05, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamElbowR": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.1, "v": 0.28, "ease": "easeInOut"},
                {"t": 2.7, "v": 0.86, "ease": "easeInOut"},
                {"t": 4.2, "v": 0.78, "ease": "easeInOut"},
                {"t": 5.2, "v": 0.18, "ease": "easeInOut"},
                {"t": 7.5, "v": 0.74, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.08, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamWristR": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 2.7, "v": 0.42, "ease": "easeInOut"},
                {"t": 3.3, "v": -0.38, "ease": "easeInOut"},
                {"t": 3.9, "v": 0.40, "ease": "easeInOut"},
                {"t": 4.6, "v": 0.0, "ease": "easeInOut"},
                {"t": 7.5, "v": 0.28, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamArmL": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.1, "v": 0.18, "ease": "easeInOut"},
                {"t": 2.8, "v": 0.22, "ease": "easeInOut"},
                {"t": 5.1, "v": 0.66, "ease": "easeInOut"},
                {"t": 6.4, "v": 0.58, "ease": "easeInOut"},
                {"t": 7.4, "v": 0.50, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.05, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamElbowL": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 1.1, "v": 0.28, "ease": "easeInOut"},
                {"t": 2.8, "v": 0.32, "ease": "easeInOut"},
                {"t": 5.2, "v": 0.88, "ease": "easeInOut"},
                {"t": 6.4, "v": 0.80, "ease": "easeInOut"},
                {"t": 7.5, "v": 0.74, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.08, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamWristL": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 5.2, "v": 0.34, "ease": "easeInOut"},
                {"t": 5.9, "v": -0.26, "ease": "easeInOut"},
                {"t": 6.5, "v": 0.20, "ease": "easeInOut"},
                {"t": 7.5, "v": -0.28, "ease": "easeInOut"},
                {"t": 8.9, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamHandRGesture": [
                {"t": 0.0, "v": 0.0, "ease": "step"},
                {"t": 2.3, "v": 1.0, "ease": "step"},
                {"t": 4.8, "v": 0.0, "ease": "step"},
                {"t": 7.0, "v": 1.0, "ease": "step"},
                {"t": 8.9, "v": 0.0, "ease": "step"},
                {"t": 10.0, "v": 0.0, "ease": "step"}
            ],
            "ParamHandLGesture": [
                {"t": 0.0, "v": 0.0, "ease": "step"},
                {"t": 2.4, "v": 1.0, "ease": "step"},
                {"t": 4.9, "v": 4.0, "ease": "step"},
                {"t": 7.0, "v": 1.0, "ease": "step"},
                {"t": 8.9, "v": 0.0, "ease": "step"},
                {"t": 10.0, "v": 0.0, "ease": "step"}
            ],
            "ParamEyeLSmile": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 2.8, "v": 0.45, "ease": "easeInOut"},
                {"t": 5.4, "v": 0.65, "ease": "easeInOut"},
                {"t": 7.6, "v": 0.72, "ease": "easeInOut"},
                {"t": 9.2, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamEyeRSmile": [
                {"t": 0.0, "v": 0.0, "ease": "easeInOut"},
                {"t": 2.8, "v": 0.45, "ease": "easeInOut"},
                {"t": 5.4, "v": 0.65, "ease": "easeInOut"},
                {"t": 7.6, "v": 0.72, "ease": "easeInOut"},
                {"t": 9.2, "v": 0.0, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.0, "ease": "easeInOut"}
            ],
            "ParamMouthForm": [
                {"t": 0.0, "v": 0.2, "ease": "easeInOut"},
                {"t": 2.8, "v": 0.72, "ease": "easeInOut"},
                {"t": 5.4, "v": 0.82, "ease": "easeInOut"},
                {"t": 7.6, "v": 0.85, "ease": "easeInOut"},
                {"t": 9.4, "v": 0.2, "ease": "easeInOut"},
                {"t": 10.0, "v": 0.2, "ease": "easeInOut"}
            ]
        }
    });
    let motions = doc
        .get_mut("motions")
        .and_then(|v| v.as_array_mut())
        .expect("motions array in rig.json");
    if let Some(pos) = motions
        .iter()
        .position(|m| m.get("id").and_then(|v| v.as_str()) == Some("qingxiao_skeleton_bounce"))
    {
        motions[pos] = bounce_clip;
    } else {
        let insert_at = motions.len().min(1);
        motions.insert(insert_at, bounce_clip);
    }
    let updated_rig = serde_json::to_string(&doc).expect("serialize rig.json");
    std::fs::write(&rig_path, updated_rig).expect("write updated rig.json");

    let manifest = parse_rig_manifest_str(
        &std::fs::read_to_string(&rig_path).expect("re-read rig.json"),
        "清宵",
    )
    .expect("parse updated rig.json");
    let skeleton = generate_default_skeleton(&manifest);
    assert!(skeleton.valid(), "generated skeleton invalid");
    let out_path = rig_path.parent().unwrap().join("skeleton2d.json");
    let json = serde_json::to_string(&skeleton).expect("serialize skeleton2d");
    std::fs::write(&out_path, json).expect("write skeleton2d.json");
    println!(
        "Exported {} ({} bones, {} bound layers, {} colliders)",
        out_path.display(),
        skeleton.bones.len(),
        skeleton.layers.len(),
        skeleton.colliders.len()
    );
}

#[test]
fn qingxiao_048_smooth_arm_bend_and_wake_run_cleanly() {
    let rig_path = qingxiao_048_rig_path();
    if !rig_path.exists() {
        return;
    }
    let manifest =
        parse_rig_manifest_str(&std::fs::read_to_string(&rig_path).unwrap(), "清宵").unwrap();
    let skel: SkeletonRig = serde_json::from_str(
        &std::fs::read_to_string(rig_path.with_file_name("skeleton2d.json")).unwrap(),
    )
    .unwrap();
    assert!(skel.valid());
    // Legs remain statically untouched (bound to root).
    assert!(!skel.bones.iter().any(|b| b.name == "右大腿"));
    let hand_r_idx = skel.bones.iter().position(|b| b.name == "右手").unwrap();
    let drape_r_idx = skel.bones.iter().position(|b| b.name == "右袖纱").unwrap();

    let mut player = Live2DMotionPlayer::default();
    player.set_clips_with_rig(&manifest.motions);
    let bounce_idx = player
        .clips()
        .iter()
        .position(|m| m.id == "qingxiao_skeleton_bounce")
        .expect("qingxiao_skeleton_bounce clip present in player");
    player.select_clip(bounce_idx, None);
    player.set_speed(1.0);

    let skel_arc = Arc::new(skel);
    let authored = Arc::new(evaluate_ik(&skel_arc));
    let mut scene = SceneState::default();
    scene.live2d.skeleton = skel_arc.clone();
    scene.live2d.skeleton_authored = authored.clone();
    scene.live2d.skeleton_pose = authored.clone();
    scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
    scene.auto_idle = false;
    scene.enable_physics = true;

    let mut driver = Live2DRuntimeDriver::new(Default::default());
    let mut deform = Live2DDeformState::new(manifest);
    deform.sync_shared_skeleton(&skel_arc);
    let mut frame = Live2DFrameOutput::default();

    let mut max_hand_r = 0.0f32;
    let mut max_drape_r = 0.0f32;
    let mut saw_hand_r_open = false;
    let mut saw_hand_l_open = false;
    let parts_snapshot = deform.manifest().parts.clone();
    for step in 0..300 {
        scene.live2d.manual_params = player.step(1.0 / 60.0, &Live2DParams::default());
        driver.step(1.0 / 60.0, &mut scene);
        let p = &scene.live2d.skeleton_pose;
        max_hand_r = max_hand_r.max(p[hand_r_idx].angle.abs());
        max_drape_r = max_drape_r.max(p[drape_r_idx].angle.abs());
        if step % 15 == 0 {
            deform.evaluate(&scene.live2d.params, step as f32 / 60.0, true, &[], &mut frame);
            deform.apply_shared_skeleton_with_authored(&skel_arc, p, &authored, &mut frame);
            assert!(
                frame
                    .vertices
                    .iter()
                    .all(|v| v.position[0].is_finite() && v.position[1].is_finite())
            );
            // Native 2D painted gesture sprites are preferred over 3D hands for gestures 0..=4.
            assert!(frame.hand3d[0].is_none() && frame.hand3d[1].is_none());
            for d in &frame.draw_items {
                let id = parts_snapshot[d.part_index].id.as_str();
                if id == "hand_R_open" {
                    saw_hand_r_open = true;
                }
                if id == "hand_L_open" || id == "hand_L_peace" {
                    saw_hand_l_open = true;
                }
            }
        }
    }
    assert!(max_hand_r > 0.2, "right hand should articulate, got {max_hand_r}");
    assert!(max_drape_r > 0.08, "right sleeve drape should bounce, got {max_drape_r}");
    assert!(
        saw_hand_r_open && saw_hand_l_open,
        "native 2D hand gestures should activate during bounce motion: R={saw_hand_r_open} L={saw_hand_l_open}"
    );
}
