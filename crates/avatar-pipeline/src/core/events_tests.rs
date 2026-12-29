use super::AppController;
use crate::PipelineTopic::*;
use avatar_core::{Live2DTrackingMode, RenderDimension};
use std::time::{Duration, Instant};

#[test]
fn rebound_updates_only_notify_on_valid_changes() {
    let controller = AppController::new();
    let mut sub = controller.subscribe_events(&[Physics, Parameters]);
    let original = controller.physics_config();
    for value in [original.body_rebound, -0.1, 1.1, f32::NAN] {
        controller.update_physics_config(|cfg| cfg.body_rebound = value);
        assert!(sub.try_take().is_empty());
    }
    assert_eq!(controller.physics_config(), original);
    controller.update_physics_config(|cfg| cfg.limb_rebound = 0.2);
    assert_eq!(sub.try_take(), [Physics].into_iter().collect());
}

#[test]
fn controller_clones_share_filtered_notifications_not_other_sessions() {
    let controller = AppController::new();
    let source = controller.clone();
    let mut ui = controller.subscribe_events(&[Parameters, Tracking]);
    let mut outliner = controller.subscribe_events(&[Layers, Rig]);
    let other_controller = AppController::new();
    let mut unrelated = other_controller.subscribe_events(&[Parameters]);
    assert!(source.set_parameter_for_revision(None, "ParamAngleX", 12.0));
    assert_eq!(ui.try_take(), [Parameters, Tracking].into_iter().collect());
    assert_eq!(controller.get_live2d_param("ParamAngleX"), 12.0);
    assert!(outliner.try_take().is_empty());
    assert!(unrelated.try_take().is_empty());
    assert_eq!(other_controller.get_live2d_param("ParamAngleX"), 0.0);

    assert!(!source.set_parameter_for_revision(None, "invalid", 1.0));
    assert!(!source.set_parameter_for_revision(Some(u64::MAX), "ParamAngleX", 1.0));
    assert!(ui.try_take().is_empty());

    source.unload_live2d_rig();
    assert_eq!(outliner.try_take(), [Layers, Rig].into_iter().collect());
    assert!(ui.try_take().contains(&Parameters));
    let mut scene_sub = controller.subscribe_events(&[Scene]);
    source.set_dimension(RenderDimension::Mode3D);
    assert_eq!(scene_sub.try_take(), [Scene].into_iter().collect());
}

#[test]
fn pose_samples_do_not_flood_the_bus_and_expiration_notifies() {
    let controller = AppController::new();
    controller.set_live2d_tracking_mode(Live2DTrackingMode::Pose);
    let mut sub = controller.subscribe_events(&[PoseActivity, Parameters]);
    controller
        .submit_pose([("ParamAngleX".into(), 1.0)].into())
        .unwrap();
    assert_eq!(sub.try_take(), [PoseActivity].into_iter().collect());
    for y in 2..100 {
        controller
            .submit_pose([("ParamAngleX".into(), y as f32)].into())
            .unwrap();
    }
    assert!(sub.try_take().is_empty());
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        if sub.try_take().contains(&PoseActivity) {
            assert!(!controller.pose_active());
            break;
        }
        assert!(
            Instant::now() < deadline,
            "pose expiry event did not arrive"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
