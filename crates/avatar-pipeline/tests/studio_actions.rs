use avatar_animation::{Live2DRuntimeDriver, skeleton2d::evaluate_ik};
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::{
    Live2DTrackingMode, SceneState,
    live2d::{
        Live2DDeformState, Live2DFrameOutput, motion::studio_motion_clips, skeleton2d::SkeletonRig,
    },
};
use std::{path::Path, sync::Arc};

#[test]
fn studio_clock_pauses_changes_speed_and_restarts() {
    let clips = studio_motion_clips();
    assert_eq!(
        clips.iter().map(|m| m.name_zh.as_str()).collect::<Vec<_>>(),
        [
            "眨眼睛",
            "摇头",
            "点头",
            "张嘴",
            "笑",
            "哭",
            "吐舌头",
            "生气",
            "双手比耶",
            "单手打招呼"
        ]
    );
    let mut driver = Live2DRuntimeDriver::new(Default::default());
    let mut scene = SceneState::default();
    scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
    scene.live2d.motion_speed = 1.5;
    for _ in 0..10 {
        driver.step(0.02, &mut scene);
    }
    let clock = scene.live2d.motion_clock;
    assert!((clock[0] - 0.3).abs() < 0.001);
    assert_eq!(clock[1], clips[0].duration);
    scene.live2d.motion_playing = false;
    driver.step(0.04, &mut scene);
    assert_eq!(clock, scene.live2d.motion_clock);
    scene.live2d.motion_request += 1;
    driver.step(0.04, &mut scene);
    assert_eq!(scene.live2d.motion_clock[0], 0.);
}

#[test]
fn qingxiao_face_layers_and_chest_gestures() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json",
    );
    if !path.exists() {
        return;
    }
    let rig = parse_rig_manifest_str(&std::fs::read_to_string(&path).unwrap(), "清宵").unwrap();
    let mut skeleton: SkeletonRig = serde_json::from_str(
        &std::fs::read_to_string(path.with_file_name("skeleton2d.json")).unwrap(),
    )
    .unwrap();
    avatar_core::live2d::skeleton2d::bind_hand_fingers(&mut skeleton, &rig.parts);
    let skel = Arc::new(skeleton);
    let authored = Arc::new(evaluate_ik(&skel));
    let mut scene = SceneState::default();
    scene.live2d.skeleton = skel.clone();
    scene.live2d.skeleton_authored = authored.clone();
    scene.live2d.skeleton_pose = authored.clone();
    scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
    let mut driver = Live2DRuntimeDriver::new(Default::default());
    let mut deform = Live2DDeformState::new(rig.clone());
    deform.sync_shared_skeleton(&skel);
    let mut frame = Live2DFrameOutput::default();
    for (idx, clip) in studio_motion_clips().iter().enumerate() {
        scene.live2d.active_motion_index = idx;
        for step in 1..=60 {
            driver.step(1. / 60., &mut scene);

            let live = &scene.live2d;
            deform.evaluate(&live.params, live.elapsed_sec, true, &[], &mut frame);
            if step < 60 {
                continue;
            }
            deform.apply_shared_skeleton_with_authored(
                &skel,
                &live.skeleton_pose,
                &authored,
                &mut frame,
            );
            let visible = |name: &str| {
                frame
                    .draw_items
                    .iter()
                    .any(|d| rig.parts[d.part_index].id == name)
            };
            assert_eq!(visible("eye_R_tear"), clip.id == "cry", "{}", clip.id);
            assert!(frame.hand3d.iter().all(Option::is_none));
            match clip.id.as_str() {
                "tongue" => assert!(visible("mouth_tongue_out")),
                "mouth_open" => assert!(live.params.get("ParamMouthOpenY") > 0.85),
                "smile" => {
                    assert!(live.params.get("ParamMouthForm") > 0.8);
                    assert!(
                        visible("blush_fx"),
                        "smile should fade in the dedicated blush_fx cheek layer"
                    );
                    let face_blush = frame
                        .draw_items
                        .iter()
                        .find(|d| rig.parts[d.part_index].id == "face_base")
                        .map_or(0.0, |d| d.cheek_blush);
                    assert_eq!(
                        face_blush, 0.0,
                        "dedicated blush layer must disable full-face shader tint"
                    );
                }
                "angry" => assert!(live.params.get("ParamBrowLY") < -0.3),
                "peace_both" => {
                    if rig.capabilities.hand_gestures_r && rig.capabilities.hand_gestures_l {
                        assert!(visible("hand_R_peace") && visible("hand_L_peace"));
                    } else {
                        assert!(visible("hand_R") && visible("hand_L"));
                    }
                }
                "wave" => {
                    if rig.capabilities.hand_gestures_r {
                        assert!(visible("hand_R_open"));
                    } else {
                        assert!(visible("hand_R"));
                    }
                    assert_eq!(live.params.get("ParamHandRFlip"), 0.0);
                    assert!(live.params.get("ParamForearmSwayR").abs() > 0.1);
                }
                _ => {}
            }
        }
    }
}
