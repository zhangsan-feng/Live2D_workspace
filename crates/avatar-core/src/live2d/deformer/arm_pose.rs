//! Commercial Live2D multi-pose arm layer swapping (`Down` <-> `Raised` <-> `Chest`).
//!
//! Supports both industry-standard patterns automatically:
//! - Whole-arm swap (`arm_R_up`, `arm_R_chest`): replaces the entire hanging arm + forearm.
//! - Forearm-only swap (`arm_R_up_forearm`): replaces only the hanging forearm while keeping
//!   the upper arm and puff sleeve intact.
//!
//! When a swapped arm part specifies `wrist_anchor` in `rig.json`, the live hand smoothly
//! hands off onto the swapped arm's live deformed wrist; when omitted (complete hand-painted
//! raised arm+hand art), the hanging hand fades out cleanly to avoid double hands.

use crate::live2d::{
    manifest::{PartMeta, RigCapabilities},
    math::BodyShift,
    params::Live2DParams,
};

/// Soft dynamic depth shadow cast by a forward-lifted forearm onto its upper arm behind it,
/// reinforcing 2.5D forward separation without leaking onto the background.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ArmDepthShadow {
    /// Shadow opacity per side (`[Right, Left]`, `0.0` at rest -> up to `~0.22` when lifted forward).
    pub alpha: [f32; 2],
    /// Shadow pixel offset `[dx, dy]` per side in canvas pixels.
    pub offset: [[f32; 2]; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArmPoseSlot {
    Down = 0,
    Raised = 1,
    Chest = 2,
}

impl ArmPoseSlot {
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Live wrist anchor computed from an active alternate arm swap layer (`Raised` or `Chest`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwapWristAnchor {
    /// Live canvas-space wrist position (with torso + subtle pose sway applied).
    pub wrist: [f32; 2],
    /// Unit pointing direction from wrist toward fingertips.
    pub dir: [f32; 2],
    /// Smooth weight of the active alternate arm pose (`0..=1`).
    pub weight: f32,
    /// `true` if the swapped arm art leaves the wrist open for a live hand (`wrist_anchor` set);
    /// `false` if the swapped arm PNG already includes a painted hand (suppress the separate hand).
    pub has_open_wrist: bool,
    /// Part index of the swapped arm layer for the optional 3D hand renderer.
    pub part_index: usize,
    /// Live opacity of the swapped arm layer.
    pub opacity: f32,
}

/// Classifies an arm/sleeve part into `(is_left, ArmPoseSlot)`.
///
/// Recognizes explicit `armPose` metadata (`"down"`, `"raised"`/`"up"`/`"front"`, `"chest"`/`"heart"`)
/// as well as standard naming conventions (`arm_R_up*`, `arm_L_raised*`, `arm_R_front*`,
/// `arm_R_chest*`, `arm_L_heart*`, `arm_R_up_forearm*`, etc.).
pub fn classify_arm_pose_part(
    part_id: &str,
    explicit_pose: Option<&str>,
) -> Option<(bool, ArmPoseSlot)> {
    let (is_left, suffix) = if let Some(s) = part_id.strip_prefix("arm_L") {
        (true, s)
    } else if let Some(s) = part_id.strip_prefix("arm_R") {
        (false, s)
    } else if let Some(s) = part_id.strip_prefix("sleeve_L") {
        (true, s)
    } else if let Some(s) = part_id.strip_prefix("sleeve_R") {
        (false, s)
    } else {
        return None;
    };

    if let Some(ep) = explicit_pose {
        let slot = match ep.to_ascii_lowercase().as_str() {
            "down" | "rest" | "default" => ArmPoseSlot::Down,
            "raised" | "up" | "front" | "wave" => ArmPoseSlot::Raised,
            "chest" | "heart" => ArmPoseSlot::Chest,
            _ => ArmPoseSlot::Down,
        };
        return Some((is_left, slot));
    }

    let lower = suffix.to_ascii_lowercase();
    for seg in lower.split('_').filter(|s| !s.is_empty()) {
        if matches!(seg, "chest" | "heart") {
            return Some((is_left, ArmPoseSlot::Chest));
        }
        if matches!(seg, "up" | "raised" | "front" | "wave") {
            return Some((is_left, ArmPoseSlot::Raised));
        }
    }
    Some((is_left, ArmPoseSlot::Down))
}

#[derive(Debug, Clone, Copy)]
struct ArmPosePartEntry {
    part_index: usize,
    side: usize, // 0 = Right, 1 = Left
    slot: ArmPoseSlot,
    is_forearm_part: bool,
}

/// Stateful per-side smooth crossfade controller for multi-pose arm layer swapping.
#[derive(Debug, Clone, Default)]
pub(crate) struct ArmPoseSwapState {
    entries: Vec<ArmPosePartEntry>,
    is_alt_part: Vec<bool>,
    /// `[Right, Left][Down, Raised, Chest]` availability flags.
    has_slot: [[bool; 3]; 2],
    /// `[Right, Left][Raised, Chest]` true when every alt layer in that slot is forearm-only.
    forearm_only: [[bool; 3]; 2],
    /// Smoothed blend weights `[Right, Left][Down, Raised, Chest]`.
    weights: [[f32; 3]; 2],
    /// Latest live wrist handoff info per side for the hand deformer.
    live_wrist: [Option<SwapWristAnchor>; 2],
    baked_hand_weight: [f32; 2],
    transitioning: bool,
}

#[inline]
fn smoothstep01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl ArmPoseSwapState {
    pub fn from_parts(parts: &[PartMeta]) -> Self {
        let mut st = Self {
            entries: Vec::new(),
            is_alt_part: vec![false; parts.len()],
            has_slot: [[false; 3]; 2],
            forearm_only: [[true; 3]; 2],
            weights: [[1.0, 0.0, 0.0]; 2],
            live_wrist: [None, None],
            baked_hand_weight: [0.0; 2],
            transitioning: false,
        };
        for (idx, p) in parts.iter().enumerate() {
            let Some((is_left, slot)) = classify_arm_pose_part(&p.id, p.arm_pose.as_deref()) else {
                continue;
            };
            let side = usize::from(is_left);
            let si = slot.index();
            let is_forearm_part = p.id.to_ascii_lowercase().contains("forearm");
            st.entries.push(ArmPosePartEntry {
                part_index: idx,
                side,
                slot,
                is_forearm_part,
            });
            st.has_slot[side][si] = true;
            if slot != ArmPoseSlot::Down {
                st.is_alt_part[idx] = true;
                if !is_forearm_part {
                    st.forearm_only[side][si] = false;
                }
            }
        }
        st
    }

    pub fn has_any_alt(&self) -> bool {
        (0..2).any(|s| self.has_slot[s][1] || self.has_slot[s][2])
    }

    pub fn is_alt_part(&self, part_index: usize) -> bool {
        self.is_alt_part.get(part_index).copied().unwrap_or(false)
    }

    pub fn is_transitioning(&self) -> bool {
        self.transitioning
    }

    pub fn hand_opacity(&self, side: usize) -> f32 {
        1.0 - smoothstep01(self.baked_hand_weight[side])
    }

    pub fn live_wrist(&self, side: usize) -> Option<SwapWristAnchor> {
        self.live_wrist.get(side).copied().flatten()
    }

    /// Steps smooth pose crossfade weights for `[Right, Left]` and returns which alternate
    /// arm parts should be visible during deformation this frame.
    pub fn step_and_visibility(
        &mut self,
        params: &Live2DParams,
        dt: f32,
        hidden_layers: &[String],
        parts: &mut [super::RuntimePart],
    ) {
        self.live_wrist = [None, None];
        self.baked_hand_weight = [0.0; 2];
        self.transitioning = false;
        if !self.has_any_alt() {
            return;
        }
        let dt = dt.clamp(1.0 / 240.0, 0.05);
        let heart = params.get("ParamChestHeart").clamp(0.0, 1.0);

        for side in 0..2 {
            let has_raised = self.has_slot[side][1];
            let has_chest = self.has_slot[side][2];
            if !has_raised && !has_chest {
                self.weights[side] = [1.0, 0.0, 0.0];
                continue;
            }
            let (p_pose, p_arm, p_elbow) = if side == 0 {
                ("ParamArmPoseR", "ParamArmR", "ParamElbowR")
            } else {
                ("ParamArmPoseL", "ParamArmL", "ParamElbowL")
            };
            let manual = params.get(p_pose);
            let target: [f32; 3] = if manual >= -0.5 {
                let slot = manual.round().clamp(0.0, 2.0) as usize;
                if slot == 2 && has_chest {
                    [0.0, 0.0, 1.0]
                } else if (slot == 1 || slot == 2) && has_raised {
                    [0.0, 1.0, 0.0]
                } else {
                    [1.0, 0.0, 0.0]
                }
            } else {
                // Auto commercial swap mode: switch smoothly at inflection points.
                let lift = params.get(p_arm).max(0.0);
                let flex = params.get(p_elbow).max(0.0);
                let chest_t = smoothstep01((heart - 0.16) / 0.36);
                let raise_t = smoothstep01((lift.max(flex * 0.85) - 0.26) / 0.36);
                // Without Chest art the projected Down arm must remain available
                // for the live heart pose, even on models with a baked Raised hand.
                let raised = if has_raised {
                    raise_t * (1.0 - chest_t)
                } else {
                    0.0
                };
                let chest = if has_chest { chest_t } else { 0.0 };
                [1.0 - raised - chest, raised, chest]
            };

            let prev_alt = self.weights[side][1] + self.weights[side][2];
            let next_alt = target[1] + target[2];
            let rate = if next_alt > prev_alt { 14.0 } else { 10.0 };
            let k = 1.0 - (-dt * rate).exp();
            for i in 0..3 {
                let mut w = self.weights[side][i] + (target[i] - self.weights[side][i]) * k;
                if (target[i] - w).abs() < 0.004 {
                    w = target[i];
                }
                self.weights[side][i] = w.clamp(0.0, 1.0);
                self.transitioning |= self.weights[side][i] != target[i];
            }
        }

        // Toggle visibility of alt parts before vertex deformation so inactive poses cost 0 CPU.
        for &e in &self.entries {
            if e.slot == ArmPoseSlot::Down {
                continue;
            }
            let w = self.weights[e.side][e.slot.index()];
            let p = &mut parts[e.part_index];
            let user_hidden = hidden_layers.iter().any(|h| h == &p.meta.id);
            p.meta.visible = !user_hidden && w > 0.004;
        }
    }

    /// Applies alpha-conserving crossfade opacity + subtle live pose micro-sway to swapped arms,
    /// and computes the live wrist anchor for hand handoff.
    pub fn apply_opacity_and_sway(
        &mut self,
        params: &Live2DParams,
        body_shift: BodyShift,
        parts: &mut [super::RuntimePart],
    ) {
        if !self.has_any_alt() {
            return;
        }

        for side in 0..2 {
            let w_raised = self.weights[side][1];
            let w_chest = self.weights[side][2];
            let w_alt = (w_raised + w_chest).clamp(0.0, 1.0);
            if w_alt <= 0.004 {
                continue;
            }
            let full_arm = (1..=2)
                .filter(|&slot| !self.forearm_only[side][slot])
                .map(|slot| self.weights[side][slot])
                .sum::<f32>();
            let mut swaps = [None; 2];

            // Subtle organic micro-sway around authored raised/chest pivot so swapped art stays alive.
            let p_arm = if side == 0 { "ParamArmR" } else { "ParamArmL" };
            let arm_val = params.get(p_arm);
            let dir_sign = if side == 0 { 1.0f32 } else { -1.0f32 };
            let breath = (params.get("ParamBreath") - 0.5) * 0.025;
            let raised_sway =
                ((arm_val - 0.78) * 0.14 * dir_sign + breath * dir_sign).clamp(-0.18, 0.18);

            for &e in &self.entries {
                if e.side != side {
                    continue;
                }
                let p = &mut parts[e.part_index];
                if e.slot == ArmPoseSlot::Down {
                    let weight = if e.is_forearm_part { w_alt } else { full_arm };
                    p.live_opacity *= (1.0 - weight * weight).clamp(0.0, 1.0);
                    continue;
                }
                let w = self.weights[side][e.slot.index()];
                if w <= 0.004 || !p.meta.visible {
                    p.live_opacity = 0.0;
                    continue;
                }
                p.live_opacity *= smoothstep01(w);

                let sway_angle = if e.slot == ArmPoseSlot::Raised {
                    raised_sway
                } else {
                    0.0
                };
                let (s_ang, c_ang) = sway_angle.sin_cos();
                // Pivot sway around live deformed pivot (preserving body_shift translation).
                let mut piv = p.meta.pivot;
                if body_shift.active {
                    piv = body_shift.project(piv[0], piv[1], 1.0).0;
                }
                if sway_angle.abs() > 1e-4 {
                    let pos = &mut p.deformed_positions;
                    for i in (0..pos.len()).step_by(2) {
                        let dx = pos[i] - piv[0];
                        let dy = pos[i + 1] - piv[1];
                        pos[i] = piv[0] + dx * c_ang - dy * s_ang;
                        pos[i + 1] = piv[1] + dx * s_ang + dy * c_ang;
                    }
                }

                // Multiple layers may share the same arm pose. Prefer its explicit wrist.
                let slot = &mut swaps[e.slot.index() - 1];
                if !slot.is_some_and(|old: SwapWristAnchor| old.has_open_wrist) {
                    let has_open_wrist = p.meta.wrist_anchor.is_some();
                    let raw_wrist = p.meta.wrist_anchor.unwrap_or([
                        p.meta.bounds.x + p.meta.bounds.w * 0.5,
                        p.meta.bounds.y + p.meta.bounds.h * 0.18,
                    ]);
                    let mut live_w = if body_shift.active {
                        body_shift.project(raw_wrist[0], raw_wrist[1], 1.0).0
                    } else {
                        raw_wrist
                    };
                    if sway_angle.abs() > 1e-4 {
                        let dx = live_w[0] - piv[0];
                        let dy = live_w[1] - piv[1];
                        live_w = [
                            piv[0] + dx * c_ang - dy * s_ang,
                            piv[1] + dx * s_ang + dy * c_ang,
                        ];
                    }
                    let base_dir = p.meta.wrist_dir.unwrap_or([0.0, -1.0]);
                    let dl = (base_dir[0] * base_dir[0] + base_dir[1] * base_dir[1])
                        .sqrt()
                        .max(1e-4);
                    let nd = [base_dir[0] / dl, base_dir[1] / dl];
                    let live_dir = [nd[0] * c_ang - nd[1] * s_ang, nd[0] * s_ang + nd[1] * c_ang];
                    *slot = Some(SwapWristAnchor {
                        wrist: live_w,
                        dir: live_dir,
                        weight: w,
                        has_open_wrist,
                        part_index: e.part_index,
                        opacity: p.live_opacity,
                    });
                }
            }
            self.baked_hand_weight[side] = swaps
                .iter()
                .flatten()
                .filter(|swap| !swap.has_open_wrist)
                .map(|swap| swap.weight)
                .sum();
            self.live_wrist[side] = blend_swaps(swaps);
        }
    }
}

/// Keep the wrist continuous while Raised and Chest artwork overlap. A painted
/// hand contributes only opacity, while an open sleeve supplies a target frame.
fn blend_swaps(swaps: [Option<SwapWristAnchor>; 2]) -> Option<SwapWristAnchor> {
    let [Some(a), Some(b)] = swaps else {
        return swaps.into_iter().flatten().next();
    };
    let mut result = if a.has_open_wrist != b.has_open_wrist {
        if a.has_open_wrist { a } else { b }
    } else if a.weight >= b.weight {
        a
    } else {
        b
    };
    result.weight = (a.weight + b.weight).min(1.0);
    if a.has_open_wrist && b.has_open_wrist {
        let t = b.weight / (a.weight + b.weight);
        for i in 0..2 {
            result.wrist[i] = a.wrist[i] + (b.wrist[i] - a.wrist[i]) * t;
        }
        let turn = crate::live2d::skeleton2d::angle_between(a.dir, b.dir) * t;
        result.dir = crate::live2d::skeleton2d::rotate(a.dir, turn);
    }
    Some(result)
}

/// Populates multi-pose arm capabilities on `RigCapabilities` from parsed parts.
pub fn populate_arm_pose_capabilities(parts: &[PartMeta], caps: &mut RigCapabilities) {
    for p in parts {
        let Some((is_left, slot)) = classify_arm_pose_part(&p.id, p.arm_pose.as_deref()) else {
            continue;
        };
        if slot == ArmPoseSlot::Down {
            continue;
        }
        if is_left {
            caps.arm_poses_l = true;
            if slot == ArmPoseSlot::Chest {
                caps.has_arm_chest_l = true;
            }
        } else {
            caps.arm_poses_r = true;
            if slot == ArmPoseSlot::Chest {
                caps.has_arm_chest_r = true;
            }
        }
    }
}
