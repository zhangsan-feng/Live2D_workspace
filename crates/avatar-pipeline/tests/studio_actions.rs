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
            "双手胸前比爱心",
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
    let skel: Arc<SkeletonRig> = Arc::new(
        serde_json::from_str(
            &std::fs::read_to_string(path.with_file_name("skeleton2d.json")).unwrap(),
        )
        .unwrap(),
    );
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
            if step < 60 {
                continue;
            }
            let live = &scene.live2d;
            deform.evaluate(&live.params, live.elapsed_sec, true, &[], &mut frame);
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
            match clip.id.as_str() {
                "tongue" => assert!(visible("mouth_tongue_out")),
                "mouth_open" => assert!(live.params.get("ParamMouthOpenY") > 0.85),
                "smile" => assert!(live.params.get("ParamMouthForm") > 0.8),
                "angry" => assert!(live.params.get("ParamBrowLY") < -0.3),
                "peace_both" => {
                    if rig.capabilities.hand_gestures_r && rig.capabilities.hand_gestures_l {
                        assert!(visible("hand_R_peace") && visible("hand_L_peace"));
                    } else {
                        assert!(frame.hand3d.iter().all(|h| h.unwrap().gesture == 4.));
                    }
                }
                "chest_heart" => {
                    if rig.capabilities.has_arm_chest_r && rig.capabilities.has_arm_chest_l {
                        assert!(visible("arm_R_chest") && visible("arm_L_chest"));
                        assert!(
                            frame.hand3d[0].is_none() && frame.hand3d[1].is_none(),
                            "painted chest-heart swap should suppress 3D hand to avoid double hands"
                        );
                    } else {
                        let [Some(r), Some(l)] = frame.hand3d else {
                            panic!("missing hands")
                        };
                        for hand in [r, l] {
                            use avatar_core::live2d::hand3d::{
                                Hand3DAnimator, build_anime_hand_mesh, evaluate_hand_3d,
                            };
                            let mesh = build_anime_hand_mesh(hand.side);
                            let pose = Hand3DAnimator::default().step(
                                0.016,
                                hand.gesture,
                                hand.arm_lift,
                                hand.wrist_twist,
                                hand.dir[1],
                            );
                            let mut vertices = vec![];
                            evaluate_hand_3d(&mesh, &pose, &mut vertices);
                            for finger in 0..2 {
                                let tip = mesh.finger_tips[finger];
                                let nearest = mesh
                                    .vertices
                                    .iter()
                                    .enumerate()
                                    .min_by(|(_, a), (_, b)| {
                                        let dist = |p: [f32; 3]| {
                                            (0..3).map(|i| (p[i] - tip[i]).powi(2)).sum::<f32>()
                                        };
                                        dist(a.position).total_cmp(&dist(b.position))
                                    })
                                    .unwrap()
                                    .0;
                                let [x, y, _] = vertices[nearest].position;
                                let cx = hand.wrist[0]
                                    + hand.hand_len
                                        * (hand.dir[0] * y - hand.dir[1] * x * hand.across_scale);
                                assert!((cx - 765.).abs() < 5., "finger {finger} x={cx}");
                            }
                        }
                        assert_eq!([r.gesture, l.gesture], [5., 5.]);
                        assert!(r.wrist[0] < 765. && l.wrist[0] > 765.);
                        assert!(l.wrist[0] - r.wrist[0] < r.hand_len * 1.15);
                        assert!(r.dir[1] < -0.8 && l.dir[1] < -0.8);
                    }
                }
                "wave" => {
                    if rig.capabilities.hand_gestures_r {
                        assert!(visible("hand_R_open"));
                    } else {
                        assert_eq!(frame.hand3d[0].unwrap().gesture, 1.);
                    }
                }
                _ => {}
            }
        }
    }
}
