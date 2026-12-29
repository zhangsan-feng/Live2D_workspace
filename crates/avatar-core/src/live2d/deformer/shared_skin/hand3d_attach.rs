//! Hybrid 2D-rest / 3D-active hand attachment:
//! - Relaxed hanging rest pose (`gesture == 0`, arm lowered, wrist neutral): stays 100% original
//!   2D illustration artwork so idle visuals match the character's hand-painted art pixel-for-pixel.
//! - Active motion / gestures (arm lifting, waving, non-zero hand gesture, or wrist twist):
//!   smoothly crossfades (~0.15s) to the 16-bone 3D cel-shaded hand anchored to the live 2D wrist.
//!   Works seamlessly on both split-hand rigs (`hand_R*`/`hand_L*`) and unsplit arm rigs (`arm_R`/`arm_L`).

use crate::live2d::{
    deformer::{Live2DDeformState, Live2DFrameOutput},
    hand3d::{Hand3DPlacement, Hand3DSide},
    skeleton2d::{SkeletonPose, SkeletonRig, length, sub},
};

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Live2DDeformState {
    pub(super) fn emit_hand3d_placements(
        &mut self,
        rig: &SkeletonRig,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        let body_shift = self.last_anchor_frames.body_shift;
        let dt = self.last_eval_dt.clamp(1.0 / 240.0, 0.05);
        out.hand3d = [None, None];
        out.arm_shadow = Default::default();

        for (side_idx, side) in [(0usize, Hand3DSide::Right), (1usize, Hand3DSide::Left)] {
            let Some((hand_bone, root)) = self.shared_skin_cache.bone_hand_sides[side_idx] else {
                self.hand3d_blend[side_idx] = 0.0;
                continue;
            };
            let Some(frame) = self.last_anchor_frames.arms.get(root).copied() else {
                self.hand3d_blend[side_idx] = 0.0;
                continue;
            };

            let b = pose[hand_bone];
            let mut wrist = frame.transform(b.head);
            let mut tip = frame.transform(b.tail);
            if body_shift.active {
                wrist = body_shift.project(wrist[0], wrist[1], 1.0).0;
                tip = body_shift.project(tip[0], tip[1], 1.0).0;
            }
            let delta = sub(tip, wrist);
            let live_len = length(delta).max(1.0);
            let mut dir = [delta[0] / live_len, delta[1] / live_len];

            // Commercial multi-pose arm swap handoff:
            // - If the active swapped arm art (`arm_*_up` / `arm_*_chest`) already includes a
            //   hand-painted hand (`!has_open_wrist`), fade out both 2D `hand_*` and 3D hand!
            // - If it leaves the wrist open (`wrist_anchor` set), smoothly glide the 3D hand onto
            //   the swapped arm's live deformed wrist and anchor it right after the swapped arm.
            let swap_wrist = self.arm_pose.live_wrist(side_idx);
            if let Some(sw) = swap_wrist {
                if !sw.has_open_wrist {
                    let keep_old = (1.0 - sw.weight * sw.weight).clamp(0.0, 1.0);
                    for d in &mut out.draw_items {
                        if d.hand3d_side == Some(side_idx as u8) && d.hand3d_replace {
                            d.opacity *= keep_old;
                        }
                    }
                    if sw.weight >= 0.45 {
                        self.hand3d_blend[side_idx] = 0.0;
                        continue;
                    }
                } else {
                    let t = smoothstep01(sw.weight);
                    wrist = [
                        wrist[0] + (sw.wrist[0] - wrist[0]) * t,
                        wrist[1] + (sw.wrist[1] - wrist[1]) * t,
                    ];
                    let dx = dir[0] + (sw.dir[0] - dir[0]) * t;
                    let dy = dir[1] + (sw.dir[1] - dir[1]) * t;
                    let dl = (dx * dx + dy * dy).sqrt().max(1e-4);
                    dir = [dx / dl, dy / dl];
                }
            }

            // Compute desired 3D activation (`0.0` = pure 2D art, `1.0` = 3D 16-bone hand).
            // Path A: When a character already has hand-painted 2D hand gesture art for the
            // requested gesture (`0..=4`), prefer the native 2D illustration for 100% art-style
            // unity with the 2.5D arm; fall back to 3D hand for rigs without 2D gesture sprites
            // or for gestures lacking 2D sprites (e.g. `5 = chest heart`).
            let (gesture, arm_lift, wrist_twist) = self.last_hand_drive[side_idx];
            let req_g = gesture.round().clamp(0.0, 5.0) as u8;
            let has_2d_gestures = if side_idx == 0 {
                self.manifest.capabilities.hand_gestures_r
            } else {
                self.manifest.capabilities.hand_gestures_l
            };
            let has_matching_2d = has_2d_gestures
                && self
                    .hand_parts
                    .iter()
                    .any(|&(_, is_l, g)| usize::from(is_l) == side_idx && g == req_g);
            if has_matching_2d && swap_wrist.is_none() {
                self.hand3d_blend[side_idx] = 0.0;
                continue;
            }

            let gesture_act = ((gesture.abs() - 0.05) / 0.18).clamp(0.0, 1.0);
            let lift_act = ((arm_lift - 0.14) / 0.22).clamp(0.0, 1.0);
            let up_act = ((0.52 - dir[1]) / 0.34).clamp(0.0, 1.0);
            let twist_act = ((wrist_twist.abs() - 0.22) / 0.24).clamp(0.0, 1.0);
            let swap_open_act = swap_wrist.map_or(0.0, |sw| if sw.has_open_wrist { sw.weight } else { 0.0 });
            let swap_closed_gate = swap_wrist.map_or(1.0, |sw| {
                if sw.has_open_wrist { 1.0 } else { (1.0 - sw.weight).clamp(0.0, 1.0) }
            });
            let target = gesture_act
                .max(lift_act)
                .max(up_act)
                .max(twist_act)
                .max(swap_open_act)
                * swap_closed_gate;

            let prev = self.hand3d_blend[side_idx];
            let rate = if target > prev { 15.0 } else { 8.5 };
            let k = 1.0 - (-dt * rate).exp();
            let mut blend = prev + (target - prev) * k;
            if (target - blend).abs() < 0.004 {
                blend = target;
            }
            self.hand3d_blend[side_idx] = blend;

            // Fully at rest -> keep 100% original 2D hand illustration untouched.
            if blend <= 0.005 {
                continue;
            }

            let alpha_3d = smoothstep01(blend);

            // 1. Prefer swapped open-wrist arm slot when active, else dedicated split `hand_*`,
            //    else unsplit wrist-clipped `arm_*` fallback.
            let has_split = out
                .draw_items
                .iter()
                .any(|d| d.hand3d_side == Some(side_idx as u8) && d.hand3d_replace);

            let opacity = if let Some(sw) = swap_wrist.filter(|sw| sw.has_open_wrist && sw.weight > 0.5) {
                for d in &mut out.draw_items {
                    if d.part_index == sw.part_index {
                        d.hand3d_side = Some(side_idx as u8);
                        d.hand3d_replace = false;
                    }
                }
                sw.opacity.max(0.005)
            } else if has_split {
                out.draw_items
                    .iter()
                    .filter(|d| d.hand3d_side == Some(side_idx as u8) && d.hand3d_replace)
                    .map(|d| d.opacity)
                    .fold(0.0f32, f32::max)
            } else {
                // 2. Unsplit arm+hand fallback: clip baked 2D hand off at wrist UV once 3D covers it.
                let rest_wrist_y = rig.bones[hand_bone].head[1];
                let cache = &self.shared_skin_cache;
                let mut attached_opacity = 0.0f32;
                for d in &mut out.draw_items {
                    if cache.part_arm_roots.get(d.part_index).copied().flatten() != Some(root) {
                        continue;
                    }
                    if cache.part_upper_only.get(d.part_index).copied().unwrap_or(false)
                        || cache
                            .part_shoulder_attachments
                            .get(d.part_index)
                            .and_then(|o| *o)
                            .is_some()
                    {
                        continue;
                    }
                    let Some(part) = self.parts.get(d.part_index) else {
                        continue;
                    };
                    let id = part.meta.id.as_str();
                    if id.contains("sleeve")
                        || id.contains("cuff")
                        || id.contains("charm")
                        || id.contains("ribbon")
                    {
                        continue;
                    }
                    let b = part.meta.bounds;
                    if b.h < 40.0
                        || rest_wrist_y <= b.y + b.h * 0.45
                        || rest_wrist_y >= b.y + b.h * 0.96
                    {
                        continue;
                    }
                    // Smoothly pull wrist clip upward from bottom edge (1.02) to wrist (`v_cut`)
                    // as 3D hand fades in so the baked hand disappears seamlessly behind the 3D hand.
                    let v_wrist = ((rest_wrist_y - b.y) / b.h).clamp(0.50, 0.92);
                    let clip_t = ((blend - 0.15) / 0.65).clamp(0.0, 1.0);
                    if clip_t > 0.01 && d.v_clip[1] <= 0.0 {
                        let v_cut = 1.02 + (v_wrist - 1.02) * smoothstep01(clip_t);
                        d.v_clip = [v_cut, -0.026];
                    }
                    d.hand3d_side = Some(side_idx as u8);
                    d.hand3d_replace = false;
                    attached_opacity = attached_opacity.max(d.opacity);
                }
                attached_opacity
            };

            if opacity <= 0.004 {
                continue;
            }

            let rest_len = length(sub(rig.bones[hand_bone].tail, rig.bones[hand_bone].head))
                .max(24.0);
            let across = b.projection.map_or(1.0, |p| p.across_scale);
            let hand_len = (rest_len * across * 1.10).clamp(live_len * 0.85, rest_len * 1.28);
            out.hand3d[side_idx] = Some(Hand3DPlacement {
                side,
                wrist,
                dir,
                hand_len,
                across_scale: across,
                gesture,
                arm_lift,
                wrist_twist,
                opacity: opacity * alpha_3d,
                blend,
            });
        }

        // Populate dynamic 2.5D forearm-over-upper-arm depth shadows when forearms lift forward.
        let cache = &self.shared_skin_cache;
        let mut active_shadow_roots = [None::<usize>; 2];
        for side_idx in 0..2 {
            let Some((_, root)) = cache.bone_hand_sides[side_idx] else {
                continue;
            };
            let Some(lower) = cache.bone_arm_forearms.get(root).copied().flatten() else {
                continue;
            };
            let upper_z = pose.get(root).and_then(|b| b.projection).map_or(0.0, |p| p.depth);
            let lower_z = pose.get(lower).and_then(|b| b.projection).map_or(0.0, |p| p.depth);
            let dz = (lower_z - upper_z).max(0.0);
            let t = smoothstep01((dz - 14.0) / 75.0);
            if t > 0.02 {
                let side_sign = if side_idx == 0 { 1.0f32 } else { -1.0f32 };
                out.arm_shadow.alpha[side_idx] = 0.22 * t;
                out.arm_shadow.offset[side_idx] = [side_sign * (3.0 + 5.0 * t), 5.0 + 7.0 * t];
                active_shadow_roots[side_idx] = Some(root);
            }
        }
        if active_shadow_roots.iter().any(Option::is_some) {
            for d in &mut out.draw_items {
                let Some(seg) = cache.part_arm_segment.get(d.part_index).copied() else {
                    continue;
                };
                match seg {
                    super::ArmSegmentKind::Upper { root, .. } => {
                        if active_shadow_roots[0] == Some(root) {
                            d.arm_shadow_role = 1;
                        } else if active_shadow_roots[1] == Some(root) {
                            d.arm_shadow_role = 2;
                        }
                    }
                    super::ArmSegmentKind::Forearm { root, .. } => {
                        if active_shadow_roots[0] == Some(root) {
                            d.arm_shadow_role = 3;
                        } else if active_shadow_roots[1] == Some(root) {
                            d.arm_shadow_role = 4;
                        }
                    }
                    super::ArmSegmentKind::None => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use crate::live2d::{
        Live2DDeformState, Live2DFrameOutput, Live2DParams,
        manifest::{PartBlendMode, PartBounds, PartMeta, RigManifest},
        skeleton2d::{forward, generate_default_skeleton},
    };

    fn part(id: &str, group: &str, x: f32, y: f32, w: f32, h: f32, pivot: [f32; 2]) -> PartMeta {
        PartMeta {
            id: id.into(),
            name: id.into(),
            name_zh: id.into(),
            group: group.into(),
            z_index: 10.0,
            pivot,
            mesh_cols: 4,
            mesh_rows: 6,
            src: format!("./parts/{id}.png"),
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
            swing: None,
            arm_pose: None,
            wrist_anchor: None,
            wrist_dir: None,
        }
    }

    #[test]
    fn hybrid_mode_keeps_2d_at_rest_and_switches_to_wrist_clipped_3d_when_active() {
        let manifest = RigManifest {
            model_name: "unsplit_arm".into(),
            display_name: "UnsplitArm".into(),
            canvas_width: 1500.0,
            canvas_height: 2000.0,
            head_pivot: [750.0, 420.0],
            neck_pivot: [750.0, 560.0],
            eye_l_center: [800.0, 380.0],
            eye_r_center: [700.0, 380.0],
            mouth_center: [750.0, 460.0],
            parts: vec![
                part("face_base", "head", 640., 260., 220., 260., [750., 420.]),
                part("body_inner", "body", 580., 560., 340., 800., [750., 900.]),
                part("arm_R", "body", 195., 625., 440., 871., [590., 682.]),
                part("arm_L", "body", 900., 625., 435., 871., [952., 682.]),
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
            capabilities: Default::default(),
        };

        let skel = Arc::new(generate_default_skeleton(&manifest));
        let mut pose = Vec::new();
        forward(&skel, &vec![0.0; skel.bones.len()], &mut pose);
        let mut deform = Live2DDeformState::new(manifest);
        deform.sync_shared_skeleton(&skel);
        let mut frame = Live2DFrameOutput::default();

        // 1. Neutral rest -> stays 100% original 2D illustration (no 3D hand, no wrist bottom-clip).
        deform.evaluate(&Live2DParams::default(), 0.0, true, &[], &mut frame);
        deform.apply_shared_skeleton(&skel, &pose, &mut frame);
        assert!(frame.hand3d[0].is_none() && frame.hand3d[1].is_none());
        assert!(frame.draw_items.iter().all(|d| d.v_clip[1] >= 0.0));

        // 2. Active arm lift & hand gesture -> smoothly blends into wrist-clipped 3D hands.
        let mut active = Live2DParams::default();
        active.set("ParamArmR", 0.65);
        active.set("ParamHandLGesture", 4.0);
        for i in 1..=25 {
            deform.evaluate(&active, i as f32 / 60.0, true, &[], &mut frame);
            deform.apply_shared_skeleton(&skel, &pose, &mut frame);
        }
        assert!(frame.hand3d[0].is_some() && frame.hand3d[1].is_some());
        assert!(frame.hand3d[0].unwrap().opacity > 0.95);
        assert!(frame.hand3d[1].unwrap().opacity > 0.95);
        let clipped_arms: Vec<_> = frame
            .draw_items
            .iter()
            .filter(|d| d.hand3d_side.is_some() && !d.hand3d_replace)
            .collect();
        assert_eq!(clipped_arms.len(), 2);
        for d in clipped_arms {
            assert!(
                d.v_clip[0] > 0.65 && d.v_clip[0] < 0.88 && d.v_clip[1] < 0.0,
                "expected smooth bottom wrist v_clip when active, got {:?}",
                d.v_clip
            );
        }
    }

    #[test]
    fn prefers_native_2d_hand_gestures_when_rig_provides_them_and_falls_back_for_heart() {
        let mut manifest = RigManifest {
            model_name: "painted_hands".into(),
            display_name: "PaintedHands".into(),
            canvas_width: 1500.0,
            canvas_height: 2000.0,
            head_pivot: [750.0, 420.0],
            neck_pivot: [750.0, 560.0],
            eye_l_center: [800.0, 380.0],
            eye_r_center: [700.0, 380.0],
            mouth_center: [750.0, 460.0],
            parts: vec![
                part("face_base", "head", 640., 260., 220., 260., [750., 420.]),
                part("body_inner", "body", 580., 560., 340., 800., [750., 900.]),
                part("arm_R", "body", 490., 570., 150., 400., [590., 640.]),
                part("arm_R_forearm", "body", 410., 900., 160., 300., [530., 930.]),
                part("hand_R", "body", 390., 1140., 100., 200., [440., 1180.]),
                part("hand_R_open", "body", 360., 1145., 125., 185., [440., 1180.]),
                part("hand_R_peace", "body", 360., 1145., 125., 185., [440., 1180.]),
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
            capabilities: Default::default(),
        };
        manifest.capabilities.hand_gestures_r = true;
        manifest.capabilities.has_hand_peace = true;
        manifest.parts[5].visible = false;
        manifest.parts[6].visible = false;

        let skel = Arc::new(generate_default_skeleton(&manifest));
        let mut pose = Vec::new();
        forward(&skel, &vec![0.0; skel.bones.len()], &mut pose);
        let mut deform = Live2DDeformState::new(manifest);
        deform.sync_shared_skeleton(&skel);
        let mut frame = Live2DFrameOutput::default();

        // Peace gesture (4) has a native 2D `hand_R_peace` sprite -> uses 2D, no 3D override.
        let mut peace = Live2DParams::default();
        peace.set("ParamArmR", 0.8);
        peace.set("ParamHandRGesture", 4.0);
        for i in 1..=15 {
            deform.evaluate(&peace, i as f32 / 60.0, true, &[], &mut frame);
            deform.apply_shared_skeleton(&skel, &pose, &mut frame);
        }
        assert!(frame.hand3d[0].is_none(), "native 2D peace sprite should be used");
        assert!(frame.draw_items.iter().any(|d| d.part_index == 6));

        // Chest heart (5) has NO 2D sprite -> smoothly falls back to 3D heart hand.
        let mut heart = Live2DParams::default();
        heart.set("ParamChestHeart", 1.0);
        for i in 16..=35 {
            deform.evaluate(&heart, i as f32 / 60.0, true, &[], &mut frame);
            deform.apply_shared_skeleton(&skel, &pose, &mut frame);
        }
        assert_eq!(frame.hand3d[0].map(|h| h.gesture), Some(5.0));
    }
}
