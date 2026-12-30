//! Automatic anatomical 2D shared-skeleton template builder from `RigManifest` anchors.
use super::{core::*, spring::*, template_extra::*, template_parts::*, weights::auto_skin_for_bones};
use crate::live2d::{
    deformer::anchors::compute_unified_anchors,
    manifest::{PartBounds, RigManifest},
    roles::{PartRole, resolve_role},
};

/// Generates an anatomically proportioned 2D shared skeleton with smooth automatic
/// layer bindings and default head/torso colliders from a `RigManifest`.
pub fn generate_default_skeleton(manifest: &RigManifest) -> SkeletonRig {
    let cw = manifest.canvas_width.max(64.0);
    let ch = manifest.canvas_height.max(64.0);
    let anchors = compute_unified_anchors(manifest);
    let mut b = RigBuilder::new(cw, ch);

    let neck = if valid_anchor([anchors.neck_base_x, anchors.neck_base_y], cw, ch) {
        [anchors.neck_base_x, anchors.neck_base_y]
    } else {
        [cw * 0.5, ch * 0.22]
    };
    let mut head_p = if valid_anchor([anchors.head_base_x, anchors.head_base_y], cw, ch) {
        [anchors.head_base_x, anchors.head_base_y]
    } else {
        [neck[0], (neck[1] - ch * 0.025).max(8.0)]
    };
    if length(sub(head_p, neck)) < 4.0 {
        head_p = [neck[0], (neck[1] - ch * 0.02).max(4.0)];
    }

    let head_h = anchors
        .face_base_bounds
        .map_or(ch * 0.14, |fb| fb.h.clamp(ch * 0.06, ch * 0.30));
    let torso_bounds = union_bounds(manifest, |r, _| {
        matches!(
            r,
            PartRole::BodyInner | PartRole::BodyGeneric | PartRole::JacketTorso
        )
    });
    let hip_y = if anchors.has_skirt_bounds && anchors.skirt_y > neck[1] + 20.0 {
        anchors.skirt_y.min(ch * 0.72)
    } else if let Some(tb) = torso_bounds {
        (tb.y + tb.h * 0.62).clamp(neck[1] + head_h * 0.8, ch * 0.72)
    } else {
        (neck[1] + head_h * 2.2).min(ch * 0.62)
    };
    let chest_y = neck[1] + (hip_y - neck[1]) * 0.45;
    let bone_r = (head_h * 0.04).clamp(3.0, 14.0);

    // 1. Core Spine & Head (static structural chain for FK/IK posing, anchored to FFD frames)
    let root = b
        .add_bone("根骨", None, [neck[0], hip_y], [neck[0], chest_y], 0.6, false, bone_r * 1.5)
        .unwrap();
    b.rig.bones[root].anchor = BoneAnchor::Body;
    let spine = b
        .add_bone("胸椎", Some(root), [neck[0], chest_y], neck, 0.6, false, bone_r * 1.4)
        .unwrap();
    let neck_bone = b
        .add_bone("颈部", Some(spine), neck, head_p, 0.7, false, bone_r)
        .unwrap();
    b.rig.bones[neck_bone].anchor = BoneAnchor::Neck;
    let head_top = [head_p[0], (head_p[1] - head_h * 0.9).max(4.0)];
    let head_bone = b
        .add_bone("头部", Some(neck_bone), head_p, head_top, 0.8, false, bone_r * 1.2)
        .unwrap();
    b.rig.bones[head_bone].anchor = BoneAnchor::Head;

    // 2. Arms (parented to spine, driven by ParamArm/ParamElbow/ParamWrist & FK/IK)
    let arm_l = build_arm_rig(
        &mut b,
        manifest,
        Some(spine),
        true,
        anchors.has_arm_l.then_some(anchors.arm_l_root),
        bone_r,
    );
    let arm_r = build_arm_rig(
        &mut b,
        manifest,
        Some(spine),
        false,
        anchors.has_arm_r.then_some(anchors.arm_r_root),
        bone_r,
    );

    // 3. Dynamic Hair Chains (parented to head, with cascading spring + stretch tuning)
    let side_hair_l = union_bounds(manifest, |r, s| r == PartRole::HairSide && s >= 0).map(|hb| {
        let start = if anchors.has_side_hair_l && valid_anchor(anchors.side_hair_l_root, cw, ch) {
            anchors.side_hair_l_root
        } else {
            [hb.x + hb.w * 0.45, hb.y + hb.h * 0.08]
        };
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.95];
        let ids = b.add_chain("左鬓发", Some(head_bone), start, end, 2, 0.38, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, BoneSpringParams::hair_strand);
        ids
    });
    let side_hair_r = union_bounds(manifest, |r, s| r == PartRole::HairSide && s < 0).map(|hb| {
        let start = if anchors.has_side_hair_r && valid_anchor(anchors.side_hair_r_root, cw, ch) {
            anchors.side_hair_r_root
        } else {
            [hb.x + hb.w * 0.55, hb.y + hb.h * 0.08]
        };
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.95];
        let ids = b.add_chain("右鬓发", Some(head_bone), start, end, 2, 0.38, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, BoneSpringParams::hair_strand);
        ids
    });
    let back_hair = union_bounds(manifest, |r, _| {
        matches!(r, PartRole::BackHairWarp | PartRole::HairBackStrand)
    })
    .map(|hb| build_back_hair_chains(&mut b, hb, head_bone, head_h, bone_r));
    let bangs = union_bounds(manifest, |r, _| r == PartRole::HairBangs).map(|hb| {
        let start = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.92];
        let ids = b.add_chain("刘海", Some(head_bone), start, end, 1, 0.25, true, bone_r * 0.8);
        apply_chain_springs(&mut b.rig, &ids, |_| BoneSpringParams::bangs());
        ids
    });
    let ahoge = union_bounds(manifest, |r, _| r == PartRole::Ahoge).map(|hb| {
        let start = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.92];
        let end = [hb.x + hb.w * 0.5, hb.y + hb.h * 0.08];
        let ids = b.add_chain("呆毛", Some(head_bone), start, end, 1, 0.50, true, bone_r * 0.6);
        apply_chain_springs(&mut b.rig, &ids, |_| BoneSpringParams::ahoge());
        ids
    });
    let twintail_l = union_bounds(manifest, |r, s| r == PartRole::Twintail && s >= 0).map(|hb| {
        let start = [hb.x + hb.w * 0.35, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.55, hb.y + hb.h * 0.95];
        let ids = b.add_chain("左马尾", Some(head_bone), start, end, 2, 0.45, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, BoneSpringParams::hair_strand);
        ids
    });
    let twintail_r = union_bounds(manifest, |r, s| r == PartRole::Twintail && s < 0).map(|hb| {
        let start = [hb.x + hb.w * 0.65, hb.y + hb.h * 0.08];
        let end = [hb.x + hb.w * 0.45, hb.y + hb.h * 0.95];
        let ids = b.add_chain("右马尾", Some(head_bone), start, end, 2, 0.45, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, BoneSpringParams::hair_strand);
        ids
    });

    // 4. Dynamic Head Pendants (separate earrings & hairpin tassels when both exist)
    let earring_l = build_pendant_chain(
        &mut b,
        manifest,
        head_bone,
        "左耳坠",
        bone_r,
        |p, r, s| r == PartRole::Pendant && s >= 0 && is_earring_part(&p.id),
    );
    let earring_r = build_pendant_chain(
        &mut b,
        manifest,
        head_bone,
        "右耳坠",
        bone_r,
        |p, r, s| r == PartRole::Pendant && s < 0 && is_earring_part(&p.id),
    );
    let pendant_l = build_pendant_chain(
        &mut b,
        manifest,
        head_bone,
        "左垂饰",
        bone_r,
        |p, r, s| r == PartRole::Pendant && s >= 0 && !is_earring_part(&p.id),
    );
    let pendant_r = build_pendant_chain(
        &mut b,
        manifest,
        head_bone,
        "右垂饰",
        bone_r,
        |p, r, s| r == PartRole::Pendant && s < 0 && !is_earring_part(&p.id),
    );

    // 5. Dynamic Skirt (multi-chain fan) / Side Ribbons / Tail (parented to root)
    let skirt = anchors.has_skirt_bounds.then(|| {
        let sb = PartBounds {
            x: anchors.skirt_x,
            y: anchors.skirt_y,
            w: anchors.skirt_w,
            h: anchors.skirt_h,
        };
        build_skirt_chains(&mut b, sb, root, head_h, bone_r)
    });
    let ribbon_l = union_bounds_matching(manifest, |p, r, s| is_side_ribbon_part(&p.id, r) && s >= 0)
        .map(|rb| {
            let start = find_part_pivot(manifest, |p, r, s| is_side_ribbon_part(&p.id, r) && s >= 0)
                .map(|(_, p)| p)
                .filter(|&p| valid_anchor(p, cw, ch))
                .unwrap_or([rb.x + rb.w * 0.5, rb.y + rb.h * 0.08]);
            let end = [rb.x + rb.w * 0.5, (rb.y + rb.h * 0.95).max(start[1] + 24.0)];
            let ids = b.add_chain("左飘带", Some(root), start, end, 2, 0.42, true, bone_r * 0.9);
            apply_chain_springs(&mut b.rig, &ids, |t| BoneSpringParams::cloth(t, 6.0));
            ids
        });
    let ribbon_r = union_bounds_matching(manifest, |p, r, s| is_side_ribbon_part(&p.id, r) && s < 0)
        .map(|rb| {
            let start = find_part_pivot(manifest, |p, r, s| is_side_ribbon_part(&p.id, r) && s < 0)
                .map(|(_, p)| p)
                .filter(|&p| valid_anchor(p, cw, ch))
                .unwrap_or([rb.x + rb.w * 0.5, rb.y + rb.h * 0.08]);
            let end = [rb.x + rb.w * 0.5, (rb.y + rb.h * 0.95).max(start[1] + 24.0)];
            let ids = b.add_chain("右飘带", Some(root), start, end, 2, 0.42, true, bone_r * 0.9);
            apply_chain_springs(&mut b.rig, &ids, |t| BoneSpringParams::cloth(t, 6.0));
            ids
        });
    let tail = union_bounds(manifest, |r, _| r == PartRole::WhaleTail).map(|tb| {
        let start = [tb.x + tb.w * 0.5, tb.y + tb.h * 0.10];
        let end = [tb.x + tb.w * 0.5, tb.y + tb.h * 0.95];
        let ids = b.add_chain("尾巴", Some(root), start, end, 3, 0.48, true, bone_r);
        apply_chain_springs(&mut b.rig, &ids, |t| BoneSpringParams::cloth(t, 4.0));
        ids
    });

    // 6. Default Head & Torso Circle Colliders
    let head_center = anchors.face_base_bounds.map_or(
        [head_p[0], (head_p[1] - head_h * 0.42).max(4.0)],
        |fb| [fb.x + fb.w * 0.5, fb.y + fb.h * 0.48],
    );
    b.add_collider(Some(head_bone), head_center, head_h * 0.40);
    b.add_collider(Some(spine), [neck[0], chest_y], head_h * 0.52);

    bind_arms(&mut b, manifest, Some(spine), &arm_l, &arm_r);
    for part in &manifest.parts {
        if b.rig.layers.contains_key(&part.id) {
            continue;
        }
        let res = resolve_role(
            &part.id,
            &part.group,
            part.role.as_deref(),
            part.side.as_deref(),
            part.role_as.as_deref(),
        );
        let bounds = [part.bounds.x, part.bounds.y, part.bounds.w, part.bounds.h];
        let branch: Option<&[usize]> = if is_side_ribbon_part(&part.id, res.role) {
            if res.side >= 0 { ribbon_l.as_deref() } else { ribbon_r.as_deref() }
        } else {
            match res.role {
                PartRole::HairSide => {
                    if res.side >= 0 { side_hair_l.as_deref() } else { side_hair_r.as_deref() }
                }
                PartRole::BackHairWarp => back_hair.as_ref().map(|bh| bh.all.as_slice()),
                PartRole::HairBackStrand => back_hair.as_ref().map(|bh| bh.for_side(res.side)),
                PartRole::HairBangs => bangs.as_deref(),
                PartRole::Ahoge => ahoge.as_deref(),
                PartRole::Twintail => {
                    if res.side >= 0 { twintail_l.as_deref() } else { twintail_r.as_deref() }
                }
                PartRole::Pendant => {
                    if is_earring_part(&part.id) {
                        if res.side >= 0 { earring_l.as_deref() } else { earring_r.as_deref() }
                    } else if res.side >= 0 {
                        pendant_l.as_deref()
                    } else {
                        pendant_r.as_deref()
                    }
                }
                PartRole::SkirtPleated => skirt.as_ref().map(|sk| sk.all.as_slice()),
                PartRole::ClothSway => skirt.as_ref().map(|sk| sk.for_side(res.side)),
                PartRole::WhaleTail => tail.as_deref(),
                PartRole::PropFloat => None,
                _ => None,
            }
        };

        let skin = if let Some(ids) = branch.filter(|ids| !ids.is_empty()) {
            auto_skin_for_bones(&b.rig, bounds, ids)
        } else {
            match res.role {
                PartRole::PropFloat => continue,
                PartRole::LowerBody | PartRole::WaistRibbon => LayerSkin::rigid(root),
                PartRole::BodyInner
                | PartRole::BodyGeneric
                | PartRole::JacketTorso
                | PartRole::Strap
                | PartRole::HipPouch
                | PartRole::FallbackBody => auto_skin_for_bones(&b.rig, bounds, &[root, spine]),
                PartRole::ChestAccessory | PartRole::NeckShadow => LayerSkin::rigid(spine),
                _ => LayerSkin::rigid(head_bone),
            }
        };
        b.rig.layers.insert(part.id.clone(), skin);
    }

    super::bind_hand_fingers(&mut b.rig, &manifest.parts);
    super::ensure_leg_bones(&mut b.rig, &manifest.parts);
    super::bind_torso_drivers(&mut b.rig);
    b.rig
}

/// Models without author bindings need only the arm branch for hand motion.
/// Leave hair, face and clothing under their original deformers.
pub fn generate_arm_skeleton(manifest: &RigManifest) -> SkeletonRig {
    let mut b = RigBuilder::new(manifest.canvas_width, manifest.canvas_height);
    let anchors = compute_unified_anchors(manifest);
    let radius = (b.ch * 0.005).clamp(3.0, 14.0);
    let left = build_arm_rig(&mut b, manifest, None, true, anchors.has_arm_l.then_some(anchors.arm_l_root), radius);
    let right = build_arm_rig(&mut b, manifest, None, false, anchors.has_arm_r.then_some(anchors.arm_r_root), radius);
    bind_arms(&mut b, manifest, None, &left, &right);
    super::bind_hand_fingers(&mut b.rig, &manifest.parts);
    super::ensure_leg_bones(&mut b.rig, &manifest.parts);
    super::bind_torso_drivers(&mut b.rig);
    b.rig
}

fn bind_arms(
    b: &mut RigBuilder,
    manifest: &RigManifest,
    spine: Option<usize>,
    arm_l: &Option<ArmBones>,
    arm_r: &Option<ArmBones>,
) {
    for part in &manifest.parts {
        let res = resolve_role(
            &part.id,
            &part.group,
            part.role.as_deref(),
            part.side.as_deref(),
            part.role_as.as_deref(),
        );
        let bounds = [part.bounds.x, part.bounds.y, part.bounds.w, part.bounds.h];

        if matches!(res.role, PartRole::ArmLimb | PartRole::PropHand) {
            // Multi-pose swapped arm art (`arm_*_up`, `arm_*_chest`) is already authored in its
            // raised/chest pose; bind it to `spine` so it follows torso motion without double-rotating.
            let is_alt_arm = crate::live2d::deformer::classify_arm_pose_part(
                &part.id,
                part.arm_pose.as_deref(),
            )
            .is_some_and(|(_, s)| s != crate::live2d::deformer::ArmPoseSlot::Down);
            if is_alt_arm {
                if let Some(spine) = spine {
                    b.rig.layers.insert(part.id.clone(), LayerSkin::rigid(spine));
                }
                continue;
            }
            let arm = if res.side >= 0 { arm_l.as_ref() } else { arm_r.as_ref() };
            if let Some(arm) = arm {
                let skin = if is_hand_part(&part.id) || res.role == PartRole::PropHand {
                    LayerSkin::rigid(arm.hand.unwrap_or(arm.forearm))
                } else if arm.articulated {
                    if is_forearm_part(&part.id) {
                        LayerSkin::rigid(arm.forearm)
                    } else if is_sleeve_drape_part(&part.id) {
                        if let Some(drape) = arm.sleeve_drape {
                            auto_skin_for_bones(&b.rig, bounds, &[arm.upper, drape])
                        } else {
                            LayerSkin::rigid(arm.upper)
                        }
                    } else {
                        LayerSkin::rigid(arm.upper)
                    }
                } else {
                    auto_skin_for_bones(&b.rig, bounds, &[arm.upper, arm.forearm, arm.hand.unwrap_or(arm.forearm)])
                };
                b.rig.layers.insert(part.id.clone(), skin);
                continue;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::manifest::{PartBlendMode, PartBounds, PartMeta};

    fn mock_part(id: &str, group: &str, x: f32, y: f32, w: f32, h: f32) -> PartMeta {
        PartMeta {
            id: id.to_owned(),
            name: id.to_owned(),
            name_zh: id.to_owned(),
            group: group.to_owned(),
            z_index: 0.0,
            pivot: [x + w * 0.5, y + h * 0.1],
            mesh_cols: 8,
            mesh_rows: 8,
            src: String::new(),
            bounds: PartBounds { x, y, w, h },
            visible: true,
            opacity: 1.0,
            clip_by: None,
            clip_invert: false,
            mask_only: false,
            led_glow: None,
            blend: PartBlendMode::Normal,
            role: None,
            side: None,
            role_as: None,
            grip: None,
            angle_opacity: None,
            mesh: None,
            drape: None,
            follow_body: 0.0,
            hair_mode: None,
            turn: Default::default(),
            swing: None,
            arm_pose: None,
            wrist_anchor: None,
            wrist_dir: None,
        }
    }

    #[test]
    fn generates_valid_template_and_binds_articulated_arms() {
        let mut manifest = RigManifest {
            model_name: "fixture".into(),
            display_name: "Fixture".into(),
            canvas_width: 1530.0,
            canvas_height: 2720.0,
            head_pivot: [765.0, 520.0],
            neck_pivot: [765.0, 560.0],
            eye_l_center: [818.0, 384.0],
            eye_r_center: [712.0, 384.0],
            mouth_center: [765.0, 450.0],
            parts: vec![
                mock_part("back_hair", "hair", 300., 160., 900., 1200.),
                mock_part("body_inner", "body", 520., 520., 490., 1400.),
                mock_part("skirt_pleated", "body", 460., 1250., 610., 680.),
                mock_part("arm_L", "body", 886., 572., 153., 405.),
                mock_part("arm_L_forearm", "body", 951., 895., 174., 317.),
                mock_part("hand_L", "body", 1041., 1134., 104., 216.),
                mock_part("hand_L_open", "body", 1050., 1145., 127., 186.),
                mock_part("arm_L_sleeve_drape", "body", 906., 772., 144., 171.),
                mock_part("arm_R", "body", 492., 572., 152., 405.),
                mock_part("arm_R_forearm", "body", 406., 895., 174., 317.),
                mock_part("hand_R", "body", 383., 1134., 100., 216.),
                mock_part("face_base", "head", 640., 280., 250., 260.),
                mock_part("hair_side_L", "hair", 820., 260., 160., 520.),
                mock_part("hair_side_R", "hair", 550., 260., 160., 520.),
                mock_part("hair_bangs", "hair", 620., 200., 290., 240.),
                mock_part("ahoge", "hair", 730., 90., 70., 120.),
                mock_part("ribbon_L", "accessory", 840., 1280., 120., 650.),
            ],
            bust: None,
            head_range: None,
            hair_hang: None,
            jaw_mesh: None,
            mouth: Default::default(),
            head9axis: None,
            blends: Vec::new(),
            glue: Vec::new(),
            arm_swing: Default::default(),
            physics: None,
            physics_fps: None,
            render: Default::default(),
            motions: Vec::new(),
            yaw_limit: 30.0,
            face_turn: Default::default(),
            capabilities: Default::default(),
        };
        manifest.parts[6].visible = false;

        let rig = generate_default_skeleton(&manifest);
        assert!(rig.valid());
        assert_eq!(rig.layers.len(), manifest.parts.len());
        assert!(rig.bones.iter().any(|b| b.name == "左上臂" && b.driver.as_ref().is_some_and(|d| d.param == "ParamArmL")));
        assert!(rig.bones.iter().any(|b| b.name == "左前臂" && b.driver.as_ref().is_some_and(|d| d.param == "ParamElbowL")));
        assert!(rig.bones.iter().any(|b| b.name == "左手" && b.driver.as_ref().is_some_and(|d| d.param == "ParamWristL")));
        assert!(rig.bones.iter().any(|b| b.name == "左袖纱" && b.dynamic));
        let hand_l_idx = rig.bones.iter().position(|b| b.name == "左手").unwrap();
        assert_eq!(rig.layers["hand_L"], LayerSkin::rigid(hand_l_idx));
        assert_eq!(rig.layers["hand_L_open"], LayerSkin::rigid(hand_l_idx));
        // Wide back hair and skirt generate 3-chain grids with axial stretch enabled.
        assert!(rig.bones.iter().any(|b| b.name == "后发左1" && b.spring.stretch > 0.0));
        assert!(rig.bones.iter().any(|b| b.name == "后发右3" && b.spring.stretch > 0.0));
        assert!(rig.bones.iter().any(|b| b.name == "裙摆左1" && b.spring.stretch > 0.0));
        assert!(rig.bones.iter().any(|b| b.name == "裙摆右2" && b.spring.stretch > 0.0));
        // Arms carry second-order spring drivers.
        assert!(rig.bones.iter().any(|b| b.name == "左上臂" && b.driver.as_ref().is_some_and(|d| d.has_spring())));
    }

    #[test]
    fn generates_articulated_legs_and_optional_eye_pupil_bones() {
        let manifest = RigManifest {
            model_name: "legs".into(),
            display_name: "Legs".into(),
            canvas_width: 1200.0,
            canvas_height: 2400.0,
            head_pivot: [600.0, 420.0],
            neck_pivot: [600.0, 460.0],
            eye_l_center: [645.0, 320.0],
            eye_r_center: [555.0, 320.0],
            mouth_center: [600.0, 380.0],
            parts: vec![
                mock_part("face_base", "head", 500., 220., 200., 220.),
                mock_part("body_inner", "body", 460., 460., 280., 680.),
                mock_part("leg_L", "body", 610., 1140., 130., 760.),
                mock_part("shoe_L", "body", 615., 1880., 120., 160.),
                mock_part("leg_R", "body", 460., 1140., 130., 760.),
                mock_part("shoe_R", "body", 465., 1880., 120., 160.),
            ],
            bust: None,
            head_range: None,
            hair_hang: None,
            jaw_mesh: None,
            mouth: Default::default(),
            head9axis: None,
            blends: Vec::new(),
            glue: Vec::new(),
            arm_swing: Default::default(),
            physics: None,
            physics_fps: None,
            render: Default::default(),
            motions: Vec::new(),
            yaw_limit: 30.0,
            face_turn: Default::default(),
            capabilities: Default::default(),
        };
        let mut rig = generate_default_skeleton(&manifest);
        assert!(rig.valid());
        // Default template leaves legs statically bound to root until explicitly opted in.
        assert!(!rig.bones.iter().any(|b| b.name == "左大腿"));
        let head_idx = rig.bones.iter().position(|b| b.name == "头部").unwrap();
        let pupils = add_eye_pupil_bones(&mut rig, head_idx, &manifest);
        assert_eq!(pupils.len(), 2);
        assert!(rig.valid());
        assert!(rig.bones[pupils[0]].spring.jelly_radius > 0.0);
    }
}
