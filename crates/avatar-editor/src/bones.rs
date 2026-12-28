use avatar_core::live2d::bones::{BoneBinding, MAX_BONES, WEIGHT_GRID, WEIGHT_POINTS};

/// Typed, validated edits. No scene or UI ownership in the editor crate.
#[derive(Debug, Clone, Copy)]
pub enum BoneEdit {
    Create,
    Remove,
    AddJoint,
    RemoveJoint,
    MoveJoint {
        joint: usize,
        position: [f32; 2],
    },
    Rotate {
        bone: usize,
        radians: f32,
    },
    Weight {
        point: usize,
        bone: usize,
        value: f32,
    },
    AutoWeights,
    Enabled(bool),
    Dynamic(bool),
    Physics {
        stiffness: f32,
        damping: f32,
        wind: f32,
        gravity: f32,
        limit: f32,
    },
}

fn auto_weights(binding: &mut BoneBinding) {
    let n = binding.bone_count();
    for y in 0..WEIGHT_GRID {
        for x in 0..WEIGHT_GRID {
            let p = [
                x as f32 / (WEIGHT_GRID - 1) as f32,
                y as f32 / (WEIGHT_GRID - 1) as f32,
            ];
            let mut best = (f32::INFINITY, 0, 0.0);
            for (i, j) in binding.joints.windows(2).enumerate() {
                let d = [j[1][0] - j[0][0], j[1][1] - j[0][1]];
                let t = (((p[0] - j[0][0]) * d[0] + (p[1] - j[0][1]) * d[1])
                    / (d[0] * d[0] + d[1] * d[1]))
                    .clamp(0.0, 1.0);
                let dist = (p[0] - j[0][0] - t * d[0]).hypot(p[1] - j[0][1] - t * d[1]);
                if dist < best.0 {
                    best = (dist, i, t);
                }
            }
            let (_, i, t) = best;
            let mut w = [0.0; MAX_BONES];
            // Blend between adjacent bones, with an unweighted root row.
            w[i] = t;
            if i > 0 {
                w[i - 1] = 1.0 - t;
            }
            if i == n - 1 && t == 1.0 {
                w[i] = 1.0;
            }
            binding.weights[y * WEIGHT_GRID + x] = w;
        }
    }
}

pub fn edit_binding(
    current: Option<&BoneBinding>,
    edit: BoneEdit,
) -> Result<Option<BoneBinding>, String> {
    if matches!(edit, BoneEdit::Remove) {
        return Ok(None);
    }
    let mut b = if matches!(edit, BoneEdit::Create) {
        if current.is_some() {
            return Err("Layer already bound".into());
        }
        let mut b = BoneBinding {
            joints: vec![[0.5, 0.0], [0.5, 0.33], [0.5, 0.66], [0.5, 1.0]],
            rotations: [0.0; MAX_BONES],
            weights: vec![[0.0; MAX_BONES]; WEIGHT_POINTS],
            enabled: true,
            dynamic: true,
            stiffness: 26.0,
            damping: 4.8,
            wind: 0.45,
            gravity: 9.8,
            limit: 0.85,
        };
        auto_weights(&mut b);
        b
    } else {
        current.cloned().ok_or("Bind the layer first")?
    };
    match edit {
        BoneEdit::Create => {}
        BoneEdit::Remove => unreachable!(),
        BoneEdit::AddJoint => {
            if b.bone_count() >= MAX_BONES {
                return Err("Bone limit reached".into());
            }
            // Split the last segment rather than extending beyond the layer.
            let n = b.joints.len();
            let a = b.joints[n - 2];
            let z = b.joints[n - 1];
            b.joints
                .insert(n - 1, [(a[0] + z[0]) * 0.5, (a[1] + z[1]) * 0.5]);
            b.rotations[n - 1] = 0.0;
            // Preserve existing painted influences; new bone begins unweighted.
        }
        BoneEdit::RemoveJoint => {
            if b.bone_count() <= 1 {
                return Err("At least one bone required".into());
            }
            let i = b.bone_count() - 1;
            b.joints.remove(i);
            b.rotations[i] = 0.0;
            for w in &mut b.weights {
                w[i - 1] += w[i];
                w[i] = 0.0;
            }
        }
        BoneEdit::MoveJoint { joint, position } => {
            *b.joints.get_mut(joint).ok_or("Unknown joint")? = position
        }
        BoneEdit::Rotate { bone, radians } => {
            if bone >= b.bone_count() {
                return Err("Unknown bone".into());
            }
            b.rotations[bone] = radians;
        }
        BoneEdit::Weight { point, bone, value } => {
            if bone >= b.bone_count() || !(0.0..=1.0).contains(&value) {
                return Err("Invalid influence".into());
            }
            let w = b.weights.get_mut(point).ok_or("Unknown weight point")?;
            let others = w.iter().sum::<f32>() - w[bone];
            if others > 1.0 - value {
                let k = (1.0 - value) / others;
                for (i, v) in w.iter_mut().enumerate() {
                    if i != bone {
                        *v *= k;
                    }
                }
            }
            w[bone] = value;
        }
        BoneEdit::AutoWeights => auto_weights(&mut b),
        BoneEdit::Enabled(v) => b.enabled = v,
        BoneEdit::Dynamic(v) => b.dynamic = v,
        BoneEdit::Physics {
            stiffness,
            damping,
            wind,
            gravity,
            limit,
        } => {
            b.stiffness = stiffness;
            b.damping = damping;
            b.wind = wind;
            b.gravity = gravity;
            b.limit = limit;
        }
    }
    if !b.valid() {
        return Err("Invalid bone binding".into());
    }
    Ok(Some(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_edits_and_root_pin() {
        let b = edit_binding(None, BoneEdit::Create).unwrap().unwrap();
        assert_eq!(b.weights_at([0.5, 0.0]), [0.0; MAX_BONES]);
        let b = edit_binding(
            Some(&b),
            BoneEdit::Weight {
                point: 24,
                bone: 0,
                value: 0.8,
            },
        )
        .unwrap()
        .unwrap();
        assert!(b.weights[24].iter().sum::<f32>() <= 1.00001);
        assert!(
            edit_binding(
                Some(&b),
                BoneEdit::Weight {
                    point: 24,
                    bone: 0,
                    value: f32::NAN
                }
            )
            .is_err()
        );
        assert!(
            edit_binding(
                Some(&b),
                BoneEdit::MoveJoint {
                    joint: 0,
                    position: b.joints[1]
                }
            )
            .is_err()
        );
    }
}
