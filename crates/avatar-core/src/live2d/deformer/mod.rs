//! Top-level Live2D CPU deformer state producing flat GPU-ready vertices and draw items.

pub mod anchors;
pub mod arm_pose;
mod attachments;
mod bone_skin;
mod eye_gaze;
pub mod kinematics;
pub mod part_deform;
mod part_deform_head;
mod shared_skin;

pub use arm_pose::{
    ArmDepthShadow, ArmPoseSlot, classify_arm_pose_part, populate_arm_pose_capabilities,
};

use std::collections::HashMap;

use anchors::{UnifiedAnchors, build_part_mesh, classify_bust_mode, compute_unified_anchors};
use kinematics::FrameKinematics;
use part_deform::{BakedVertexBlend, OpacityBlend, RuntimePart, deform_single_part};

use super::{
    grip_glue::{
        apply_grip_offset_in_place, apply_rigid_grip_offset_in_place,
        apply_rigid_se2_grip_from_rest, apply_similarity_grip_from_rest, build_glue_pairs,
        deform_pendant_rest_in_place, glue_strength_at, resolve_effective_grip_mode,
        resolve_grip_order, sample_grid, sample_grid_rigid_frame,
    },
    keyforms::{
        CompiledKeyforms, DeformerState, add_vertex_shape_into, compile_keyforms,
        eval_keyforms_into, eval_keyforms_rotation, update_deformer_state,
    },
    manifest::{PartBlendMode, PartGripMode, RigGlue, RigManifest},
    math::{eval_cubic_warp_delta, hash_id_to_phase},
    motion::classify_hand_part,
    params::Live2DParams,
    roles::{PartRole, resolve_role},
};

/// Packed 16-byte GPU vertex matching `live2d.wgsl` (`position: vec2<f32>, uv: vec2<f32>`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
#[repr(C)]
pub struct Live2DVertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
}

/// Single renderable draw command emitted in exact back-to-front draw order.
#[derive(Debug, Clone, Copy)]
pub struct Live2DDrawItem {
    pub part_index: usize,
    pub index_start: u32,
    pub index_count: u32,
    pub wire_index_start: u32,
    pub wire_index_count: u32,
    pub clip_by_index: Option<usize>,
    pub clip_invert: bool,
    pub blend: PartBlendMode,
    pub opacity: f32,
    pub led_glow: f32,
    pub cheek_blush: f32,
    pub sparkle_boost: f32,
    pub v_clip: [f32; 2],
    pub is_face_base: bool,
    pub is_fringe_last: bool,
    pub is_main_fringe: bool,
    /// When `Some(0)` (Right) or `Some(1)` (Left), attaches a 16-bone 3D cel-shaded hand
    /// at this draw-order slot.
    pub hand3d_side: Option<u8>,
    /// `true` for split 2D `hand_*` strips (hidden and replaced by the 3D hand);
    /// `false` for wrist-clipped unsplit `arm_*` layers (drawn first, then 3D hand right after).
    pub hand3d_replace: bool,
    /// `0=none, 1=R upper receiver, 2=L upper receiver, 3=R forearm caster, 4=L forearm caster`.
    pub arm_shadow_role: u8,
}

/// Complete deformed frame snapshot ready for `Pipeline2D` upload.
#[derive(Debug, Clone, Default)]
pub struct Live2DFrameOutput {
    pub canvas_width: f32,
    pub canvas_height: f32,
    pub vertices: Vec<Live2DVertex>,
    pub draw_items: Vec<Live2DDrawItem>,
    pub fringe_indices: Vec<usize>,
    pub lash_through_indices: Vec<usize>,
    pub brow_indices: Vec<usize>,
    pub bangs_shadow_offset: [f32; 2],
    pub bangs_shadow_alpha: f32,
    pub bangs_shadow_color: [f32; 3],
    /// Live wrist-anchored 3D hand placements (`[0] = Right`, `[1] = Left`).
    pub hand3d: [Option<super::hand3d::Hand3DPlacement>; 2],
    /// Dynamic 2.5D forearm-over-upper-arm depth shadow parameters.
    pub arm_shadow: ArmDepthShadow,
}

struct RuntimeDeformer {
    is_rotation: bool,
    is_cubic_bezier: bool,
    keyforms: CompiledKeyforms,
    blends: Vec<CompiledKeyforms>,
    live_dx: Vec<f32>,
    live_dy: Vec<f32>,
    blend_dx: Vec<f32>,
    blend_dy: Vec<f32>,
    sample_dx: [f32; 16],
    sample_dy: [f32; 16],
}

struct RuntimeGlue {
    spec: RigGlue,
    a_idx: usize,
    b_idx: usize,
    pairs: Vec<(usize, usize)>,
}

/// Stateful CPU deformer runtime for a single loaded `RigManifest`.
pub struct Live2DDeformState {
    manifest: RigManifest,
    anchors: UnifiedAnchors,
    parts: Vec<RuntimePart>,
    deformers: Vec<RuntimeDeformer>,
    deformer_states: Vec<DeformerState>,
    grip_order: Vec<usize>,
    /// Pre-resolved `(part_target1_idx, part_target2_idx)` aligned 1:1 with `parts`.
    grip_target_indices: Vec<(Option<usize>, Option<usize>)>,
    glues: Vec<RuntimeGlue>,
    fringe_indices: Vec<usize>,
    lash_through_indices: Vec<usize>,
    brow_indices: Vec<usize>,
    hand_parts: Vec<(usize, bool, u8)>,
    static_indices: Vec<u32>,
    static_wire_indices: Vec<u32>,
    total_vertices: usize,
    shared_skin_cache: shared_skin::SkinCache,
    last_anchor_frames: shared_skin::SkeletonAnchorFrames,
    /// Cached `(gesture, arm_lift, wrist_twist)` for `[Right, Left]` from `evaluate`.
    last_hand_drive: [(f32, f32, f32); 2],
    /// Smoothed 2D-rest (`0.0`) -> 3D-active (`1.0`) hand blend for `[Right, Left]`.
    hand3d_blend: [f32; 2],
    arm_pose: arm_pose::ArmPoseSwapState,
    last_eval_time: Option<f32>,
    last_eval_dt: f32,
}

impl Live2DDeformState {
    pub fn new(mut manifest: RigManifest) -> Self {
        let anchors = compute_unified_anchors(&manifest);
        let mut by_id = HashMap::with_capacity(manifest.parts.len());
        for (i, p) in manifest.parts.iter().enumerate() {
            by_id.insert(p.id.as_str(), i);
        }

        let mut grip_targets = vec![false; manifest.parts.len()];
        for p in &manifest.parts {
            if let Some(g) = &p.grip {
                if let Some(&idx) = by_id.get(g.part.as_str()) {
                    grip_targets[idx] = true;
                }
                if let Some(p2) = &g.part2
                    && let Some(&idx) = by_id.get(p2.as_str())
                {
                    grip_targets[idx] = true;
                }
            }
        }

        let mut parts = Vec::with_capacity(manifest.parts.len());
        let mut static_indices = Vec::new();
        let mut static_wire_indices = Vec::new();
        let mut total_vertices = 0usize;
        let mut fringe_indices = Vec::new();
        let mut lash_through_indices = Vec::new();
        let mut brow_indices = Vec::new();
        let mut hand_parts = Vec::new();

        for (idx, meta) in manifest.parts.iter().enumerate() {
            let resolved = resolve_role(
                &meta.id,
                &meta.group,
                meta.role.as_deref(),
                meta.side.as_deref(),
                meta.role_as.as_deref(),
            );
            let bust_mode = classify_bust_mode(resolved.role, meta, manifest.bust);
            let built = build_part_mesh(
                meta,
                resolved.role,
                bust_mode,
                manifest.bust,
                grip_targets[idx],
            );
            let v_count = built.base_positions.len() / 2;
            let base_v = total_vertices as u32;
            total_vertices += v_count;

            let index_start = static_indices.len() as u32;
            for &i in &built.indices {
                static_indices.push(base_v + u32::from(i));
            }
            let index_count = built.indices.len() as u32;

            let wire_index_start = static_wire_indices.len() as u32;
            for &i in &built.wire_indices {
                static_wire_indices.push(base_v + u32::from(i));
            }
            let wire_index_count = built.wire_indices.len() as u32;

            let mut vertex_blends = Vec::new();
            let mut opacity_blends = Vec::new();
            for blend in &manifest.blends {
                for pt in &blend.parts {
                    if pt.part != meta.id {
                        continue;
                    }
                    if pt.opacity.iter().any(|&o| o.abs() > 1e-5) {
                        opacity_blends.push(OpacityBlend {
                            param: blend.param.clone(),
                            keys: blend.keys.clone(),
                            values: pt.opacity.clone(),
                        });
                    }
                    if let Some(shapes) = &pt.shapes {
                        let forms: Vec<Vec<f32>> = shapes
                            .iter()
                            .map(|sh| {
                                let mut f = vec![0.0f32; built.base_positions.len()];
                                add_vertex_shape_into(sh, &built.base_positions, &mut f);
                                f
                            })
                            .collect();
                        vertex_blends.push(BakedVertexBlend {
                            param: blend.param.clone(),
                            keys: blend.keys.clone(),
                            forms,
                        });
                    }
                }
            }

            if resolved.role == PartRole::HairBangs {
                fringe_indices.push(idx);
            }
            if matches!(
                resolved.role,
                PartRole::EyeLashesUpper | PartRole::EyeCrease | PartRole::EyeClosed
            ) {
                lash_through_indices.push(idx);
            }
            if resolved.role == PartRole::Brow {
                brow_indices.push(idx);
            }
            if let Some((is_l, gesture)) = classify_hand_part(&meta.id) {
                hand_parts.push((idx, is_l, gesture));
            }

            let clip_by_index = meta
                .clip_by
                .as_deref()
                .and_then(|cid| by_id.get(cid).copied());

            let mut runtime_meta = meta.clone();
            // Drop authored raw mesh vectors from runtime metadata once baked into flat buffers.
            runtime_meta.mesh = None;

            parts.push(RuntimePart {
                meta: runtime_meta,
                role: resolved.role,
                side_sign: resolved.side,
                bust_mode,
                bust_anchor: [
                    meta.bounds.x + meta.bounds.w * 0.5,
                    meta.bounds.y + meta.bounds.h * 0.75,
                ],
                hash_phase: if matches!(resolved.role, PartRole::Twintail | PartRole::PropHand) {
                    0.0
                } else {
                    hash_id_to_phase(&meta.id)
                },
                is_back_layer: meta.id.ends_with("_back"),
                is_bow_head: meta.id.starts_with("bow_head_"),
                is_neck_sub_part: meta.id.contains("neck"),
                is_iris_glow: meta.id.contains("iris_glow"),
                is_tail_glow: meta.id.contains("whale_tail_glow"),
                is_skirt_panel: meta.id.starts_with("skirt_panel_"),
                is_skirt_ribbon: meta.id.starts_with("skirt_ribbon_"),
                deformed_positions: built.base_positions.clone(),
                vertex_offset_scratch: vec![0.0; built.base_positions.len()],
                base_positions: built.base_positions,
                uvs: built.uvs,
                grid: built.grid,
                vertex_blends,
                opacity_blends,
                deformer_chain: Vec::new(),
                clip_by_index,
                live_opacity: meta.opacity,
                live_led_glow: 0.0,
                live_cheek_blush: 0.0,
                live_sparkle_boost: 0.0,
                live_v_clip: [-1.0, 0.0],
                base_vertex_offset: base_v,
                index_start,
                index_count,
                wire_index_start,
                wire_index_count,
            });
        }

        // Compile head9Axis / top-level deformers.
        let mut deformers = Vec::new();
        let mut deformer_states = Vec::new();
        if let Some(h9) = &manifest.head9axis {
            let mut def_by_id = HashMap::new();
            let mut parent_indices = Vec::new();
            for def in &h9.deformers {
                let di = deformers.len();
                def_by_id.insert(def.id.as_str(), di);
                let parent = def
                    .parent
                    .as_deref()
                    .and_then(|pid| def_by_id.get(pid).copied());
                parent_indices.push(parent);
                let n = if def.is_rotation {
                    1
                } else if let Some([c, r]) = def.lattice {
                    (c + 1) * (r + 1)
                } else {
                    16
                };
                deformer_states.push(DeformerState::from_deformer(def, parent));
                deformers.push(RuntimeDeformer {
                    is_rotation: def.is_rotation,
                    is_cubic_bezier: !def.is_rotation && def.lattice.is_none(),
                    keyforms: compile_keyforms(&def.keyforms, n),
                    blends: Vec::new(),
                    live_dx: vec![0.0; n],
                    live_dy: vec![0.0; n],
                    blend_dx: vec![0.0; n],
                    blend_dy: vec![0.0; n],
                    sample_dx: [0.0; 16],
                    sample_dy: [0.0; 16],
                });
            }
            for blend in &manifest.blends {
                for dt in &blend.deformers {
                    if let Some(target) = deformers.get_mut(dt.deformer) {
                        let n = target.live_dx.len();
                        target.blends.push(compile_keyforms(&dt.keyforms, n));
                    }
                }
            }
            for (di, def) in h9.deformers.iter().enumerate() {
                for pid in &def.parts {
                    if let Some(&pidx) = by_id.get(pid.as_str()) {
                        let mut chain = Vec::new();
                        let mut cur = Some(di);
                        while let Some(k) = cur {
                            if chain.len() >= 32 {
                                break;
                            }
                            chain.push(k);
                            cur = parent_indices[k];
                        }
                        parts[pidx].deformer_chain = chain;
                    }
                }
            }
        }

        let grip_order = resolve_grip_order(&manifest.parts);
        let grip_target_indices: Vec<(Option<usize>, Option<usize>)> = manifest
            .parts
            .iter()
            .map(|p| {
                let Some(g) = &p.grip else {
                    return (None, None);
                };
                let t1 = by_id.get(g.part.as_str()).copied();
                let t2 = g
                    .part2
                    .as_deref()
                    .and_then(|id| by_id.get(id).copied())
                    .or(t1);
                (t1, t2)
            })
            .collect();

        let mut glues = Vec::new();
        for g in &manifest.glue {
            if let (Some(&ai), Some(&bi)) = (by_id.get(g.a.as_str()), by_id.get(g.b.as_str())) {
                let pairs = build_glue_pairs(
                    &parts[ai].base_positions,
                    &parts[bi].base_positions,
                    g.near,
                    g.within,
                );
                if !pairs.is_empty() {
                    glues.push(RuntimeGlue {
                        spec: g.clone(),
                        a_idx: ai,
                        b_idx: bi,
                        pairs,
                    });
                }
            }
        }

        // Free authored raw PartMesh buffers from manifest now that meshes are baked.
        for p in &mut manifest.parts {
            p.mesh = None;
        }
        // Free raw blends & head9axis JSON payloads already compiled into RuntimeDeformer/RuntimePart.
        manifest.blends.clear();
        manifest.blends.shrink_to_fit();
        manifest.head9axis = None;

        let arm_pose = arm_pose::ArmPoseSwapState::from_parts(&manifest.parts);
        Self {
            manifest,
            anchors,
            parts,
            deformers,
            deformer_states,
            grip_order,
            grip_target_indices,
            glues,
            fringe_indices,
            lash_through_indices,
            brow_indices,
            hand_parts,
            static_indices,
            static_wire_indices,
            total_vertices,
            shared_skin_cache: Default::default(),
            last_anchor_frames: Default::default(),
            last_hand_drive: [(0.0, 0.0, 0.0); 2],
            hand3d_blend: [0.0, 0.0],
            arm_pose,
            last_eval_time: None,
            last_eval_dt: 1.0 / 60.0,
        }
    }

    pub fn manifest(&self) -> &RigManifest {
        &self.manifest
    }

    pub fn static_indices(&self) -> &[u32] {
        &self.static_indices
    }

    pub fn static_wire_indices(&self) -> &[u32] {
        &self.static_wire_indices
    }

    /// Releases CPU copies of static triangle/wireframe indices once uploaded to GPU index buffers.
    pub fn release_cpu_indices(&mut self) {
        self.static_indices = Vec::new();
        self.static_wire_indices = Vec::new();
    }

    pub fn part_count(&self) -> usize {
        self.parts.len()
    }

    pub fn apply_bone_skin(
        &self,
        rig: &super::bones::BoneRig,
        pose: &super::bones::BonePose,
        shared: &super::skeleton2d::SkeletonRig,
        out: &mut Live2DFrameOutput,
    ) {
        for part in &self.parts {
            // Shared-tree binding takes precedence; legacy settings are retained for unbind.
            if shared.layers.contains_key(&part.meta.id) {
                continue;
            }
            let Some(binding) = rig.get(&part.meta.id) else {
                continue;
            };
            let mut angles = pose.get(&part.meta.id).copied().unwrap_or_default();
            let mut cumulative = 0.0;
            for (angle, rotation) in angles.iter_mut().zip(binding.rotations) {
                cumulative += rotation;
                *angle += cumulative;
            }
            let start = part.base_vertex_offset as usize;
            let end = start + part.base_positions.len() / 2;
            let b = part.meta.bounds;
            bone_skin::skin(
                binding,
                &angles,
                &part.base_positions,
                &mut out.vertices[start..end],
                [b.x, b.y, b.w, b.h],
            );
        }
    }

    /// Visible geometry whose positions depend on time even with unchanged parameters.
    pub fn has_time_animated_geometry(&self) -> bool {
        if self.arm_pose.is_transitioning()
            || self.hand3d_blend.iter().any(|&b| b > 0.005 && b < 0.995)
        {
            return true;
        }
        self.parts.iter().any(|part| {
            part.meta.visible
                && part.live_opacity > 0.001
                && matches!(part.role, PartRole::EyeStarry | PartRole::PropFloat)
        })
    }

    /// Evaluates one frame of deformation into `out` (reusing its allocations).
    pub fn evaluate(
        &mut self,
        params: &Live2DParams,
        time_secs: f32,
        head9axis_enabled: bool,
        hidden_layers: &[String],
        out: &mut Live2DFrameOutput,
    ) {
        // Sync visibility with hand gesture switching + user hidden layers.
        let gesture_r_f = params.get("ParamHandRGesture").clamp(0.0, 4.0);
        let gesture_l_f = params.get("ParamHandLGesture").clamp(0.0, 4.0);
        let gesture_r = gesture_r_f.round() as u8;
        let gesture_l = gesture_l_f.round() as u8;
        self.last_eval_dt = match self.last_eval_time {
            Some(prev) if time_secs > prev => (time_secs - prev).clamp(1.0 / 240.0, 0.05),
            _ => 1.0 / 60.0,
        };
        self.last_eval_time = Some(time_secs);
        self.last_hand_drive = [
            (gesture_r_f, params.get("ParamArmR"), params.get("ParamWristR")),
            (gesture_l_f, params.get("ParamArmL"), params.get("ParamWristL")),
        ];
        // Keep the open 2D hand as a fallback for rigs without articulated hands.
        if params.get("ParamChestHeart") > 0.5 {
            for drive in &mut self.last_hand_drive {
                drive.0 = 5.;
            }
        }
        let tears = params.get("ParamTears").clamp(0., 1.);
        out.hand3d = [None, None];
        out.arm_shadow = ArmDepthShadow::default();
        for (idx, part) in self.parts.iter_mut().enumerate() {
            let authored_vis = self.manifest.parts[idx].visible;
            let tear = matches!(part.meta.id.as_str(), "eye_R_tear" | "eye_L_tear");
            part.meta.visible = (authored_vis || (tear && tears > 0.004))
                && !hidden_layers.iter().any(|h| h == &part.meta.id);
            if tear && !authored_vis {
                part.meta.opacity = self.manifest.parts[idx].opacity * tears;
            }
        }
        if self.manifest.capabilities.hand_gestures_r || self.manifest.capabilities.hand_gestures_l
        {
            for &(idx, is_l, g) in &self.hand_parts {
                let active = if is_l {
                    if self.manifest.capabilities.hand_gestures_l {
                        gesture_l
                    } else {
                        continue;
                    }
                } else if self.manifest.capabilities.hand_gestures_r {
                    gesture_r
                } else {
                    continue;
                };
                if !hidden_layers.iter().any(|h| h == &self.parts[idx].meta.id) {
                    self.parts[idx].meta.visible = g == active;
                }
            }
        }
        self.arm_pose.step_and_visibility(params, self.last_eval_dt, hidden_layers, &mut self.parts);

        let turn_on = head9axis_enabled && self.manifest.capabilities.head9axis;

        // Evaluate deformer tree.
        for di in 0..self.deformers.len() {
            let def = &mut self.deformers[di];
            if turn_on {
                eval_keyforms_into(&def.keyforms, params, &mut def.live_dx, &mut def.live_dy);
            } else {
                def.live_dx.fill(0.0);
                def.live_dy.fill(0.0);
            }
            let mut rot = if turn_on && def.is_rotation {
                eval_keyforms_rotation(&def.keyforms, params)
            } else {
                [0.0, 1.0]
            };
            if turn_on {
                for b in &def.blends {
                    if eval_keyforms_into(b, params, &mut def.blend_dx, &mut def.blend_dy) {
                        for k in 0..def.live_dx.len() {
                            def.live_dx[k] += def.blend_dx[k];
                            def.live_dy[k] += def.blend_dy[k];
                        }
                    }
                    if def.is_rotation {
                        let br = eval_keyforms_rotation(b, params);
                        rot[0] += br[0];
                        rot[1] += br[1] - 1.0;
                    }
                }
            }
            if def.is_cubic_bezier && def.live_dx.len() == 16 {
                let gx: [f32; 16] = def.live_dx.as_slice().try_into().unwrap();
                let gy: [f32; 16] = def.live_dy.as_slice().try_into().unwrap();
                for k in 0..16 {
                    let u = (k % 4) as f32 / 3.0;
                    let v = (k / 4) as f32 / 3.0;
                    let d = eval_cubic_warp_delta(u, v, &gx, &gy);
                    def.sample_dx[k] = d[0];
                    def.sample_dy[k] = d[1];
                }
                update_deformer_state(
                    &mut self.deformer_states,
                    di,
                    &def.sample_dx,
                    &def.sample_dy,
                    rot[0],
                    rot[1],
                );
            } else {
                update_deformer_state(
                    &mut self.deformer_states,
                    di,
                    &def.live_dx,
                    &def.live_dy,
                    rot[0],
                    rot[1],
                );
            }
        }

        let has_visible_pout = self
            .parts
            .iter()
            .any(|p| p.role == PartRole::MouthPout && p.meta.visible && p.meta.opacity > 0.004);
        let has_visible_tongue_out = self.parts.iter().any(|p| {
            p.role == PartRole::MouthTongueOut && p.meta.visible && p.meta.opacity > 0.004
        });

        let kin = FrameKinematics::prepare(
            params,
            &self.manifest,
            &self.anchors,
            time_secs,
            turn_on,
            has_visible_pout,
            has_visible_tongue_out,
        );
        self.last_anchor_frames.update(
            &kin,
            &self.shared_skin_cache.rig,
            &self.shared_skin_cache.bone_arm_roots,
        );
        let suppressed_pair = if self.shared_skin_cache.any_suppressed {
            let sp = shared_skin::suppress_physics3_sway_params(params);
            let sk = FrameKinematics::prepare(
                &sp,
                &self.manifest,
                &self.anchors,
                time_secs,
                turn_on,
                has_visible_pout,
                has_visible_tongue_out,
            );
            Some((sp, sk))
        } else {
            None
        };

        let vis_flags: Vec<bool> = self.parts.iter().map(|p| p.meta.visible).collect();
        for idx in 0..self.parts.len() {
            if !self.parts[idx].meta.visible {
                self.parts[idx].live_opacity = 0.0;
                continue;
            }
            let grip_vis = self.grip_target_indices[idx]
                .0
                .is_some_and(|ti| vis_flags[ti]);
            let (part_params, part_kin) = if let Some((sp, sk)) = &suppressed_pair
                && self
                    .shared_skin_cache
                    .part_suppresses_physics3
                    .get(idx)
                    .copied()
                    .unwrap_or(false)
            {
                (sp, sk)
            } else {
                (params, &kin)
            };
            let suppress_arm_ffd = self.arm_pose.is_alt_part(idx)
                || self.shared_skin_cache.part_suppresses_arm_ffd.get(idx).copied().unwrap_or(false);
            let arm_frame = self.shared_skin_cache.part_arm_roots.get(idx).copied().flatten()
                .and_then(|root| self.last_anchor_frames.arms.get(root).copied());
            deform_single_part(
                &mut self.parts[idx],
                part_params,
                &self.manifest,
                &self.anchors,
                part_kin,
                &self.deformer_states,
                grip_vis,
                suppress_arm_ffd,
                arm_frame,
                self.shared_skin_cache.part_shoulder_attachments.get(idx).copied().flatten(),
            );
        }

        self.apply_grips(&kin);
        self.apply_glues(params);
        self.arm_pose.apply_opacity_and_sway(params, kin.body_shift, &mut self.parts);

        // Pack vertices into a single flat buffer & build draw list.
        out.canvas_width = self.manifest.canvas_width;
        out.canvas_height = self.manifest.canvas_height;
        out.vertices.clear();
        out.vertices.reserve(self.total_vertices);
        for part in &self.parts {
            let pos = &part.deformed_positions;
            let uvs = &part.uvs;
            for i in (0..pos.len()).step_by(2) {
                out.vertices.push(Live2DVertex {
                    position: [pos[i], pos[i + 1]],
                    uv: [uvs[i], uvs[i + 1]],
                });
            }
        }

        let last_fringe = self
            .fringe_indices
            .iter()
            .copied()
            .rev()
            .find(|&i| self.parts[i].meta.visible && self.parts[i].live_opacity > 0.02);

        out.draw_items.clear();
        for (idx, part) in self.parts.iter().enumerate() {
            if part.meta.mask_only || !part.meta.visible || part.live_opacity <= 0.004 {
                continue;
            }
            let clip_by = if part.role == PartRole::MouthTongueOut {
                None
            } else {
                part.clip_by_index
            };
            if let Some(m_idx) = clip_by {
                let m = &self.parts[m_idx];
                if !m.meta.visible || m.live_opacity <= 0.01 {
                    if !part.meta.clip_invert {
                        continue;
                    }
                }
            }
            out.draw_items.push(Live2DDrawItem {
                part_index: idx,
                index_start: part.index_start,
                index_count: part.index_count,
                wire_index_start: part.wire_index_start,
                wire_index_count: part.wire_index_count,
                clip_by_index: clip_by.filter(|&mi| {
                    self.parts[mi].meta.visible && self.parts[mi].live_opacity > 0.01
                }),
                clip_invert: part.meta.clip_invert,
                blend: part.meta.blend,
                opacity: part.live_opacity,
                led_glow: part.live_led_glow,
                cheek_blush: part.live_cheek_blush,
                sparkle_boost: part.live_sparkle_boost,
                v_clip: part.live_v_clip,
                is_face_base: part.role == PartRole::FaceBase,
                is_fringe_last: last_fringe == Some(idx),
                is_main_fringe: part.meta.id == "hair_bangs"
                    || part.meta.id.starts_with("hair_bangs_"),
                hand3d_side: classify_hand_part(&part.meta.id).map(|(is_l, _)| u8::from(is_l)),
                hand3d_replace: classify_hand_part(&part.meta.id).is_some(),
                arm_shadow_role: 0,
            });
        }

        out.fringe_indices.clear();
        out.fringe_indices.extend_from_slice(&self.fringe_indices);
        out.lash_through_indices.clear();
        out.lash_through_indices
            .extend_from_slice(&self.lash_through_indices);
        out.brow_indices.clear();
        out.brow_indices.extend_from_slice(&self.brow_indices);

        let bs = self.manifest.render.bangs_shadow;
        let reach = 1.0 + kin.body_shift.z * 0.13;
        out.bangs_shadow_offset = [-kin.ax * 4.5 * reach, bs.offset_y * reach];
        out.bangs_shadow_alpha = bs.alpha;
        out.bangs_shadow_color = bs.color;
    }
}
