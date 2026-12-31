//! Top-level Live2D CPU deformer state producing flat GPU-ready vertices and draw items.

pub mod anchors;
pub mod arm_pose;
mod attachments;
mod bone_skin;
mod build;
pub mod setup_mesh;
mod eye_gaze;
mod eye_lids;
mod generic;
mod warp_subdivision;
mod hand2d;
pub mod kinematics;
mod layers;
mod node_animation;
mod warp_viewport;
pub use warp_viewport::PosedWarpControl;
mod edited_topology;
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
    pub color: super::layer_tree::appearance::LayerColor,
    pub led_glow: f32,
    pub cheek_blush: f32,
    pub sparkle_boost: f32,
    pub v_clip: [f32; 2],
    pub is_face_base: bool,
    pub is_fringe_last: bool,
    pub is_main_fringe: bool,
    /// Hand side for wrist handoff and optional 3D rendering (`0` right, `1` left).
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
    pub mask_sources: Vec<Live2DDrawItem>,
    pub isolated_groups: Vec<Vec<(usize,f32)>>,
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
    id: String,
    authored_parent: Option<usize>,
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
    hands: hand2d::Hands,
    hand3d_enabled: bool,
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
    eye_motion: [eye_gaze::EyeMotion; 2],
    layers: layers::Layers,
    layer_tree_flip: super::layer_tree::LayerFlipState,
    last_node_animation: Vec<Option<super::layer_tree::animation::NodeAnimationSample>>,
    last_node_animation_z: Vec<f32>,
    last_node_physics_deformer: Vec<bool>,
    last_eval_time: Option<f32>,
    last_eval_dt: f32,
}

impl Live2DDeformState {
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
        if shared.evaluation.generic() { return; }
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

    /// A hand transition must finish even in manual mode with physics disabled.
    pub fn hand_transition_active(&self) -> bool {
        self.hands.moving()
            || self.arm_pose.is_transitioning()
            || self.hand3d_blend.iter().any(|&b| b > 0.005 && b < 0.995)
    }

    /// Keep evaluating an eye until the last blink impulse has decayed.
    pub fn eye_inertia_active(&self) -> bool {
        self.eye_motion.iter().any(eye_gaze::EyeMotion::settling)
    }

    /// Visible geometry whose positions depend on time even with unchanged parameters.
    pub fn has_time_animated_geometry(&self) -> bool {
        if self.hand_transition_active() || self.eye_inertia_active() {
            return true;
        }
        self.parts.iter().any(|part| {
            part.meta.visible
                && part.live_opacity > 0.001
                && matches!(part.role, PartRole::EyeStarry | PartRole::PropFloat)
        })
    }

    pub fn reset_layers(&mut self) {
        self.layers.reset();
        self.layer_tree_flip.reset();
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
        self.evaluate_with_tree(params, time_secs, head9axis_enabled, hidden_layers, None, out);
    }

    /// Evaluates one frame of deformation driven by an optional unified [`LayerTree2D`]
    /// (group-inherited visibility, opacity, deformer warp scaling, and bottom-leaf draw chain).
    pub fn evaluate_with_tree(
        &mut self, params: &Live2DParams, time_secs: f32, head9axis_enabled: bool,
        hidden_layers: &[String], layer_tree: Option<&super::layer_tree::LayerTree2D>,
        out: &mut Live2DFrameOutput,
    ) {
        self.evaluate_with_tree_at(params,time_secs,head9axis_enabled,hidden_layers,layer_tree,None,out);
    }

    pub fn evaluate_with_tree_at(
        &mut self,
        params: &Live2DParams,
        time_secs: f32,
        head9axis_enabled: bool,
        hidden_layers: &[String],
        layer_tree: Option<&super::layer_tree::LayerTree2D>,
        animation_time: Option<f32>,
        out: &mut Live2DFrameOutput,
    ) {
        let is_generic = self.shared_skin_cache.rig.evaluation.generic();
        let hybrid_25d = is_generic && self.shared_skin_cache.rig.evaluation.volumetric_25d;
        if is_generic && !hybrid_25d {
            self.evaluate_generic(params, time_secs, hidden_layers, layer_tree, animation_time, out);
            return;
        }
        // In Live2D+Spine hybrid mode, strip body/roll/arm/Physics3 secondary sway from the
        // local 2.5D deformer so SP2D skeleton, IK, and Spine 4.2 physics own them with zero
        // double-motion while keeping full 3D volumetric head turn, curved blinking, gaze,
        // mouth articulation, bust breathing, and bangs dome sculpting.
        let hybrid_local_params;
        let params = if hybrid_25d {
            let mut p = shared_skin::suppress_physics3_sway_params(params);
            for id in [
                "ParamAngleZ",
                "ParamBodyAngleX",
                "ParamBodyAngleY",
                "ParamBodyAngleZ",
                "ParamBodyPosX",
                "ParamBodyPosY",
                "ParamBodyPosZ",
                "ParamArmL",
                "ParamArmR",
                "ParamElbowL",
                "ParamElbowR",
                "ParamWristL",
                "ParamWristR",
                "ParamForearmSwayL",
                "ParamForearmSwayR",
            ] {
                p.set(id, 0.0);
            }
            hybrid_local_params = p;
            &hybrid_local_params
        } else {
            params
        };
        // Sync visibility with hand gesture switching + user hidden layers.
        let gesture_r_f = params.get("ParamHandRGesture").clamp(0.0, 5.0);
        let gesture_l_f = params.get("ParamHandLGesture").clamp(0.0, 5.0);
        if params.reset_layers || self.last_eval_time.is_some_and(|t| time_secs < t || time_secs-t > 0.1) {
            self.reset_layers();
        }
        self.last_eval_dt = match self.last_eval_time {
            Some(prev) if time_secs > prev => (time_secs - prev).clamp(1.0 / 240.0, 0.05),
            _ => 1.0 / 60.0,
        };
        if self.manifest.render.eye_lids.is_some() {
            let dt = self
                .last_eval_time
                .map(|last| time_secs - last)
                .unwrap_or(0.);
            for (motion, id) in self
                .eye_motion
                .iter_mut()
                .zip(["ParamEyeLOpen", "ParamEyeROpen"])
            {
                motion.advance(params.get(id), dt);
            }
        }
        self.last_eval_time = Some(time_secs);
        self.last_hand_drive = [
            (gesture_r_f, params.get("ParamArmR"), params.get("ParamWristR")),
            (gesture_l_f, params.get("ParamArmL"), params.get("ParamWristL")),
        ];
        if params.get("ParamHand3DEnabled") >= 0.5 && params.get("ParamChestHeart") > 0.5 {
            for drive in &mut self.last_hand_drive {
                drive.0 = 5.;
            }
        }
        let tears = params.get("ParamTears").clamp(0., 1.);
        let cheek = params.get("ParamCheek").clamp(0., 1.);
        out.hand3d = [None, None];
        out.arm_shadow = ArmDepthShadow::default();
        let resolved_tree = layer_tree
            .filter(|t| !t.is_empty())
            .map(|t| super::layer_tree::resolve_layer_tree_at(t, Some(params), &mut self.layer_tree_flip, animation_time));
        out.isolated_groups = self.parts.iter().map(|p|resolved_tree.as_ref().and_then(|r|r.for_part(&p.meta.id)).map_or_else(Vec::new,|l|l.isolated_groups.clone())).collect();
        self.last_node_animation.clear();
        self.last_node_animation_z.clear();
        self.last_node_physics_deformer.clear();
        for (idx, part) in self.parts.iter_mut().enumerate() {
            part.meta.opacity = self.manifest.parts[idx].opacity;
            let authored_vis = self.manifest.parts[idx].visible;
            let tear = matches!(part.meta.id.as_str(), "eye_R_tear" | "eye_L_tear");
            let blush = part.role == PartRole::Blush;
            let tree_leaf = resolved_tree
                .as_ref()
                .and_then(|rt| rt.for_part(&part.meta.id));
            self.last_node_animation.push(tree_leaf.map(|l| l.animation.clone()));
            self.last_node_animation_z.push(tree_leaf.map_or(part.meta.z_index, |l|l.effective_z));
            self.last_node_physics_deformer.push(
                tree_leaf.is_some_and(|l| l.physics_owner == super::layer_tree::PhysicsOwnership::Deformer),
            );
            let tree_vis = tree_leaf.is_none_or(|l| l.visible);
            part.meta.visible = (authored_vis || tree_leaf.is_some_and(|l| l.animation_show)
                || (tear && tears > 0.004)
                || (blush && cheek > 0.004))
                && tree_vis
                && !hidden_layers.iter().any(|h| h == &part.meta.id);
            if tear && !authored_vis {
                part.meta.opacity = self.manifest.parts[idx].opacity * tears;
            }
            if blush && !authored_vis {
                part.meta.opacity = self.manifest.parts[idx].opacity * cheek;
            }
            if let Some(leaf) = tree_leaf {
                part.meta.opacity = (part.meta.opacity * leaf.opacity_scale).clamp(0.0, 1.0);
            }
        }
        self.update_hands(params, hidden_layers);
        self.arm_pose.step_and_visibility(params, self.last_eval_dt, hidden_layers, &mut self.parts);

        if let Some(rt) = &resolved_tree {
            for part in &mut self.parts {
                if rt.for_part(&part.meta.id).is_some_and(|l| l.animation_visibility_controlled && !l.visible) {
                    part.meta.visible = false;
                }
            }
        }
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
            if warp_subdivision::update(def, &mut self.deformer_states, di, layer_tree.and_then(|tree|tree.warp_subdivision.get(&def.id).copied()), rot) {
                // Evaluated source shapes were retessellated by the authoring override.
            } else if def.is_cubic_bezier && def.live_dx.len() == 16 {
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

        let body_suppressed_params;
        let eval_params = if self.shared_skin_cache.rig_drives_body {
            body_suppressed_params = shared_skin::torso::suppress_body_angle_params(params);
            &body_suppressed_params
        } else {
            params
        };

        let kin = FrameKinematics::prepare(
            eval_params,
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
            let sp = shared_skin::suppress_physics3_sway_params(eval_params);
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
                (eval_params, &kin)
            };
            let suppress_arm_ffd = hybrid_25d
                || self.arm_pose.is_alt_part(idx)
                || self.shared_skin_cache.part_suppresses_arm_ffd.get(idx).copied().unwrap_or(false);
            let arm_frame = self.shared_skin_cache.part_arm_roots.get(idx).copied().flatten()
                .and_then(|root| self.last_anchor_frames.arms.get(root).copied());
            deform_single_part(
                &mut self.parts[idx],
                part_params,
                &self.manifest,
                &self.anchors,
                part_kin,
                self.eye_motion,
                &self.deformer_states,
                grip_vis,
                suppress_arm_ffd,
                arm_frame,
                self.shared_skin_cache.part_shoulder_attachments.get(idx).copied().flatten(),
                self.shared_skin_cache.part_defer_body_shift.get(idx).copied().unwrap_or(false),
            );
            if let Some(leaf) = resolved_tree
                .as_ref()
                .and_then(|rt| rt.for_part(&self.parts[idx].meta.id))
            {
                let strength = if leaf.head25d_enabled {
                    leaf.warp_strength
                } else {
                    0.0
                };
                if (strength - 1.0).abs() > 1e-3 {
                    let part = &mut self.parts[idx];
                    for (d, &b) in part
                        .deformed_positions
                        .iter_mut()
                        .zip(part.base_positions.iter())
                    {
                        *d = b + (*d - b) * strength;
                    }
                }
                // Legacy-compatible bind-space vertex keys still precede shared skinning.
                for (&vertex, delta) in &leaf.animation.bind_offsets {
                    let offset = vertex as usize * 2;
                    let part = &mut self.parts[idx];
                    if let Some(p) = part.deformed_positions.get_mut(offset..offset + 2) {
                        p[0] += delta[0]; p[1] += delta[1];
                    }
                }
            }
        }

        if kin.contour.is_some() {
            part_deform_head::skin::attach(&mut self.parts);
        }
        if kin.surface.is_some() {
            part_deform_head::hair_root::attach_fringe(&mut self.parts, &self.fringe_indices, &kin);
        }
        let (_, hair_scale) = kin.body_shift.project(kin.live_head_x, kin.live_head_y, 1.0);
        if !self.fringe_indices.is_empty() {
            part_deform_head::hair_shape::preserve_fringe(
                &mut self.parts, &self.fringe_indices, hair_scale,
            );
            part_deform_head::hair_root::attach_side_to_fringe(&mut self.parts, &self.fringe_indices);
        }
        part_deform_head::hair_shape::preserve_side_locks(&mut self.parts, &self.anchors, hair_scale);
        self.deform_hands();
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

        self.layers.update(params.get("ParamAngleX"), &self.parts);
        let last_fringe = self
            .fringe_indices
            .iter()
            .copied()
            .rev()
            .find(|&i| self.parts[i].meta.visible && self.parts[i].live_opacity > 0.02);

        out.draw_items.clear();
        out.mask_sources.clear();
        for (idx, part) in self.parts.iter().enumerate() {
            if !part.meta.visible || part.live_opacity <= 0.004 {
                continue;
            }
            let leaf = resolved_tree.as_ref().and_then(|r|r.for_part(&part.meta.id));
            let invert = leaf.map_or(part.meta.clip_invert, |l|l.clip_invert);
            let mask_only = leaf.map_or(part.meta.mask_only, |l|l.mask_only);
            let clip_by = if let Some(l) = leaf {
                l.clip_by.as_ref().and_then(|id| self.parts.iter().position(|p| &p.meta.id == id))
            } else if part.role == PartRole::MouthTongueOut {
                None
            } else {
                part.clip_by_index
            };
            if let Some(m_idx) = clip_by {
                let m = &self.parts[m_idx];
                if !m.meta.visible || m.live_opacity <= 0.01 {
                    if !invert {
                        continue;
                    }
                }
            }
            let item = Live2DDrawItem {
                part_index: idx,
                index_start: part.index_start,
                index_count: part.index_count,
                wire_index_start: part.wire_index_start,
                wire_index_count: part.wire_index_count,
                clip_by_index: clip_by.filter(|&mi| {
                    self.parts[mi].meta.visible && self.parts[mi].live_opacity > 0.01
                }),
                clip_invert: invert,
                blend: part.meta.blend,
                opacity: part.live_opacity,
                color: resolved_tree.as_ref().and_then(|r|r.for_part(&part.meta.id)).map_or(Default::default(),|l|l.color),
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
            };
            if mask_only {
                out.mask_sources.push(item);
            } else {
                out.draw_items.push(item);
            }
        }

        if let Some(rt) = &resolved_tree {
            out.draw_items.sort_by(|a, b| {
                let ka = rt
                    .for_part(&self.parts[a.part_index].meta.id)
                    .map_or((self.parts[a.part_index].meta.z_index, a.part_index), |l| {
                        (l.effective_z, l.node_id)
                    });
                let kb = rt
                    .for_part(&self.parts[b.part_index].meta.id)
                    .map_or((self.parts[b.part_index].meta.z_index, b.part_index), |l| {
                        (l.effective_z, l.node_id)
                    });
                ka.0.total_cmp(&kb.0).then_with(|| ka.1.cmp(&kb.1))
            });
            let last = out.draw_items.iter().rposition(|item| {
                self.fringe_indices.contains(&item.part_index) && item.opacity > 0.02
            });
            for (i, item) in out.draw_items.iter_mut().enumerate() {
                item.is_fringe_last = last == Some(i);
            }
        } else {
            self.layers.sort(&mut out.draw_items);
            if self.layers.is_dynamic() {
                let last = out.draw_items.iter().rposition(|item| {
                    self.fringe_indices.contains(&item.part_index) && item.opacity > 0.02
                });
                for (i, item) in out.draw_items.iter_mut().enumerate() {
                    item.is_fringe_last = last == Some(i);
                }
            }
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
