use super::*;
use crate::Live2DRuntimeDriver;
use avatar_core::{Live2DTrackingMode, SceneState};

#[test]
fn torso_and_limb_channels_rebound_independently() {
    let mut runtime = PoseRebound::default();
    let mut cfg = Live2DPhysicsConfig::default();
    let mut start = Live2DParams::default();
    for id in HEAD.into_iter().chain(BODY).chain(LIMBS) {
        start.set(id, param_range(id) * 0.6);
    }
    runtime.apply(&mut start, &cfg, 0.01, None);
    // Each group has a different natural frequency. Measure the full release.
    let ids: Vec<_> = HEAD.into_iter().chain(BODY).chain(LIMBS).collect();
    let mut minima = vec![0.0_f32; ids.len()];
    for frame in 1..=120 {
        let mut pose = Live2DParams::default();
        runtime.apply(&mut pose, &cfg, 1. / 60., None);
        for (id, min) in ids.iter().zip(&mut minima) {
            let normalized = pose.get(id) / param_range(id);
            *min = min.min(normalized);
            if frame == 120 {
                assert!(normalized.abs() < 0.001, "{id} did not settle");
            }
        }
    }
    for (id, min) in ids.iter().zip(minima) {
        assert!(min < -0.05, "{id} did not cross neutral");
    }
    for group in 0..3 {
        let mut fresh = Live2DParams::default();
        cfg.head_rebound = if group == 0 { 0. } else { 1. };
        cfg.body_rebound = if group == 1 { 0. } else { 1. };
        cfg.limb_rebound = if group == 2 { 0. } else { 1. };
        runtime.reset();
        runtime.apply(&mut start, &cfg, 0.01, None);
        runtime.apply(&mut fresh, &cfg, 0.15, None);
        for (index, id) in ["ParamAngleY", "ParamBodyAngleZ", "ParamElbowL"]
            .into_iter()
            .enumerate()
        {
            assert_eq!(fresh.get(id) == 0., index == group);
        }
    }
}

#[test]
fn cursor_release_and_manual_edit_use_distinct_paths() {
    let mut driver = Live2DRuntimeDriver::new(Default::default());
    let mut scene = SceneState::default();
    scene.auto_idle = false;
    scene.live2d.pointer_active = true;
    scene.live2d.pointer_norm = [0.9, 0.8];
    for _ in 0..120 {
        driver.step(1. / 60., &mut scene);
    }
    scene.live2d.pointer_active = false;
    for _ in 0..15 {
        driver.step(1. / 60., &mut scene);
    }
    assert!(scene.live2d.params.get("ParamAngleX") < 0.);
    assert!(scene.live2d.params.get("ParamBodyAngleX") < 0.);
    scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
    for id in ["ParamAngleX", "ParamBodyPosX", "ParamArmL"] {
        scene.live2d.manual_params.set(id, 0.4);
    }
    driver.step(1. / 60., &mut scene);
    for id in ["ParamAngleX", "ParamBodyPosX", "ParamArmL"] {
        assert_eq!(scene.live2d.params.get(id), 0.4);
    }
}

#[test]
fn pause_holds_pose_and_disabling_physics_discards_inertia() {
    let mut driver = Live2DRuntimeDriver::new(Default::default());
    let mut scene = SceneState::default();
    scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
    for _ in 0..40 {
        driver.step(1. / 60., &mut scene);
    }
    scene.live2d.motion_playing = false;
    let before = scene.live2d.params.clone();
    for _ in 0..20 {
        driver.step(1. / 60., &mut scene);
    }
    for id in HEAD.into_iter().chain(BODY).chain(LIMBS) {
        assert_eq!(before.get(id), scene.live2d.params.get(id));
    }
    scene.live2d.tracking_mode = Live2DTrackingMode::SystemInput;
    scene.live2d.input.system.mouse_pressed = true;
    driver.step(1. / 60., &mut scene);
    scene.live2d.input.system.mouse_pressed = false;
    scene.auto_idle = false;
    scene.enable_physics = false;
    driver.step(1. / 60., &mut scene);
    scene.enable_physics = true;
    driver.step(1. / 60., &mut scene);
    assert_eq!(scene.live2d.params.get("ParamArmR"), 0.);
}
