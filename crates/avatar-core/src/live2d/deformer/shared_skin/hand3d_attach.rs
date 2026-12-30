//! Optional hybrid hand attachment when ParamHand3DEnabled is active.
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
    pub(in crate::live2d::deformer) fn emit_hand3d_placements(
        &mut self,
        rig: &SkeletonRig,
        pose: &SkeletonPose,
        out: &mut Live2DFrameOutput,
    ) {
        let body_shift = self.last_anchor_frames.body_shift;
        let dt = self.last_eval_dt.clamp(1.0 / 240.0, 0.05);
        out.hand3d = [None, None];
        if !self.hand3d_enabled {
            self.hand3d_blend = [0.0; 2];
            return;
        }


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
            let has_matching_2d = self.manifest.parts.iter().any(|part| {
                crate::live2d::motion::classify_hand_part(&part.id)
                    .is_some_and(|(left, g)| usize::from(left) == side_idx && g == req_g)
            });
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

    }
}
