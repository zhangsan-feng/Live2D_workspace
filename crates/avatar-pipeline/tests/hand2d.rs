use avatar_animation::skeleton2d::{evaluate_driven_pose, evaluate_ik, project_front_arms};
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::live2d::{
    Live2DDeformState, Live2DFrameOutput, Live2DParams, RigManifest,
    motion::{sample_track, studio_motion_clips},
    skeleton2d::{
        LayerSkin, bind_hand_fingers, generate_arm_skeleton, generate_default_skeleton, length, sub,
    },
};
use avatar_tracking::OpenPoseFrame;
use serde_json::json;
use std::sync::Arc;

fn fixture(ids: &[&str]) -> RigManifest {
    let mut parts = vec![
        json!({"id":"arm_R","group":"body","pivot":[100,200],"bounds":{"x":80,"y":200,"w":40,"h":100}}),
        json!({"id":"arm_R_forearm","group":"body","pivot":[100,300],"bounds":{"x":80,"y":300,"w":40,"h":100}}),
    ];
    for id in ids {
        let y = if id.ends_with("proximal") {
            435
        } else if id.ends_with("mid") {
            453
        } else if id.ends_with("distal") {
            471
        } else {
            400
        };
        parts.push(json!({
            "id":id, "group":"body", "pivot":[100,y], "meshCols":10,"meshRows":10,
            "visible": !id.contains("_open") && !id.contains("_back"),
            "bounds":{"x":70,"y":y,"w":60,"h":if y == 400 { 90 } else { 18 }}
        }));
    }
    parse_rig_manifest_str(
        &json!({
            "schema":2, "canvasWidth":400, "canvasHeight":600,
            "headPivot":[200,100], "neckPivot":[200,140], "parts":parts
        })
        .to_string(),
        "hand2d",
    )
    .unwrap()
}

#[test]
fn finger_chains_follow_their_parent_and_shorten_in_front_projection() {
    let mut ids = vec!["hand_R".to_string(), "hand_R_2".to_string()];
    for name in ["thumb", "index", "middle", "ring", "pinky"] {
        for segment in ["proximal", "mid", "distal"] {
            if name == "thumb" && segment == "mid" {
                continue;
            }
            ids.push(format!("hand_R_{name}_{segment}"));
        }
    }
    let manifest = fixture(&ids.iter().map(String::as_str).collect::<Vec<_>>());
    let rig = generate_default_skeleton(&manifest);
    assert!(rig.valid());
    let wrist = rig.layers["hand_R"].points[0][0].bone;
    assert_eq!(rig.layers["hand_R_2"], LayerSkin::rigid(wrist));
    let fingers = rig
        .bones
        .iter()
        .filter(|b| b.driver.as_ref().is_some_and(|d| d.param.ends_with("Curl")))
        .count();
    assert_eq!(fingers, 14);
    let root = rig.layers["hand_R_index_proximal"].points[0][0].bone;
    let mid = rig.layers["hand_R_index_mid"].points[0][0].bone;
    let tip = rig.layers["hand_R_index_distal"].points[0][0].bone;
    assert_eq!(rig.bones[root].parent, Some(wrist));
    assert_eq!(rig.bones[mid].parent, Some(root));
    assert_eq!(rig.bones[tip].parent, Some(mid));
    let mut params = Live2DParams::default();
    params.set("ParamHandRFinger2Curl", 1.0);
    params.set("ParamHandRSpread", 0.85);
    params.set("ParamArmR", 0.8);
    params.set("ParamElbowR", 0.9);
    let rest = evaluate_ik(&rig);
    let mut pose = Vec::new();
    evaluate_driven_pose(&rig, &rest, &params, &mut pose);
    let pinky = rig.layers["hand_R_pinky_proximal"].points[0][0].bone;
    assert!(pose[pinky].angle - pose[wrist].angle > 0.2);
    project_front_arms(&rig, &rest, &params, &mut pose);
    for (a, b) in [(root, mid), (mid, tip)] {
        assert!(length(sub(pose[a].tail, pose[b].head)) < 0.001);
        assert!((pose[b].angle - pose[a].angle).abs() > 0.1);
    }
    assert!(
        length(sub(pose[tip].tail, pose[tip].head))
            < 0.7 * length(sub(rest[tip].tail, rest[tip].head))
    );
}

#[test]
fn grouped_and_whole_hands_preserve_wrist_and_painted_weights() {
    let mut manifest = fixture(&[
        "hand_R",
        "hand_R_2",
        "hand_R_3",
        "hand_R_4",
        "hand_R_5",
        "hand_R_other",
    ]);
    // Separately cropped finger layers get independent finger bones.
    for (idx, x) in [(4, 82.), (5, 96.), (6, 110.)] {
        manifest.parts[idx].bounds.x = x;
        manifest.parts[idx].bounds.w = 18.;
        manifest.parts[idx].pivot = [x + 9., 442.];
    }
    manifest.parts.last_mut().unwrap().name_zh = "右手小指".into();
    let mut rig = generate_default_skeleton(&manifest);
    let wrist = rig.layers["hand_R"].points[0][0].bone;
    for (id, i) in [
        ("hand_R_3", 1),
        ("hand_R_4", 2),
        ("hand_R_5", 4),
        ("hand_R_other", 5),
    ] {
        let index = rig.layers[id].points[0][0].bone;
        assert_eq!(rig.bones[index].parent, Some(wrist));
        assert_eq!(
            rig.bones[index].driver.as_ref().unwrap().param,
            format!("ParamHandRFinger{i}Curl")
        );
    }
    // Co-bounded soft-feathered slices sharing the exact full-hand bounds and wrist
    // pivot (e.g. Qingxiao's hand_R..hand_R_5) stay united on the wrist bone to avoid seam tearing.
    let co_bounded = fixture(&["hand_R", "hand_R_2", "hand_R_3", "hand_R_4", "hand_R_5"]);
    let co_rig = generate_default_skeleton(&co_bounded);
    let co_wrist = co_rig.layers["hand_R"].points[0][0].bone;
    for id in ["hand_R_2", "hand_R_3", "hand_R_4", "hand_R_5"] {
        assert_eq!(co_rig.layers[id], LayerSkin::rigid(co_wrist));
    }
    let count = rig.bones.len();
    bind_hand_fingers(&mut rig, &manifest.parts);
    assert_eq!(rig.bones.len(), count);
    let mut painted = LayerSkin::rigid(wrist);
    painted.points[0] = rig.layers["hand_R_3"].points[0];
    rig.layers.insert("hand_R_4".into(), painted.clone());
    bind_hand_fingers(&mut rig, &manifest.parts);
    assert_eq!(rig.layers["hand_R_4"], painted);
    let whole = generate_default_skeleton(&fixture(&["hand_R"]));
    assert!(
        !whole
            .bones
            .iter()
            .any(|b| b.driver.as_ref().is_some_and(|d| d.param.ends_with("Curl")))
    );
}

fn opacity(frame: &Live2DFrameOutput, index: usize) -> f32 {
    frame
        .draw_items
        .iter()
        .find(|d| d.part_index == index)
        .map_or(0.0, |d| d.opacity)
}

fn vertex(
    frame: &Live2DFrameOutput,
    state: &Live2DDeformState,
    index: usize,
    uv: [f32; 2],
) -> [f32; 2] {
    let draw = frame
        .draw_items
        .iter()
        .find(|d| d.part_index == index)
        .unwrap();
    let start = draw.index_start as usize;
    state.static_indices()[start..start + draw.index_count as usize]
        .iter()
        .map(|&i| frame.vertices[i as usize])
        .find(|v| v.uv == uv)
        .unwrap()
        .position
}

#[test]
fn gesture_fade_is_reversible_and_missing_art_returns_to_base() {
    let mut state = Live2DDeformState::new(fixture(&["hand_R", "hand_R_open"]));
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    state.evaluate(&params, 0., true, &[], &mut frame);
    params.set("ParamHandRGesture", 1.0);
    for i in 1..=9 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
        assert!((opacity(&frame, 2) + opacity(&frame, 3) - 1.0).abs() < 0.005);
        if i == 4 {
            assert!((0.3..0.6).contains(&opacity(&frame, 3)));
            assert!(state.has_time_animated_geometry());
        }
    }
    assert_eq!(opacity(&frame, 3), 1.0);
    params.set("ParamHandRGesture", 4.0);
    for i in 10..=20 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
    }
    assert_eq!(opacity(&frame, 2), 1.0);
    assert_eq!(opacity(&frame, 3), 0.0);
    state.evaluate(&params, 0.4, true, &["hand_R".into()], &mut frame);
    assert_eq!(opacity(&frame, 2), 0.0);
}

#[test]
fn palm_and_back_blend_at_edge_and_whole_hand_curls_without_moving_wrist() {
    let manifest = fixture(&["hand_R_palm", "hand_R_back"]);
    let rig = Arc::new(generate_default_skeleton(&manifest));
    let pose = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    let mut sample = |t: f32, params: &Live2DParams| {
        state.evaluate(params, t, true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
        let index = if opacity(&frame, 2) > 0.0 { 2 } else { 3 };
        let point = |uv| vertex(&frame, &state, index, uv);
        let width = length(sub(point([1., 1.]), point([0., 1.])));
        let wrist = point([0.5, 0.]);
        let span = length(sub(point([0.5, 1.]), wrist));
        (width, wrist, span, opacity(&frame, 2), opacity(&frame, 3))
    };
    let rest = sample(0., &params);
    params.set("ParamHandRFlip", -0.5);
    let edge = sample(0.02, &params);
    assert!(edge.0 < rest.0 * 0.35);
    assert!((edge.3 - 0.5).abs() < 0.01 && (edge.4 - 0.5).abs() < 0.01);
    params.set("ParamHandRFlip", -1.0);
    let back = sample(0.04, &params);
    assert_eq!((back.3, back.4), (0., 1.));
    assert!((back.0 - rest.0).abs() < 0.01);
    for i in 1..=5 {
        params.set(&format!("ParamHandRFinger{i}Curl"), 1.0);
    }
    let mut curled = back;
    for i in 3..=30 {
        curled = sample(i as f32 / 60., &params);
    }
    assert!(curled.2 < rest.2 * 0.8);
    assert!(length(sub(curled.1, rest.1)) < 0.01);
}

#[test]
fn studio_poses_drive_ergonomic_forearm_wave_and_un_squashed_hands() {
    for clip in studio_motion_clips()
        .into_iter()
        .filter(|c| ["wave", "peace_both"].contains(&c.id.as_str()))
    {
        let value = |id: &str| sample_track(&clip.tracks[id], 1.0);
        // Painted palm-facing poses keep flip neutral so hands are never crushed narrow.
        assert_eq!(value("ParamHandRFlip"), 0.);
        assert!(value("ParamHandRFinger1Curl") > 0.);
        if clip.id == "peace_both" {
            for step in 0..=280 {
                let t = step as f32 / 100.;
                let gesture = sample_track(&clip.tracks["ParamHandRGesture"], t);
                assert!(gesture == 0. || gesture == 4.);
            }
            assert_eq!(value("ParamHandLFinger2Curl"), 0.);
            assert_eq!(value("ParamHandLFinger3Curl"), 0.);
            assert!(value("ParamHandLFinger5Curl") > 0.75);
            assert!(value("ParamHandLSpread") > 0.6);
        } else {
            // Ergonomic wave swings the raised forearm laterally around the elbow
            // while keeping wrist follow-through gentle and lagged.
            let sway_neg = sample_track(&clip.tracks["ParamForearmSwayR"], 0.58);
            let sway_pos = sample_track(&clip.tracks["ParamForearmSwayR"], 0.88);
            assert!(sway_neg < -0.4 && sway_pos > 0.6);
            for step in 0..=280 {
                let w = sample_track(&clip.tracks["ParamWristR"], step as f32 / 100.);
                assert!(w.abs() <= 0.32, "wrist wave should stay ergonomic, got {w}");
            }
            assert!(!clip.tracks.contains_key("ParamHandLFlip"));
        }
    }
}

#[test]
fn openpose_hands_are_optional_and_confidence_gated() {
    let mut body = vec![0.; 75];
    for (i, p) in [(5, [0., 0., 1.]), (6, [0., 10., 1.]), (7, [10., 10., 1.])] {
        body[i * 3..i * 3 + 3].copy_from_slice(&p);
    }
    let mut hand = vec![0.; 63];
    hand[..3].copy_from_slice(&[10., 10., 1.]);
    for i in 0..5 {
        for j in 0..4 {
            let start = (1 + i * 4 + j) * 3;
            hand[start..start + 3].copy_from_slice(&[
                20. + j as f32,
                10. + (i as f32 - 2.) * (j as f32 + 1.),
                1.,
            ]);
        }
    }
    hand[3 * 3..3 * 3 + 3].copy_from_slice(&[21., 8., 1.]);
    hand[4 * 3..4 * 3 + 3].copy_from_slice(&[20., 8., 1.]);
    hand[16 * 3 + 2] = 0.1;
    let legacy: OpenPoseFrame =
        serde_json::from_value(json!({"people":[{"pose_keypoints_2d":body}]})).unwrap();
    assert!(!legacy.parameters().contains_key("ParamElbowL"));
    let tracked: OpenPoseFrame = serde_json::from_value(json!({"people":[{
        "pose_keypoints_2d":body, "hand_left_keypoints_2d":hand, "hand_right_keypoints_2d":null
    }]}))
    .unwrap();
    let p = tracked.parameters();
    assert!(p["ParamElbowL"] > 0.9);
    assert_eq!(p["ParamWristL"], 0.);
    assert!(p["ParamHandLFinger1Curl"] > 0.5);
    assert_eq!(p["ParamHandLFinger3Curl"], 0.);
    assert!(!p.contains_key("ParamHandLFinger4Curl"));
    assert!(p["ParamHandLSpread"] > 0.5);
    assert!(!p.contains_key("ParamHandRSpread"));
}

#[test]
fn open_wrist_swaps_reanchor_the_2d_hand_and_baked_swaps_hide_it() {
    let mut manifest = fixture(&["hand_R"]);
    let mut raised = manifest.parts[0].clone();
    raised.id = "arm_R_up".into();
    raised.visible = false;
    raised.wrist_anchor = Some([160., 220.]);
    raised.wrist_dir = Some([0., -1.]);
    let mut chest = raised.clone();
    chest.id = "arm_R_chest".into();
    chest.wrist_anchor = None;
    manifest.parts.extend([raised, chest]);
    let rig = Arc::new(generate_default_skeleton(&manifest));
    let pose = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    params.set("ParamArmR", 0.78);
    for i in 0..60 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
    }
    let wrist = vertex(&frame, &state, 2, [0.5, 0.]);
    let tip = vertex(&frame, &state, 2, [0.5, 1.]);
    assert!(length(sub(wrist, [160., 220.])) < 0.01);
    assert!(tip[1] < wrist[1] - 60.);
    assert!(frame.hand3d.iter().all(Option::is_none));
    params.set("ParamChestHeart", 1.);
    let mut previous = 1.0;
    for i in 60..120 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
        let alpha = opacity(&frame, 2);
        assert!(alpha <= previous + 0.001 && previous - alpha < 0.25);
        previous = alpha;
    }
    assert!(opacity(&frame, 4) > 0.99);
    assert!(opacity(&frame, 2) < 0.01);
    assert!(frame.hand3d.iter().all(Option::is_none));
}

#[test]
fn single_arm_keeps_the_sleeve_and_deforms_the_distal_region() {
    let mut manifest = fixture(&[]);
    manifest.parts.truncate(1);
    manifest.parts[0].bounds.h = 300.;
    let rig = Arc::new(generate_default_skeleton(&manifest));
    let pose = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    state.evaluate(&params, 0., true, &[], &mut frame);
    let rest = frame.vertices.clone();
    for i in 1..=5 {
        params.set(&format!("ParamHandRFinger{i}Curl"), 1.);
    }
    for i in 1..30 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
    }
    state.apply_shared_skeleton(&rig, &pose, &mut frame);
    assert!(frame.hand3d.iter().all(Option::is_none));
    assert!(frame.draw_items.iter().all(|d| d.v_clip[1] >= 0.));
    assert!(
        frame
            .vertices
            .iter()
            .zip(&rest)
            .filter(|(v, _)| v.uv[1] < 0.65)
            .all(|(a, b)| length(sub(a.position, b.position)) < 0.01)
    );
    assert!(
        frame
            .vertices
            .iter()
            .zip(&rest)
            .any(|(a, b)| a.uv[1] > 0.95 && a.position[1] < b.position[1] - 10.)
    );
}

#[test]
fn projected_finger_meshes_share_joints_during_spread_curl_and_flip() {
    let manifest = fixture(&[
        "hand_R",
        "hand_R_finger2_proximal",
        "hand_R_finger2_mid",
        "hand_R_finger2_distal",
    ]);
    let rig = Arc::new(generate_arm_skeleton(&manifest));
    assert!(rig.valid());
    let rest = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut params = Live2DParams::default();
    let mut pose = Vec::new();
    let mut frame = Live2DFrameOutput::default();
    for i in 0..=60 {
        let t = i as f32 / 60.;
        params.set("ParamHandRFinger2Curl", t);
        params.set("ParamHandRSpread", 2. * t - 1.);
        params.set("ParamHandRFlip", t);
        params.set("ParamArmR", 0.82 * t);
        params.set("ParamElbowR", 0.98 * t);
        params.set("ParamBodyAngleZ", 8. * t);
        evaluate_driven_pose(&rig, &rest, &params, &mut pose);
        project_front_arms(&rig, &rest, &params, &mut pose);
        state.evaluate(&params, t, true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
        for j in 3..5 {
            let tip = vertex(&frame, &state, j, [0.5, 1.]);
            let next = vertex(&frame, &state, j + 1, [0.5, 0.]);
            assert!(
                length(sub(tip, next)) < 0.01,
                "frame {i} joint {j}: {tip:?} {next:?}"
            );
        }
    }
}

#[test]
fn raised_gesture_variants_with_different_pivots_share_the_wrist() {
    let mut manifest = fixture(&[
        "hand_R",
        "hand_R_open",
        "hand_R_point",
        "hand_R_fist",
        "hand_R_peace",
    ]);
    for (i, part) in manifest.parts[3..].iter_mut().enumerate() {
        part.pivot = [110. + i as f32, 407.];
        part.bounds.x = part.pivot[0] - 30.;
        part.bounds.y = part.pivot[1];
        part.visible = false;
    }
    let rig = Arc::new(generate_arm_skeleton(&manifest));
    let rest = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut params = Live2DParams::default();
    params.set("ParamArmR", 0.82);
    params.set("ParamElbowR", 0.98);
    params.set("ParamHandRFlip", 0.5);
    let mut pose = Vec::new();
    evaluate_driven_pose(&rig, &rest, &params, &mut pose);
    project_front_arms(&rig, &rest, &params, &mut pose);
    let mut frame = Live2DFrameOutput::default();
    for i in 0..=50 {
        params.set("ParamHandRGesture", (i / 10) as f32);
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
        for index in 2..=6 {
            if opacity(&frame, index) > 0. {
                let pivot = vertex(&frame, &state, index, [0.5, 0.]);
                let tip = vertex(&frame, &state, index, [0.5, 1.]);
                let joint = vertex(&frame, &state, 1, [0.5, 1.]);
                assert!(
                    length(sub(pivot, joint)) < 0.01,
                    "frame {i} layer {index} pivot {pivot:?} joint {joint:?}"
                );
                assert!(tip[1] < pivot[1]);
            }
        }
    }
}

#[test]
fn alternate_fingers_use_their_own_pivots_and_chinese_names() {
    let mut manifest = fixture(&[
        "hand_R",
        "hand_R_食指根节",
        "hand_R_open",
        "hand_R_open_index_proximal",
        "hand_R_无名指与小指",
    ]);
    manifest.parts[3].pivot = [108., 438.];
    manifest.parts[5].pivot = [126., 431.];
    let rig = generate_arm_skeleton(&manifest);
    assert!(rig.valid());
    for (i, name) in [(3, "hand_R_食指根节"), (5, "hand_R_open_index_proximal")] {
        let bone = &rig.bones[rig.layers[name].points[0][0].bone];
        assert_eq!(bone.head, manifest.parts[i].pivot);
        assert_eq!(bone.driver.as_ref().unwrap().param, "ParamHandRFinger2Curl");
    }
    let pair = &rig.bones[rig.layers["hand_R_无名指与小指"].points[0][0].bone];
    assert!(pair.name.contains("双指"));
}

#[test]
fn whole_hand_spreads_and_curls_without_inverting_the_grid() {
    let mut state = Live2DDeformState::new(fixture(&["hand_R"]));
    let mut frame = Live2DFrameOutput::default();
    let mut params = Live2DParams::default();
    state.evaluate(&params, 0., true, &[], &mut frame);
    let width = |f: &Live2DFrameOutput, state: &Live2DDeformState| {
        length(sub(
            vertex(f, state, 2, [1., 1.]),
            vertex(f, state, 2, [0., 1.]),
        ))
    };
    let rest = width(&frame, &state);
    params.set("ParamHandRSpread", 1.);
    for i in 1..=25 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
    }
    assert!(width(&frame, &state) > rest * 1.2);
    params.set("ParamHandRSpread", -1.);
    for i in 1..=5 {
        params.set(&format!("ParamHandRFinger{i}Curl"), 1.);
    }
    for i in 26..=50 {
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
    }
    assert!(width(&frame, &state) < rest * 0.75);
    let draw = &frame.draw_items[2];
    let start = draw.index_start as usize;
    for triangle in state.static_indices()[start..start + draw.index_count as usize].chunks_exact(3)
    {
        let [a, b, c] = [0, 1, 2].map(|i| frame.vertices[triangle[i] as usize]);
        let area = |p: [f32; 2], q: [f32; 2]| p[0] * q[1] - p[1] * q[0];
        assert!(
            area(sub(b.uv, a.uv), sub(c.uv, a.uv))
                * area(sub(b.position, a.position), sub(c.position, a.position))
                > 0.
        );
    }
}

#[test]
fn a_baked_raised_arm_does_not_replace_the_live_heart_pose() {
    let mut manifest = fixture(&["hand_R", "hand_R_3", "hand_R_4", "hand_R_5"]);
    let mut raised = manifest.parts[0].clone();
    raised.id = "arm_R_up".into();
    raised.visible = false;
    manifest.parts.push(raised);
    let rig = Arc::new(generate_arm_skeleton(&manifest));
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let pose = evaluate_ik(&rig);
    let mut params = Live2DParams::default();
    params.set("ParamArmR", 0.82);
    let mut frame = Live2DFrameOutput::default();
    for i in 0..120 {
        if i == 60 {
            assert!(opacity(&frame, 6) > 0.99);
            assert_eq!(opacity(&frame, 2), 0.);
            params.set("ParamChestHeart", 1.);
        }
        state.evaluate(&params, i as f32 / 60., true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
    }
    assert_eq!(opacity(&frame, 6), 0.);
    assert!(opacity(&frame, 2) > 0.99);
    assert!(frame.hand3d.iter().all(Option::is_none));
}

#[test]
fn chest_heart_pronates_hanging_hand_so_fingers_arch_above_thumb() {
    let manifest = fixture(&["hand_R"]);
    let rig = Arc::new(generate_arm_skeleton(&manifest));
    let rest = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut params = Live2DParams::default();
    let mut frame = Live2DFrameOutput::default();
    state.evaluate(&params, 0.0, true, &[], &mut frame);
    state.apply_shared_skeleton(&rig, &rest, &mut frame);
    let outer_rest = vertex(&frame, &state, 2, [0.0, 0.5]);
    let thumb_rest = vertex(&frame, &state, 2, [1.0, 0.5]);
    assert!(outer_rest[0] < thumb_rest[0]);

    params.set("ParamChestHeart", 1.0);
    state.evaluate(&params, 0.2, true, &[], &mut frame);
    state.apply_shared_skeleton(&rig, &rest, &mut frame);
    let outer_heart = vertex(&frame, &state, 2, [0.0, 0.5]);
    let thumb_heart = vertex(&frame, &state, 2, [1.0, 0.5]);
    // Pronating 180° flips outer-finger and thumb sides across the palm axis so
    // rotating the arm upward puts the 4-finger arch on TOP and the thumb BELOW.
    assert!(
        outer_heart[0] > thumb_heart[0],
        "expected pronated flip: outer={outer_heart:?} thumb={thumb_heart:?}"
    );
    // Mid-lift (`ParamChestHeart = 0.5`) must NOT collapse hand length to zero via vector lerp.
    let mut pose = Vec::new();
    let wrist_bone = rig.layers["hand_R"].points[0][0].bone;
    let rest_len = length(sub(rest[wrist_bone].tail, rest[wrist_bone].head));
    for step in 1..=10 {
        params.set("ParamChestHeart", step as f32 / 10.0);
        params.set("ParamArmR", 0.12 * (step as f32 / 10.0));
        evaluate_driven_pose(&rig, &rest, &params, &mut pose);
        project_front_arms(&rig, &rest, &params, &mut pose);
        let live_len = length(sub(pose[wrist_bone].tail, pose[wrist_bone].head));
        assert!(
            live_len > rest_len * 0.85,
            "hand length collapsed mid-heart at step {step}: live={live_len} rest={rest_len}"
        );
    }
}

#[test]
fn heart_replacement_gesture_slot_5_fades_in_cleanly_when_authored() {
    let mut manifest = fixture(&["hand_R", "hand_R_heart"]);
    manifest.parts[3].visible = false;
    let rig = Arc::new(generate_arm_skeleton(&manifest));
    let pose = evaluate_ik(&rig);
    let mut state = Live2DDeformState::new(manifest);
    state.sync_shared_skeleton(&rig);
    let mut params = Live2DParams::default();
    let mut frame = Live2DFrameOutput::default();
    state.evaluate(&params, 0.0, true, &[], &mut frame);
    state.apply_shared_skeleton(&rig, &pose, &mut frame);
    assert_eq!(opacity(&frame, 2), 1.0);
    assert_eq!(opacity(&frame, 3), 0.0);

    params.set("ParamHandRGesture", 5.0);
    params.set("ParamChestHeart", 1.0);
    for i in 1..=12 {
        state.evaluate(&params, i as f32 / 60.0, true, &[], &mut frame);
        state.apply_shared_skeleton(&rig, &pose, &mut frame);
    }
    assert_eq!(opacity(&frame, 2), 0.0);
    assert_eq!(opacity(&frame, 3), 1.0);
}
