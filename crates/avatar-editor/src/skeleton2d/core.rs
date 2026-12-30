//! Validated shared-tree authoring commands; expensive brush work runs on a caller's worker.
use avatar_core::live2d::skeleton2d::*;

#[derive(Debug, Clone)]
pub enum SkeletonEdit {
    AddBone {
        parent: Option<usize>,
        head: Point,
        tail: Point,
    },
    CreateLayerBone {
        parent: Option<usize>,
        layer: String,
        name: String,
        bounds: [f32; 4],
        dynamic: bool,
    },
    RemoveLeaf(usize),
    Reparent {
        bone: usize,
        parent: Option<usize>,
    },
    Rename {
        bone: usize,
        name: String,
    },
    Endpoints {
        bone: usize,
        head: Point,
        tail: Point,
    },
    Rotate {
        bone: usize,
        angle: f32,
    },
    Limits {
        bone: usize,
        min: f32,
        max: f32,
    },
    Dynamics {
        bone: usize,
        enabled: bool,
        radius: f32,
    },
    SetAnchor {
        bone: usize,
        anchor: BoneAnchor,
    },
    SetSpring {
        bone: usize,
        spring: BoneSpringParams,
    },
    SetDriver {
        bone: usize,
        driver: Option<BoneParamDriver>,
    },
    SetSuppressPhysics3(bool),
    Bind {
        layer: String,
        bone: usize,
    },
    Unbind {
        layer: String,
    },
    AutoWeight {
        layer: String,
        bounds: [f32; 4],
        bones: Vec<usize>,
    },
    BatchBind {
        layers: Vec<(String, [f32; 4])>,
        bone: usize,
        auto_weight: bool,
        include_descendants: bool,
    },
    BatchUnbind {
        layers: Vec<String>,
    },
    ReplaceRig(SkeletonRig),
    Paint {
        layer: String,
        bone: usize,
        stroke: Vec<Point>,
        radius: f32,
        strength: f32,
    },
    SetIk(IkTarget),
    RemoveIk(usize),
    AddCollider(CircleCollider),
    SetCollider {
        index: usize,
        collider: CircleCollider,
    },
    RemoveCollider(usize),
}

impl SkeletonEdit {
    pub fn layer(&self) -> Option<&str> {
        match self {
            Self::CreateLayerBone { layer, .. }
            | Self::Bind { layer, .. }
            | Self::Unbind { layer }
            | Self::AutoWeight { layer, .. }
            | Self::Paint { layer, .. } => Some(layer),
            _ => None,
        }
    }

    /// Returns all layer IDs referenced by this command for pipeline validation.
    pub fn referenced_layers(&self) -> Vec<&str> {
        match self {
            Self::CreateLayerBone { layer, .. }
            | Self::Bind { layer, .. }
            | Self::Unbind { layer }
            | Self::AutoWeight { layer, .. }
            | Self::Paint { layer, .. } => vec![layer.as_str()],
            Self::BatchBind { layers, .. } => layers.iter().map(|(id, _)| id.as_str()).collect(),
            Self::BatchUnbind { layers } => layers.iter().map(|id| id.as_str()).collect(),
            Self::ReplaceRig(rig) => rig.layers.keys().map(|id| id.as_str()).collect(),
            _ => Vec::new(),
        }
    }
}

fn bone_mut(rig: &mut SkeletonRig, id: usize) -> Result<&mut TreeBone, String> {
    rig.bones.get_mut(id).ok_or_else(|| "Unknown bone".into())
}

/// Applies exactly one edit. The caller owns an unpublished working copy.
pub fn edit_skeleton(rig: &mut SkeletonRig, edit: SkeletonEdit) -> Result<(), String> {
    use SkeletonEdit::*;
    match edit {
        AddBone { parent, head, tail } => {
            let i = rig.bones.len();
            if i >= MAX_TREE_BONES {
                return Err("Skeleton bone limit reached".into());
            }
            rig.bones
                .push(TreeBone::new(format!("Bone {}", i + 1), parent, head, tail));
        }
        CreateLayerBone {
            parent,
            layer,
            name,
            bounds,
            dynamic,
        } => {
            let i = rig.bones.len();
            if i >= MAX_TREE_BONES {
                return Err("Skeleton bone limit reached".into());
            }
            if let Some(p) = parent
                && p >= rig.bones.len()
            {
                return Err("Unknown parent bone".into());
            }
            let [x, y, w, h] = bounds;
            if ![x, y, w, h].iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
                return Err("Invalid layer bounds".into());
            }
            let head = [x + w * 0.5, y + h * 0.12];
            let tail = [x + w * 0.5, (y + h * 0.90).max(head[1] + 12.0)];
            let label = if name.trim().is_empty() {
                format!("Bone {}", i + 1)
            } else {
                name.trim().chars().take(48).collect()
            };
            let mut bone = TreeBone::new(label, parent, head, tail);
            bone.dynamic = dynamic;
            if dynamic {
                bone.spring = BoneSpringParams::cloth(0.45, 5.0);
                bone.min_angle = -0.45;
                bone.max_angle = 0.45;
            }
            bone.radius = (w.min(h) * 0.12).clamp(4.0, 32.0);
            rig.bones.push(bone);
            let skin = auto_skin_for_bones(rig, bounds, &[i]);
            rig.layers.insert(layer, skin);
        }
        RemoveLeaf(id) => {
            if id >= rig.bones.len() || rig.bones.iter().any(|b| b.parent == Some(id)) {
                return Err("Only leaf bones can be removed".into());
            }
            rig.bones.remove(id);
            for b in &mut rig.bones {
                if let Some(p) = &mut b.parent {
                    if *p > id {
                        *p -= 1;
                    }
                }
            }
            for layer in rig.layers.values_mut() {
                for point in &mut layer.points {
                    for w in point {
                        if w.bone == id {
                            *w = Influence::default();
                        } else if w.bone > id {
                            w.bone -= 1;
                        }
                    }
                }
            }
            rig.ik.retain(|t| t.effector != id);
            for t in &mut rig.ik {
                if t.effector > id {
                    t.effector -= 1;
                }
            }
            rig.colliders.retain(|c| c.bone != Some(id));
            for c in &mut rig.colliders {
                if let Some(p) = &mut c.bone {
                    if *p > id {
                        *p -= 1;
                    }
                }
            }
            if rig.bones.is_empty() {
                rig.layers.clear();
            }
        }
        Reparent { bone, parent } => bone_mut(rig, bone)?.parent = parent,
        Rename { bone, name } => bone_mut(rig, bone)?.name = name,
        Endpoints { bone, head, tail } => {
            let b = bone_mut(rig, bone)?;
            let old_tail = b.tail;
            b.head = head;
            b.tail = tail;
            // Preserve connected joints; disconnected children keep their own offset.
            for child in rig.bones.iter_mut().filter(|b| b.parent == Some(bone)) {
                if length(sub(child.head, old_tail)) < 0.01 {
                    child.head = tail;
                }
            }
        }
        Rotate { bone, angle } => bone_mut(rig, bone)?.rotation = angle,
        Limits { bone, min, max } => {
            if !min.is_finite() || !max.is_finite() || min > max {
                return Err("Invalid joint limits".into());
            }
            let b = bone_mut(rig, bone)?;
            b.min_angle = min;
            b.max_angle = max;
            b.rotation = b.clamp(b.rotation);
        }
        Dynamics {
            bone,
            enabled,
            radius,
        } => {
            let b = bone_mut(rig, bone)?;
            b.dynamic = enabled;
            b.radius = radius;
        }
        SetAnchor { bone, anchor } => {
            bone_mut(rig, bone)?.anchor = anchor;
        }
        SetSpring { bone, spring } => {
            if !spring.valid() {
                return Err("Invalid spring parameters".into());
            }
            bone_mut(rig, bone)?.spring = spring;
        }
        SetDriver { bone, driver } => {
            if let Some(ref d) = driver
                && !d.valid()
            {
                return Err("Invalid parameter driver".into());
            }
            bone_mut(rig, bone)?.driver = driver;
        }
        SetSuppressPhysics3(enabled) => {
            rig.suppress_overlapping_physics3 = enabled;
        }
        Bind { layer, bone } => {
            if bone >= rig.bones.len() {
                return Err("Unknown bone".into());
            }
            rig.layers
                .entry(layer)
                .or_insert_with(|| LayerSkin::rigid(bone));
        }
        Unbind { layer } => {
            rig.layers.remove(&layer);
        }
        AutoWeight {
            layer,
            bounds,
            bones,
        } => {
            if rig.bones.is_empty() {
                return Err("No bones in skeleton".into());
            }
            if bones.iter().any(|&id| id >= rig.bones.len()) {
                return Err("Unknown bone".into());
            }
            let skin = auto_skin_for_bones(rig, bounds, &bones);
            rig.layers.insert(layer, skin);
        }
        BatchBind {
            layers,
            bone,
            auto_weight,
            include_descendants,
        } => {
            if bone >= rig.bones.len() {
                return Err("Unknown bone".into());
            }
            if layers.is_empty() || layers.len() > 2048 {
                return Err("Invalid batch layer list".into());
            }
            let branch = if auto_weight {
                if include_descendants {
                    subtree_bones(rig, bone)
                } else {
                    vec![bone]
                }
            } else {
                Vec::new()
            };
            for (layer, bounds) in layers {
                let skin = if auto_weight {
                    auto_skin_for_bones(rig, bounds, &branch)
                } else {
                    LayerSkin::rigid(bone)
                };
                rig.layers.insert(layer, skin);
            }
        }
        BatchUnbind { layers } => {
            if layers.len() > 2048 {
                return Err("Invalid batch layer list".into());
            }
            for layer in layers {
                rig.layers.remove(&layer);
            }
        }
        ReplaceRig(next) => {
            if !next.valid() {
                return Err("Invalid replacement skeleton".into());
            }
            *rig = next;
        }
        Paint {
            layer,
            bone,
            stroke,
            radius,
            strength,
        } => {
            if bone >= rig.bones.len()
                || stroke.is_empty()
                || stroke.len() > MAX_STROKE_POINTS
                || !stroke.iter().flatten().all(|p| (0.0..=1.0).contains(p))
                || !(0.01..=1.0).contains(&radius)
                || !(-1.0..=1.0).contains(&strength)
            {
                return Err("Invalid brush stroke".into());
            }
            let skin = rig
                .layers
                .get_mut(&layer)
                .ok_or("Bind layer before painting")?;
            paint(skin, bone, &stroke, radius, strength);
        }
        SetIk(target) => {
            if let Some(t) = rig.ik.iter_mut().find(|t| t.effector == target.effector) {
                *t = target;
            } else {
                rig.ik.push(target);
            }
        }
        RemoveIk(id) => rig.ik.retain(|t| t.effector != id),
        AddCollider(c) => rig.colliders.push(c),
        SetCollider { index, collider } => {
            *rig.colliders.get_mut(index).ok_or("Unknown collider")? = collider
        }
        RemoveCollider(i) => {
            if i >= rig.colliders.len() {
                return Err("Unknown collider".into());
            }
            rig.colliders.remove(i);
        }
    }
    if !rig.valid() {
        return Err("Invalid skeleton edit (limits, topology or weights)".into());
    }
    Ok(())
}

fn paint(skin: &mut LayerSkin, bone: usize, stroke: &[Point], radius: f32, strength: f32) {
    for (i, point) in skin.points.iter_mut().enumerate() {
        let p = [
            (i % PAINT_GRID) as f32 / (PAINT_GRID - 1) as f32,
            (i / PAINT_GRID) as f32 / (PAINT_GRID - 1) as f32,
        ];
        let mut distance = length(sub(p, stroke[0]));
        for seg in stroke.windows(2) {
            distance = distance.min(length(sub(p, closest_on_segment(p, seg[0], seg[1]))));
        }
        let t = (1.0 - distance / radius).clamp(0.0, 1.0);
        if t > 0.0 {
            paint_point(point, bone, strength * t * t * (3.0 - 2.0 * t));
        }
    }
}

fn paint_point(point: &mut WeightPoint, bone: usize, delta: f32) {
    let old = point.iter().position(|w| w.bone == bone && w.weight > 0.0);
    let amount = (old.map_or(0.0, |i| point[i].weight) + delta).clamp(0.0, 1.0);
    if amount == 0.0 {
        if let Some(i) = old {
            point[i] = Influence::default();
        }
        return;
    }
    let i = old.unwrap_or_else(|| {
        point
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.weight.total_cmp(&b.1.weight))
            .unwrap()
            .0
    });
    let other: f32 = point
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(_, w)| w.weight)
        .sum();
    if other > 1.0 - amount {
        let scale = (1.0 - amount) / other;
        for (j, w) in point.iter_mut().enumerate() {
            if j != i {
                w.weight *= scale;
            }
        }
    }
    point[i] = Influence {
        bone,
        weight: amount,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn brush_stroke_normalizes_and_preserves_other_layers() {
        let mut r = SkeletonRig::default();
        for parent in [None, Some(0)] {
            edit_skeleton(
                &mut r,
                SkeletonEdit::AddBone {
                    parent,
                    head: [0., 0.],
                    tail: [0., 10.],
                },
            )
            .unwrap();
        }
        for layer in ["a", "b"] {
            edit_skeleton(
                &mut r,
                SkeletonEdit::Bind {
                    layer: layer.into(),
                    bone: 0,
                },
            )
            .unwrap();
        }
        let old = r.layers["b"].clone();
        edit_skeleton(
            &mut r,
            SkeletonEdit::Paint {
                layer: "a".into(),
                bone: 1,
                stroke: vec![[0.5, 0.], [0.5, 1.]],
                radius: 0.2,
                strength: 0.8,
            },
        )
        .unwrap();
        assert!(r.layers["a"].weight(8, 1) > 0.0);
        assert_eq!(r.layers["b"], old);
        assert!(r.valid());
        edit_skeleton(&mut r, SkeletonEdit::RemoveLeaf(1)).unwrap();
        assert!(r.valid());
    }

    #[test]
    fn batch_bind_and_auto_weight_produce_valid_skins() {
        let mut r = SkeletonRig::default();
        edit_skeleton(
            &mut r,
            SkeletonEdit::AddBone {
                parent: None,
                head: [50., 0.],
                tail: [50., 100.],
            },
        )
        .unwrap();
        edit_skeleton(
            &mut r,
            SkeletonEdit::AddBone {
                parent: Some(0),
                head: [50., 100.],
                tail: [50., 200.],
            },
        )
        .unwrap();
        edit_skeleton(
            &mut r,
            SkeletonEdit::BatchBind {
                layers: vec![
                    ("hair_1".into(), [20., 0., 60., 200.]),
                    ("hair_2".into(), [20., 50., 60., 150.]),
                ],
                bone: 0,
                auto_weight: true,
                include_descendants: true,
            },
        )
        .unwrap();
        assert_eq!(r.layers.len(), 2);
        assert!(r.layers["hair_1"].weight(PAINT_GRID * PAINT_GRID - 8, 1) > 0.7);
        assert!(r.valid());

        edit_skeleton(
            &mut r,
            SkeletonEdit::AutoWeight {
                layer: "hair_2".into(),
                bounds: [20., 50., 60., 150.],
                bones: vec![0, 1],
            },
        )
        .unwrap();
        assert!(r.valid());

        edit_skeleton(
            &mut r,
            SkeletonEdit::BatchUnbind {
                layers: vec!["hair_1".into(), "hair_2".into()],
            },
        )
        .unwrap();
        assert!(r.layers.is_empty());

        edit_skeleton(
            &mut r,
            SkeletonEdit::SetAnchor {
                bone: 0,
                anchor: BoneAnchor::Head,
            },
        )
        .unwrap();
        assert_eq!(r.effective_anchor(1), BoneAnchor::Head);
        edit_skeleton(&mut r, SkeletonEdit::SetSuppressPhysics3(false)).unwrap();
        assert!(!r.suppress_overlapping_physics3);
        assert!(
            edit_skeleton(
                &mut r,
                SkeletonEdit::SetSpring {
                    bone: 0,
                    spring: BoneSpringParams {
                        stiffness: -5.0,
                        ..Default::default()
                    },
                },
            )
            .is_err()
        );
    }
}
