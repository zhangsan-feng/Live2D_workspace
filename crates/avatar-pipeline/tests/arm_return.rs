use avatar_animation::{Live2DRuntimeDriver, skeleton2d::evaluate_ik};
use avatar_core::{
    Live2DTrackingMode, SceneState,
    live2d::{
        motion::studio_motion_clips,
        skeleton2d::{SkeletonRig, length, sub},
    },
};
use std::{path::Path, sync::Arc};

#[test]
fn qingxiao_arm_return_is_continuous() {
    let path=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/Live2D/清宵/048bd674-8241-4799-afcd-976da9be8f84/工程/package/model/skeleton2d.json");
    if !path.exists() {
        return;
    }
    let rig: Arc<SkeletonRig> =
        Arc::new(serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap());
    let authored = Arc::new(evaluate_ik(&rig));
    for (index, clip) in studio_motion_clips().iter().enumerate().skip(8) {
        let mut scene = SceneState::default();
        scene.live2d.skeleton = rig.clone();
        scene.live2d.skeleton_authored = authored.clone();
        scene.live2d.skeleton_pose = authored.clone();
        scene.live2d.tracking_mode = Live2DTrackingMode::Demo;
        scene.live2d.active_motion_index = index;
        let mut driver = Live2DRuntimeDriver::new(Default::default());
        let mut prev = authored.as_ref().clone();
        let mut max_step = 0f32;
        let mut last_step = 0f32;
        for frame in 1..=170 {
            driver.step(1. / 60., &mut scene);
            let pose = &scene.live2d.skeleton_pose;
            for (i, b) in rig.bones.iter().enumerate() {
                if !b
                    .driver
                    .as_ref()
                    .is_some_and(|d| d.param.starts_with("ParamWrist"))
                {
                    continue;
                }
                let step = length(sub(prev[i].tail, pose[i].tail))
                    .max(length(sub(prev[i].head, pose[i].head)));
                if frame > 100 {
                    max_step = max_step.max(step);
                    if frame >= 152 {
                        last_step = last_step.max(step);
                    }
                    assert!(
                        step < 50.,
                        "{} frame {frame} bone {i} jumped {step}",
                        clip.id
                    );
                }
            }
            prev.clone_from(pose);
        }
        println!("{} max={max_step} end={last_step}", clip.id);
        assert!(last_step < 10., "{} snapped at rest", clip.id);
    }
}
