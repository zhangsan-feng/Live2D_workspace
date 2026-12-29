use std::{path::Path, sync::Arc};

use avatar_animation::Live2DRuntimeDriver;
use avatar_animation::skeleton2d::{evaluate_driven_pose, evaluate_ik, project_front_arms};
use avatar_asset::live2d::parse_rig_manifest_str;
use avatar_core::live2d::{
    Live2DDeformState, Live2DFrameOutput, Live2DParams,
    manifest::RigManifest,
    skeleton2d::{SkeletonRig, forward, generate_default_skeleton},
};
use avatar_core::{Live2DTrackingMode, SceneState};

fn part_vertices<'a>(
    manifest: &RigManifest,
    deformer: &Live2DDeformState,
    frame: &'a Live2DFrameOutput,
    id: &str,
) -> impl Iterator<Item = &'a avatar_core::live2d::Live2DVertex> + use<'a> {
    let index = manifest.parts.iter().position(|p| p.id == id).unwrap();
    let draw = frame
        .draw_items
        .iter()
        .find(|d| d.part_index == index)
        .unwrap();
    let start = draw.index_start as usize;
    let end = start + draw.index_count as usize;
    let indices = deformer.static_indices()[start..end].to_vec();
    indices
        .into_iter()
        .map(move |i| &frame.vertices[i as usize])
}

#[test]
fn shoulder_cap_stays_attached_and_in_authored_draw_order() {
    let manifest = parse_rig_manifest_str(r#"{
        "schema":2,"canvasWidth":400,"canvasHeight":600,
        "headPivot":[200,100],"neckPivot":[200,140],
        "parts":[
            {"id":"body_inner","group":"body","pivot":[200,140],"zIndex":1,"bounds":{"x":80,"y":140,"w":240,"h":270}},
            {"id":"arm_R","group":"body","pivot":[100,220],"meshCols":4,"meshRows":7,"zIndex":2,"bounds":{"x":80,"y":180,"w":40,"h":140}},
            {"id":"shoulder_lace_R","group":"accessory","zIndex":3,"bounds":{"x":80,"y":180,"w":40,"h":50}},
            {"id":"arm_R_forearm","group":"body","pivot":[100,320],"zIndex":4,"bounds":{"x":80,"y":320,"w":40,"h":100}},
            {"id":"hand_R","group":"body","pivot":[100,420],"zIndex":5,"bounds":{"x":80,"y":420,"w":40,"h":60}},
            {"id":"face_base","group":"head","zIndex":6,"bounds":{"x":140,"y":30,"w":120,"h":100}}
        ]
    }"#, "shoulder fixture").unwrap();
    let rig = Arc::new(generate_default_skeleton(&manifest));
    let authored = evaluate_ik(&rig);
    let mut deform = Live2DDeformState::new(manifest.clone());
    deform.sync_shared_skeleton(&rig);
    let mut params = Live2DParams::default();
    params.set("ParamBodyAngleX", 9.0);
    params.set("ParamBodyAngleZ", 7.0);
    params.set("ParamBodyPosX", 0.4);
    let mut rest = Live2DFrameOutput::default();
    deform.evaluate(&params, 0.0, true, &[], &mut rest);
    deform.apply_shared_skeleton_with_authored(&rig, &authored, &authored, &mut rest);
    let mut pose = Vec::new();
    let mut live = Live2DFrameOutput::default();
    for (lift, flex) in [(0.08, 0.12), (0.75, 0.9)] {
        params.set("ParamArmR", lift);
        params.set("ParamElbowR", flex);
        assert!(evaluate_driven_pose(&rig, &authored, &params, &mut pose));
        project_front_arms(&rig, &authored, &params, &mut pose);
        deform.evaluate(&params, 0.0, true, &[], &mut live);
        deform.apply_shared_skeleton_with_authored(&rig, &pose, &authored, &mut live);
        let before = part_vertices(&manifest, &deform, &rest, "arm_R");
        let after = part_vertices(&manifest, &deform, &live, "arm_R");
        let mut distal_moves = false;
        for (a, b) in before.zip(after) {
            if a.uv[1] <= 0.14 {
                assert!(
                    (a.position[0] - b.position[0]).hypot(a.position[1] - b.position[1]) < 0.001,
                    "shoulder cap shifted"
                );
            } else if a.uv[1] > 0.8 {
                distal_moves |= a.position != b.position;
            }
        }
        assert!(
            distal_moves,
            "the shoulder cap must not freeze the whole upper arm"
        );
        let order = |id: &str| {
            live.draw_items
                .iter()
                .position(|d| manifest.parts[d.part_index].id == id)
                .unwrap()
        };
        assert!(
            order("arm_R") < order("shoulder_lace_R"),
            "upper arm must not cover the shoulder lace"
        );
        if lift > 0.5 {
            assert!(
                order("hand_R") > order("face_base"),
                "foreground hand must still lift in front of the face"
            );
        }
    }
}

#[test]
fn qingxiao_head_and_hair_keep_native_deformation_despite_generic_collisions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    for uuid in [
        "048bd674-8241-4799-afcd-976da9be8f84",
        "067540fa-7c09-469c-add6-76036df8e7f6",
    ] {
        let path = root.join(format!(
            "models/Live2D/\u{6e05}\u{5bb5}/{uuid}/\u{5de5}\u{7a0b}/package/model/rig.json"
        ));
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
        let mut scene = SceneState::default();
        scene.auto_idle = false;
        scene.enable_physics = true;
        scene.live2d.tracking_mode = Live2DTrackingMode::Manual;
        scene.live2d.skeleton = rig.clone();
        scene.live2d.skeleton_authored = Arc::new(authored.clone());
        scene.live2d.skeleton_pose = scene.live2d.skeleton_authored.clone();
        Live2DRuntimeDriver::new(Default::default()).step(1.0 / 60.0, &mut scene);
        let pose = &scene.live2d.skeleton_pose;
        let bangs = rig.layers["hair_bangs"].points[0][0].bone;
        assert!(
            (pose[bangs].angle - authored[bangs].angle).abs() > 0.01,
            "fixture must reproduce generic head collision displacement"
        );
        let mut native = Live2DDeformState::new(manifest.clone());
        let mut shared = Live2DDeformState::new(manifest.clone());
        shared.sync_shared_skeleton(&rig);
        let mut params = Live2DParams::default();
        let mut original = Live2DFrameOutput::default();
        let mut restored = Live2DFrameOutput::default();
        for angle in [0., 18., -20.] {
            params.set("ParamAngleX", angle);
            params.set("ParamAngleZ", angle * 0.5);
            params.set("ParamHairFront", 0.5);
            params.set("ParamHairSide1", -0.6);
            params.set("ParamHairBack2", 0.8);
            params.set("ParamAhoge", 0.4);
            params.set("ParamHeadPendant", 0.6);
            params.set("ParamSkirtSway", 0.7);
            params.set("ParamRibbonSway", -0.5);
            native.evaluate(&params, 0.0, true, &[], &mut original);
            shared.evaluate(&params, 0.0, true, &[], &mut restored);
            shared.apply_shared_skeleton_with_authored(&rig, pose, &authored, &mut restored);
            let tassels = manifest
                .parts
                .iter()
                .filter(|p| p.id.starts_with("waist_ribbon"))
                .map(|p| p.id.as_str());
            if uuid.starts_with("048") {
                assert_eq!(tassels.clone().count(), 5);
            }
            for id in [
                "hair_bangs",
                "hair_side_R",
                "back_hair",
                "ahoge",
                "earring_R",
                "face_base",
                "skirt_pleated",
            ]
            .into_iter()
            .chain(tassels)
            {
                assert!(
                    part_vertices(&manifest, &native, &original, id)
                        .zip(part_vertices(&manifest, &shared, &restored, id))
                        .all(|(a, b)| (a.position[0] - b.position[0])
                            .hypot(a.position[1] - b.position[1])
                            < 0.002),
                    "{id} should match the model's original deformation at head angle {angle}"
                );
            }
        }
        if uuid.starts_with("048") {
            let generated = generate_default_skeleton(&manifest);
            let mut swing = vec![0.; rig.bones.len()];
            for id in rig
                .layers
                .keys()
                .filter(|id| id.starts_with("waist_ribbon"))
            {
                let binding = &generated.layers[id];
                assert!(
                    binding
                        .points
                        .iter()
                        .flatten()
                        .all(|w| { w.weight == 0. || generated.bones[w.bone].parent.is_none() })
                );
                for w in rig.layers[id].points.iter().flatten() {
                    if w.weight > 0. && rig.bones[w.bone].dynamic {
                        swing[w.bone] = 0.35;
                    }
                }
            }
            let mut swung = Vec::new();
            forward(&rig, &swing, &mut swung);
            shared.evaluate(&params, 0., true, &[], &mut restored);
            shared.apply_shared_skeleton_with_authored(&rig, &swung, &authored, &mut restored);
            for id in rig
                .layers
                .keys()
                .filter(|id| id.starts_with("waist_ribbon"))
            {
                let mut count = 0;
                for (a, b) in part_vertices(&manifest, &native, &original, id)
                    .zip(part_vertices(&manifest, &shared, &restored, id))
                {
                    count += 1;
                    assert!(
                        (a.position[0] - b.position[0]).hypot(a.position[1] - b.position[1])
                            < 0.002
                    );
                }
                assert!(count > 0);
            }
        }
        // Explicit bone editing is still respected on top of native Physics3.
        let mut angles = vec![0.; rig.bones.len()];
        let bangs = rig.layers["hair_bangs"].points[0][0].bone;
        angles[bangs] = 0.12;
        let mut edited = Vec::new();
        forward(&rig, &angles, &mut edited);
        shared.evaluate(&params, 0.0, true, &[], &mut restored);
        shared.apply_shared_skeleton_with_authored(&rig, &edited, &edited, &mut restored);
        assert!(
            part_vertices(&manifest, &native, &original, "hair_bangs")
                .zip(part_vertices(&manifest, &shared, &restored, "hair_bangs"))
                .any(
                    |(a, b)| (a.position[0] - b.position[0]).hypot(a.position[1] - b.position[1])
                        > 0.1
                )
        );
    }
}
