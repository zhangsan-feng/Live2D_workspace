//! Lossless importer converting legacy flat `RigManifest` + `SkeletonRig` assets into a
//! nested B+-tree-inspired [`LayerTree2D`] with automatic slice folding and capability hoisting.
use std::collections::HashMap;

use super::core::*;
use crate::live2d::{
    manifest::{PartMeta, RigManifest},
    roles::{PartRole, resolve_role},
    skeleton2d::SkeletonRig,
};

/// Strips trailing numeric slice suffix (e.g. `back_hair_12` -> `back_hair`, `leg_L_3` -> `leg_L`).
fn part_base_stem(id: &str) -> &str {
    if let Some((prefix, tail)) = id.rsplit_once('_')
        && !prefix.is_empty()
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        return prefix;
    }
    id
}

fn top_category(part: &PartMeta, role: PartRole) -> (&'static str, &'static str) {
    use PartRole::*;
    if part.group == "hair"
        || matches!(
            role,
            HairBangs | HairSide | HairBackStrand | BackHairWarp | Twintail | Ahoge
        )
    {
        return ("cat:hair", "头发");
    }
    if part.group == "face"
        || part.group == "head"
        || matches!(
            role,
            FaceBase
                | FaceExtra
                | Blush
                | Nose
                | Ear
                | Brow
                | EyeSclera
                | EyeIris
                | EyePupil
                | EyeHighlightMain
                | EyeHighlightSub
                | EyeStarry
                | EyeLashesUpper
                | EyeLashesLower
                | EyeCrease
                | EyeClosed
                | EyeGeneric
                | MouthClosed
                | MouthPout
                | MouthCavity
                | MouthTeeth
                | MouthTongue
                | MouthTongueOut
                | MouthGeneric
                | FallbackHead
        )
    {
        return ("cat:head", "头部与五官");
    }
    if matches!(
        role,
        ArmLimb | PropHand | LowerBody | BodyInner | BodyGeneric | NeckShadow | FallbackBody
    ) {
        return ("cat:body", "身体与四肢");
    }
    if matches!(
        role,
        JacketTorso
            | SkirtPleated
            | ClothSway
            | WaistRibbon
            | Ribbon
            | Strap
            | HipPouch
            | ChestAccessory
    ) {
        return ("cat:cloth", "服装与裙摆");
    }
    ("cat:accessory", "饰品与特效")
}

fn sub_category(part: &PartMeta, role: PartRole, side: i8) -> (&'static str, &'static str) {
    use PartRole::*;
    match role {
        EyeSclera | EyeIris | EyePupil | EyeHighlightMain | EyeHighlightSub | EyeStarry
        | EyeLashesUpper | EyeLashesLower | EyeCrease | EyeClosed | EyeGeneric => {
            if side > 0 {
                ("sub:eye_l", "左眼")
            } else if side < 0 {
                ("sub:eye_r", "右眼")
            } else {
                ("sub:eye", "眼部")
            }
        }
        Brow => ("sub:brow", "眉毛"),
        MouthClosed | MouthPout | MouthCavity | MouthTeeth | MouthTongue | MouthTongueOut
        | MouthGeneric => ("sub:mouth", "嘴部"),
        FaceBase | FaceExtra | Blush | Nose | Ear | FallbackHead => ("sub:face", "脸部与耳"),
        HairBangs | Ahoge => ("sub:hair_front", "前发与刘海"),
        HairSide => {
            if side > 0 {
                ("sub:hair_side_l", "左鬓发")
            } else if side < 0 {
                ("sub:hair_side_r", "右鬓发")
            } else {
                ("sub:hair_side", "侧发")
            }
        }
        BackHairWarp | HairBackStrand | Twintail => ("sub:hair_back", "后发与马尾"),
        ArmLimb | PropHand => {
            if side > 0 {
                ("sub:arm_l", "左臂与手")
            } else if side < 0 {
                ("sub:arm_r", "右臂与手")
            } else {
                ("sub:arm", "手臂")
            }
        }
        LowerBody => {
            if side > 0 {
                ("sub:leg_l", "左腿与鞋")
            } else if side < 0 {
                ("sub:leg_r", "右腿与鞋")
            } else {
                ("sub:leg", "下肢")
            }
        }
        BodyInner | BodyGeneric | NeckShadow | FallbackBody => ("sub:torso", "躯干与颈"),
        SkirtPleated | ClothSway => ("sub:skirt", "裙摆与布料"),
        JacketTorso | ChestAccessory | Strap => ("sub:upper_cloth", "上装与胸饰"),
        WaistRibbon | Ribbon | HipPouch => ("sub:ribbon", "腰带与飘带"),
        CatEar | HeadFin | MaidHeaddress | Butterfly | Glasses | Pendant | PropHead => {
            ("sub:head_acc", "头饰与耳坠")
        }
        _ => {
            let _ = part;
            ("sub:misc", "其他部件")
        }
    }
}

/// Converts a legacy [`RigManifest`] + [`SkeletonRig`] into a unified nested [`LayerTree2D`].
/// Preserves exact original `z_index` draw order in `draw_order` (bottom leaf chain) while
/// organizing hundreds of parts into clean, collapsible semantic and slice folders.
pub fn import_from_manifest(manifest: &RigManifest, skeleton: &SkeletonRig) -> LayerTree2D {
    let root_label = if manifest.display_name.is_empty() {
        "角色根节点".to_owned()
    } else {
        manifest.display_name.clone()
    };
    let mut tree = LayerTree2D::new(root_label);

    // Pre-index deformers and blends per part_id.
    let mut part_deformers: HashMap<&str, Vec<String>> = HashMap::new();
    if let Some(h9) = &manifest.head9axis {
        for def in &h9.deformers {
            tree.deformer_catalog.push(def.id.clone());
            tree.warp_info.insert(def.id.clone(),super::warp_info::WarpInfo::new(def));
            tree.deformer_parameters.insert(def.id.clone(),def.keyforms.axes.clone());
            for (i,id) in def.keyforms.axes.iter().enumerate(){
                if let Some(keys)=def.keyforms.keys.get(i) {
                    tree.deformer_parameter_keys.entry(def.id.clone()).or_default().insert(id.clone(),keys.clone());
                    register_parameter(&mut tree,id,keys,def.keyforms.defaults.get(i).copied().unwrap_or(0.0));
                }
            }
            for pid in &def.parts {
                part_deformers
                    .entry(pid.as_str())
                    .or_default()
                    .push(def.id.clone());
            }
        }
    }
    for blend in &manifest.blends {
        tree.deformer_catalog.push(format!("blend:{}", blend.id));
        tree.deformer_parameters.insert(format!("blend:{}",blend.id),vec![blend.param.clone()]);
        tree.deformer_parameter_keys.entry(format!("blend:{}",blend.id)).or_default().insert(blend.param.clone(),blend.keys.clone());
        register_parameter(&mut tree,&blend.param,&blend.keys,0.0);
        for target in &blend.parts {
            part_deformers
                .entry(target.part.as_str())
                .or_default()
                .push(format!("blend:{}", blend.id));
        }
    }

    // Count how many parts share each base stem so multi-slice parts (e.g. `back_hair_1..13`)
    // fold into dedicated collapsible slice sub-folders.
    let mut stem_counts: HashMap<(&str, &str), usize> = HashMap::new();
    let resolved_roles: Vec<_> = manifest
        .parts
        .iter()
        .map(|p| {
            let res = resolve_role(
                &p.id,
                &p.group,
                p.role.as_deref(),
                p.side.as_deref(),
                p.role_as.as_deref(),
            );
            let (sub_key, _) = sub_category(p, res.role, res.side);
            let stem = part_base_stem(&p.id);
            *stem_counts.entry((sub_key, stem)).or_insert(0) += 1;
            res
        })
        .collect();

    let mut group_ids: HashMap<String, NodeId> = HashMap::new();
    let mut ensure_group =
        |tree: &mut LayerTree2D, parent: NodeId, key: String, name: String| -> NodeId {
            if let Some(&existing) = group_ids.get(&key) {
                return existing;
            }
            let id = tree
                .add_group(parent, key.clone(), name)
                .unwrap_or(tree.root);
            group_ids.insert(key, id);
            id
        };

    let root_id = tree.root;
    for (part, res) in manifest.parts.iter().zip(resolved_roles.iter()) {
        let (cat_key, cat_name) = top_category(part, res.role);
        let cat_id = ensure_group(&mut tree, root_id, cat_key.to_owned(), cat_name.to_owned());
        let (sub_key, sub_name) = sub_category(part, res.role, res.side);
        let sub_id = ensure_group(
            &mut tree,
            cat_id,
            format!("{cat_key}/{sub_key}"),
            sub_name.to_owned(),
        );

        let stem = part_base_stem(&part.id);
        let parent_id = if stem_counts.get(&(sub_key, stem)).copied().unwrap_or(0) >= 2 {
            let slice_label = if !part.name_zh.is_empty() && part.name_zh != part.id {
                part.name_zh
                    .trim_end_matches(|c: char| c.is_ascii_digit() || c == '_' || c == ' ')
                    .to_owned()
            } else {
                stem.to_owned()
            };
            let label = if slice_label.is_empty() {
                stem.to_owned()
            } else {
                slice_label
            };
            ensure_group(
                &mut tree,
                sub_id,
                format!("{cat_key}/{sub_key}/slice:{stem}"),
                label,
            )
        } else {
            sub_id
        };

        let display_name = if !part.name_zh.is_empty() {
            part.name_zh.clone()
        } else {
            part.id.clone()
        };
        let Some(leaf_id) = tree.add_leaf(
            parent_id,
            format!("leaf:{}", part.id),
            display_name,
            part.id.clone(),
            [part.bounds.x, part.bounds.y, part.bounds.w, part.bounds.h],
            part.pivot,
            format!("{:?}", res.role),
            part.clip_by.clone(),
            part.clip_invert,
            part.mask_only,
            part.visible,
            1.0, // Runtime opacity multiplier starts at 1.0 (authored opacity remains on PartMeta).
            part.z_index,
        ) else {
            continue;
        };

        let (_, _, geometry) = crate::live2d::deformer::setup_mesh::build_setup_mesh(
            manifest, part, crate::live2d::deformer::setup_mesh::is_grip_target(manifest, &part.id),
        );
        let vertex_count = geometry.uvs.len() / 2;
        let defs = part_deformers.remove(part.id.as_str()).unwrap_or_default();
        let skel_cap = skeleton
            .layers
            .get(&part.id)
            .map(|skin| SkeletonCapability {
                mode: SkeletonBindingMode::Override,
                bones: super::skeleton_sync::binding_bones(skin),
                skin: Some(skin.clone()),
                physics_owner: if skeleton
                    .skeleton_physics_layers
                    .iter()
                    .any(|id| id == &part.id)
                {
                    PhysicsOwnership::Skeleton
                } else {
                    PhysicsOwnership::Auto
                },
            });

        if let Some(node) = tree.node_mut(leaf_id) {
            node.capabilities.mesh = Some(MeshCapability {
                cols: part.mesh_cols,
                rows: part.mesh_rows,
                custom_mesh: part.mesh.is_some(),
                vertex_count,
                marked_vertices: Vec::new(),
                enabled: true,
            });
            if !defs.is_empty() {
                node.capabilities.deformer = Some(DeformerCapability {
                    mode: DeformerBindingMode::Compose,
                    deformer_ids: defs,
                    head25d_enabled: true,
                    warp_strength: 1.0,
                });
            }
            node.capabilities.skeleton = skel_cap;
            if let Some(shift) = &part.turn.layer {
                node.flip_rules.push(LayerFlipRule {
                    param: "ParamAngleX".to_owned(),
                    direction: shift.direction,
                    threshold: shift.threshold,
                    hysteresis: shift.hysteresis,
                    z_shift: shift.shift,
                    group_key: shift.group.clone(),
                });
            }
        }
    }

    // Hoist identical bone bindings on slice folders up to the folder node so the user sees
    // clean group-level skeleton ownership while leaves inherit seamlessly.
    hoist_group_skeletons(&mut tree);

    // Ensure bottom leaf chain is sorted by authored base_z back-to-front.
    tree.draw_order.sort_by(|a, b| {
        a.base_z
            .total_cmp(&b.base_z)
            .then_with(|| a.node_id.cmp(&b.node_id))
    });
    tree
}

fn hoist_group_skeletons(tree: &mut LayerTree2D) {
    let group_ids: Vec<NodeId> = tree
        .nodes
        .iter()
        .filter(|n| n.is_group() && n.key.contains("/slice:"))
        .map(|n| n.id)
        .collect();
    for gid in group_ids {
        let children = tree.nodes[gid].children.clone();
        if children.is_empty() {
            continue;
        }
        let mut common_bones: Option<Vec<usize>> = None;
        let mut all_match = true;
        for &cid in &children {
            let Some(sk) = tree
                .nodes
                .get(cid)
                .and_then(|n| n.capabilities.skeleton.as_ref())
            else {
                all_match = false;
                break;
            };
            if sk.bones.is_empty() {
                all_match = false;
                break;
            }
            match &common_bones {
                None => common_bones = Some(sk.bones.clone()),
                Some(prev) if prev == &sk.bones => {}
                _ => {
                    all_match = false;
                    break;
                }
            }
        }
        if all_match && let Some(bones) = common_bones {
            tree.nodes[gid].capabilities.skeleton = Some(SkeletonCapability {
                mode: SkeletonBindingMode::Override,
                bones,
                skin: None,
                physics_owner: PhysicsOwnership::Auto,
            });
        }
    }
}


fn register_parameter(tree:&mut LayerTree2D,id:&str,keys:&[f32],default:f32){
    if crate::live2d::params::param_def(id).is_some(){return;}
    let Some(min)=keys.iter().copied().filter(|v|v.is_finite()).min_by(f32::total_cmp) else{return;};
    let Some(max)=keys.iter().copied().filter(|v|v.is_finite()).max_by(f32::total_cmp) else{return;};
    if min>=max{return;}
    if let Some(p)=tree.parameters.iter_mut().find(|p|p.id==id) {
        p.min=p.min.min(min);p.max=p.max.max(max);return;
    }
    let spec=super::parameter_shapes::ParameterSpec{id:id.into(),name:id.into(),min,max,default:default.clamp(min,max),imported:true};
    if spec.valid(){tree.parameters.push(spec);}
}
