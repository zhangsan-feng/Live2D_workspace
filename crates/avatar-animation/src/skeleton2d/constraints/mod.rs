//! Ordered, anatomy-independent SP2D constraint schedule ported from `zipzi-eval`.
//! Supports analytical 1/2-bone IK, Transform, Cubic Bezier Path, Aim, CopyLocal,
//! and Spine 4.2/4.3 world-space Physics constraints in exact authored list order.
mod ik;
mod path;
mod transform;

use avatar_core::live2d::{params::Live2DParams, skeleton2d::*};
use avatar_physics::skeleton2d::ZipziPhysicsRuntime;

pub(super) struct LocalPose {
    pub(super) angles: Vec<f32>,
    pub(super) translations: Vec<Point>,
    pub(super) scales: Vec<Point>,
    pub(super) shears: Vec<Point>,
}

impl LocalPose {
    fn read(rig: &SkeletonRig, pose: &[BoneTransform]) -> Self {
        let n = rig.bones.len();
        let mut result = Self {
            angles: Vec::with_capacity(n),
            translations: Vec::with_capacity(n),
            scales: Vec::with_capacity(n),
            shears: Vec::with_capacity(n),
        };
        for (i, bone) in rig.bones.iter().enumerate() {
            let parent = bone.parent.map(|p| pose[p]);
            let (ang, tr, sc, sh) =
                recover_local_channels(bone.head, pose[i].rest_axis, bone.inherit, pose[i], parent);
            result.angles.push(ang);
            result.translations.push(tr);
            result.scales.push(sc);
            result.shears.push(sh);
        }
        result
    }

    pub(super) fn recover_bone(&mut self, rig: &SkeletonRig, pose: &[BoneTransform], bone: usize) {
        let b = &rig.bones[bone];
        let parent = b.parent.map(|p| pose[p]);
        let (ang, tr, sc, sh) =
            recover_local_channels(b.head, pose[bone].rest_axis, b.inherit, pose[bone], parent);
        self.angles[bone] = b.clamp(ang);
        self.translations[bone] = tr;
        self.scales[bone] = sc;
        self.shears[bone] = sh;
    }

    pub(super) fn publish(&self, rig: &SkeletonRig, pose: &mut SkeletonPose) {
        forward_full(
            rig,
            &self.angles,
            &self.translations,
            &self.scales,
            &self.shears,
            pose,
        );
    }

    pub(super) fn turn_toward(
        &mut self,
        rig: &SkeletonRig,
        pose: &mut SkeletonPose,
        bone: usize,
        from: Point,
        to: Point,
        mix: f32,
    ) {
        let parent = rig.bones[bone].parent.map(|p| pose[p]);
        let from = parent.map_or(from, |p| p.inverse_vector(from));
        let to = parent.map_or(to, |p| p.inverse_vector(to));
        if length(from) <= 1e-4 || length(to) <= 1e-4 {
            return;
        }
        self.angles[bone] =
            rig.bones[bone].clamp(self.angles[bone] + angle_between(from, to) * mix);
        self.publish(rig, pose);
    }
}

fn target_point(target: &ConstraintTarget, pose: &[BoneTransform]) -> Point {
    match *target {
        ConstraintTarget::Point { position } => position,
        ConstraintTarget::Bone { bone, offset } => {
            add(pose[bone].head, pose[bone].transform_vector(offset))
        }
    }
}

/// Evaluates all constraints belonging to `stage` in list order (stateless spatial stage).
pub fn solve_stage(
    rig: &SkeletonRig,
    params: &Live2DParams,
    animation: &RigAnimationInputs,
    stage: ConstraintStage,
    pose: &mut SkeletonPose,
) {
    solve_stage_with_physics(rig, params, animation, stage, pose, None, false);
}

/// Evaluates all constraints belonging to `stage` in list order, stepping inline
/// Spine 4.2/4.3 `ConstraintKind::Physics` constraints when `physics` is provided.
pub fn solve_stage_with_physics(
    rig: &SkeletonRig,
    params: &Live2DParams,
    animation: &RigAnimationInputs,
    stage: ConstraintStage,
    pose: &mut SkeletonPose,
    mut physics: Option<&mut ZipziPhysicsRuntime>,
    physics_enabled: bool,
) {
    if !rig.evaluation.generic() || pose.len() != rig.bones.len() {
        return;
    }
    let mut local = LocalPose::read(rig, pose);
    if stage == ConstraintStage::BeforePhysics {
        for target in &rig.ik {
            let goal = target.target;
            let chain = target.chain_len;
            if chain == 1 {
                ik::ik_one(
                    &mut local,
                    rig,
                    pose,
                    target.effector,
                    goal,
                    1.0,
                    false,
                    false,
                    ScaleYMode::None,
                );
            } else if chain == 2
                && let Some(upper) = rig.bones[target.effector].parent
            {
                ik::ik_two(
                    &mut local,
                    rig,
                    pose,
                    upper,
                    target.effector,
                    goal,
                    1.0,
                    true,
                    0.0,
                    false,
                    ScaleYMode::None,
                );
            } else {
                ik::ik_ccd(&mut local, rig, pose, target.effector, goal, chain, 1.0);
            }
        }
    }

    let gravity_norm = {
        let g = rig.evaluation.gravity_direction;
        mul(g, 1.0 / length(g).max(1e-5))
    };

    for constraint in rig
        .evaluation
        .constraints
        .iter()
        .filter(|c| c.stage == stage)
    {
        let mix = constraint.weight(params, animation);
        if mix <= 1e-6 {
            if matches!(constraint.operation, ConstraintKind::Physics(_))
                && let Some(rt) = physics.as_deref_mut()
            {
                rt.skip(&constraint.id);
            }
            continue;
        }
        match &constraint.operation {
            ConstraintKind::Aim { bone, target } => {
                let p = pose[*bone];
                let goal = target_point(target, pose);
                local.turn_toward(
                    rig,
                    pose,
                    *bone,
                    sub(p.tail, p.head),
                    sub(goal, p.head),
                    mix,
                );
            }
            ConstraintKind::Ik {
                effector,
                target,
                chain,
                bend_positive,
                softness,
                stretch,
                compress,
                scale_y,
            } => {
                let goal = target_point(target, pose);
                if *chain == 1 {
                    ik::ik_one(
                        &mut local, rig, pose, *effector, goal, mix, *stretch, *compress, *scale_y,
                    );
                } else if *chain == 2
                    && let Some(upper) = rig.bones[*effector].parent
                {
                    ik::ik_two(
                        &mut local,
                        rig,
                        pose,
                        upper,
                        *effector,
                        goal,
                        mix,
                        *bend_positive,
                        *softness,
                        *stretch,
                        *scale_y,
                    );
                } else {
                    ik::ik_ccd(&mut local, rig, pose, *effector, goal, *chain, mix);
                }
            }
            ConstraintKind::CopyLocal {
                bone,
                source,
                rotation,
                translation,
                scale,
            } => {
                let (b, s) = (*bone, *source);
                if *rotation {
                    let difference = local.angles[s] - local.angles[b];
                    local.angles[b] =
                        rig.bones[b].clamp(local.angles[b] + wrap_rad(difference) * mix);
                }
                if *translation {
                    local.translations[b] = add(
                        local.translations[b],
                        mul(sub(local.translations[s], local.translations[b]), mix),
                    );
                }
                if *scale {
                    local.scales[b] = add(
                        local.scales[b],
                        mul(sub(local.scales[s], local.scales[b]), mix),
                    );
                }
                local.publish(rig, pose);
            }
            ConstraintKind::Transform {
                bones,
                target,
                local_source,
                local_target,
                additive,
                clamp,
                offsets,
                mappings,
            } => {
                transform::apply_transform(
                    &mut local,
                    rig,
                    pose,
                    bones,
                    *target,
                    *local_source,
                    *local_target,
                    *additive,
                    *clamp,
                    offsets,
                    mappings,
                    mix,
                );
            }
            ConstraintKind::Path {
                bones,
                anchor_bone,
                points,
                closed,
                constant_speed,
                position_percent,
                position,
                spacing_mode,
                spacing,
                rotation_mode,
                offset_deg,
                mix_rotate,
                mix_x,
                mix_y,
                position_param,
                position_scale,
            } => {
                let live_pos = position_param.as_ref().map_or(*position, |pid| {
                    *position + rig.evaluation.driver_value(pid, params) * *position_scale
                });
                path::apply_path(
                    &mut local,
                    rig,
                    pose,
                    bones,
                    *anchor_bone,
                    points,
                    *closed,
                    *constant_speed,
                    *position_percent,
                    live_pos,
                    *spacing_mode,
                    *spacing,
                    *rotation_mode,
                    *offset_deg,
                    *mix_rotate,
                    *mix_x,
                    *mix_y,
                    mix,
                );
            }
            ConstraintKind::Physics(cfg) => {
                if !physics_enabled {
                    continue;
                }
                let Some(rt) = physics.as_deref_mut() else {
                    continue;
                };
                let b = cfg.bone;
                let rest_vec = sub(rig.bones[b].tail, rig.bones[b].head);
                let limits = [rig.bones[b].min_angle, rig.bones[b].max_angle];
                let live_wind = rig
                    .evaluation
                    .effective_wind(rt.time() as f32, cfg.wind_phase);
                rt.step_constraint(
                    &constraint.id,
                    &mut pose[b],
                    rest_vec,
                    limits,
                    cfg,
                    mix,
                    live_wind,
                    gravity_norm,
                );
                local.recover_bone(rig, pose, b);
                local.publish(rig, pose);
            }
        }
    }
}
