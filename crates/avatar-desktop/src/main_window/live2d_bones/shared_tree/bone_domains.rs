//! Semantic view masks derived from the actual skin weights, not dummy bones.
use avatar_core::live2d::roles::PartRole;
use avatar_pipeline::{SkeletonEditorSnapshot, live2d_data::Live2DLayerInfo};

pub(super) const BODY: u8 = 1;
pub(super) const CLOTHING: u8 = 2;
pub(super) const HAIR: u8 = 4;

fn layer_domain(layer: &Live2DLayerInfo) -> u8 {
    use PartRole::*;
    let id = layer.id.to_ascii_lowercase();
    if layer.group == "hair"
        || matches!(
            layer.role,
            HairBangs
                | HairSide
                | HairBackStrand
                | BackHairWarp
                | Twintail
                | Ahoge
                | CatEar
                | HeadFin
                | MaidHeaddress
                | PropHead
                | Butterfly
                | Glasses
                | Pendant
        )
    {
        return HAIR;
    }
    if layer.group == "accessory"
        || matches!(
            layer.role,
            JacketTorso
                | ChestAccessory
                | SkirtPleated
                | ClothSway
                | Strap
                | HipPouch
                | WaistRibbon
                | Ribbon
        )
        || [
            "skirt", "sleeve", "cuff", "bodice", "collar", "dress", "coat", "cape", "boot", "shoe",
            "sock", "ribbon", "charm", "lace", "glove", "belt",
        ]
        .iter()
        .any(|tag| id.contains(tag))
    {
        return CLOTHING;
    }
    BODY
}

pub(super) fn domains(snap: &SkeletonEditorSnapshot) -> Vec<u8> {
    let mut mask = vec![0; snap.rig.bones.len()];
    for layer in &snap.layers {
        let Some(skin) = snap.rig.layers.get(&layer.id) else {
            continue;
        };
        let domain = layer_domain(layer);
        for point in &skin.points {
            for w in point.iter() {
                if w.weight > 1e-4 && w.bone < mask.len() {
                    mask[w.bone] |= domain;
                }
            }
        }
    }
    // Structural non-dynamic humanoid bones (spine, head, clavicles, arms, hands, hips, legs, feet)
    // always belong to the anatomical BODY view even when limbs wear boots or sleeves.
    for (i, bone) in snap.rig.bones.iter().enumerate() {
        if !bone.dynamic
            && (mask[i] == 0
                || avatar_core::live2d::skeleton2d::is_humanoid_bone_name(&bone.name))
        {
            mask[i] |= BODY;
        }
    }
    mask
}
