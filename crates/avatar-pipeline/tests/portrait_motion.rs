use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::{
    Live2DMotionPlayer, Live2DTrackingMode, SceneState,
    live2d::{Live2DDeformState, Live2DFrameOutput},
};
use std::path::Path;

fn select(player: &mut Live2DMotionPlayer, id: &str) {
    let index = player
        .clips()
        .iter()
        .position(|clip| clip.id == id)
        .unwrap();
    player.select_clip(index, None);
    player.set_speed(1.);
}

#[test]
fn gestures_loop_at_rest_and_preserve_authored_indices() {
    let mut player = Live2DMotionPlayer::default();
    let mut authored = player.active_clip().clone();
    authored.id = "authored".into();
    let index = player.clips().len();
    player.set_clips_with_rig(&[authored]);
    assert_eq!(player.active_index(), index);
    for id in ["portrait_shake_nod_10s", "portrait_shake", "portrait_nod"] {
        select(&mut player, id);
        let clip = player.active_clip();
        for keys in clip.tracks.values() {
            assert!(keys.windows(2).all(|w| w[0].t < w[1].t));
            assert!(keys.last().unwrap().t <= clip.duration + 0.0001);
            assert_eq!(keys.first().unwrap().v, keys.last().unwrap().v);
        }
    }
}

#[test]
fn qingxiao_048_portrait_moves_face_and_lowers_eyelids() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
        "../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/rig.json",
    );
    if !path.exists() {
        eprintln!("Local Qingxiao model unavailable, skipping mesh check");
        return;
    }
    let rig = parse_rig_manifest_str(&std::fs::read_to_string(path).unwrap(), "清宵").unwrap();
    let mut player = Live2DMotionPlayer::new(avatar_core::live2d::motion::studio_motion_clips());
    select(&mut player, "portrait_shake");
    let face = rig.parts.iter().position(|p| p.id == "face_base").unwrap();
    let slot = avatar_render_pipeline::SharedLive2DRigHandle::default();
    {
        let mut data = slot.lock().unwrap();
        data.revision = 1;
        data.runtime_meta = Some(avatar_render_pipeline::Live2DRigRuntimeMeta {
            strand_geometry: Some(std::sync::Arc::new(rig.clone())),
            physics: rig.physics.clone(),
            physics_fps: rig.physics_fps,
            hair_physics: rig.render.hair_physics,
            head_range: rig.head_range,
            rebound_profile: rig.render.rebound_profile,
            yaw_limit: rig.yaw_limit,
            face_turn: rig.face_turn.clone(),
            motions: rig.motions.clone(),
        });
    }
    let mut driver = avatar_animation::Live2DRuntimeDriver::new(slot);
    let mut scene = SceneState::default();
    scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
    scene.live2d.active_motion_index = player.active_index();
    scene.live2d.physics.breath_enabled = false;
    let responsive = rig.render.rebound_profile == avatar_core::live2d::manifest::ReboundProfile::Responsive;
    let mut deform = Live2DDeformState::new(rig);
    let mut frame = Live2DFrameOutput::default();
    let mut centers = Vec::new();
    for i in 0..=320 {
        if i == 160 {
            select(&mut player, "portrait_nod");
            scene.live2d.active_motion_index = player.active_index();
        }
        driver.step(if i == 0 { 0. } else { 0.01 }, &mut scene);
        let p = &scene.live2d.params;
        if i == 197 {
            assert!(p.get("ParamEyeLOpen") < 0.3 && p.get("ParamEyeROpen") < 0.3);
        }
        if !matches!(i, 0 | 27 | 56 | 83 | 103 | 123 | 197 | 220 | 240 | 279) {
            continue;
        }
        deform.evaluate(p, i as f32 * 0.01, true, &[], &mut frame);
        assert!(
            frame
                .vertices
                .iter()
                .all(|v| v.position.iter().all(|x| x.is_finite()))
        );
        let draw = frame
            .draw_items
            .iter()
            .find(|d| d.part_index == face)
            .unwrap();
        let start = draw.index_start as usize;
        let indices = &deform.static_indices()[start..start + draw.index_count as usize];
        let mut center = [0.; 2];
        for &idx in indices {
            let pos = frame.vertices[idx as usize].position;
            center[0] += pos[0] / indices.len() as f32;
            center[1] += pos[1] / indices.len() as f32;
        }
        centers.push(center);
    }
    println!("Qingxiao face positions: {centers:?}");
    let [rest, left, right, back, swing, settle, down, up, dip, end] = centers[..] else {
        panic!()
    };
    assert!(left[0] < rest[0] && rest[0] < right[0]);
    if responsive {
        for point in [back, swing, settle] {
            assert!((point[0] - rest[0]).abs() <= 0.1);
        }
    } else {
        assert!(left[0] < back[0] && back[0] < settle[0] && settle[0] < rest[0]);
        assert!(rest[0] < swing[0] && swing[0] < right[0]);
    }
    assert!(down[1] > dip[1] && dip[1] > rest[1] && rest[1] > up[1]);
    assert!((end[0] - rest[0]).hypot(end[1] - rest[1]) < 0.1);
}
