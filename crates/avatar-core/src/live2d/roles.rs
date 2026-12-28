//! Semantic part role classification ported from `rigRoles.ts`.

/// Semantic animation role assigned to every Live2D part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PartRole {
    FaceBase,
    FaceExtra,
    Blush,
    Nose,
    Ear,
    Brow,
    EyeSclera,
    EyeIris,
    EyePupil,
    EyeHighlightMain,
    EyeHighlightSub,
    EyeStarry,
    EyeLashesUpper,
    EyeLashesLower,
    EyeCrease,
    EyeClosed,
    EyeGeneric,
    MouthClosed,
    MouthPout,
    MouthCavity,
    MouthTeeth,
    MouthTongue,
    MouthTongueOut,
    MouthGeneric,
    HairBangs,
    HairSide,
    HairBackStrand,
    BackHairWarp,
    Twintail,
    Ahoge,
    CatEar,
    HeadFin,
    MaidHeaddress,
    Butterfly,
    Glasses,
    BodyInner,
    BodyGeneric,
    JacketTorso,
    ChestAccessory,
    NeckShadow,
    ArmLimb,
    LowerBody,
    WhaleTail,
    SkirtPleated,
    ClothSway,
    Strap,
    HipPouch,
    WaistRibbon,
    Ribbon,
    PropHead,
    PropHand,
    PropFloat,
    Pendant,
    FallbackHead,
    FallbackBody,
}

/// Resolved role and side (+1 = character's left, -1 = character's right, 0 = center).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedRole {
    pub role: PartRole,
    pub side: i8,
    pub borrowed: bool,
}

impl PartRole {
    pub fn from_declared(name: &str) -> Option<Self> {
        match name {
            "face_base" => Some(Self::FaceBase),
            "face_extra" => Some(Self::FaceExtra),
            "blush" => Some(Self::Blush),
            "nose" => Some(Self::Nose),
            "ear" => Some(Self::Ear),
            "brow" => Some(Self::Brow),
            "eye_sclera" => Some(Self::EyeSclera),
            "eye_iris" => Some(Self::EyeIris),
            "eye_pupil" => Some(Self::EyePupil),
            "eye_highlight_main" => Some(Self::EyeHighlightMain),
            "eye_highlight_sub" => Some(Self::EyeHighlightSub),
            "eye_starry" => Some(Self::EyeStarry),
            "eye_lashes_upper" => Some(Self::EyeLashesUpper),
            "eye_lashes_lower" => Some(Self::EyeLashesLower),
            "eye_crease" => Some(Self::EyeCrease),
            "eye_closed" => Some(Self::EyeClosed),
            "eye_generic" => Some(Self::EyeGeneric),
            "mouth_closed" => Some(Self::MouthClosed),
            "mouth_pout" => Some(Self::MouthPout),
            "mouth_cavity" => Some(Self::MouthCavity),
            "mouth_teeth" => Some(Self::MouthTeeth),
            "mouth_tongue" => Some(Self::MouthTongue),
            "mouth_tongue_out" => Some(Self::MouthTongueOut),
            "mouth_generic" => Some(Self::MouthGeneric),
            "hair_bangs" => Some(Self::HairBangs),
            "hair_side" => Some(Self::HairSide),
            "hair_back_strand" => Some(Self::HairBackStrand),
            "back_hair_warp" => Some(Self::BackHairWarp),
            "twintail" => Some(Self::Twintail),
            "ahoge" => Some(Self::Ahoge),
            "cat_ear" => Some(Self::CatEar),
            "head_fin" => Some(Self::HeadFin),
            "maid_headdress" => Some(Self::MaidHeaddress),
            "butterfly" => Some(Self::Butterfly),
            "glasses" => Some(Self::Glasses),
            "body_inner" => Some(Self::BodyInner),
            "body_generic" => Some(Self::BodyGeneric),
            "jacket_torso" => Some(Self::JacketTorso),
            "chest_accessory" => Some(Self::ChestAccessory),
            "neck_shadow" => Some(Self::NeckShadow),
            "arm_limb" => Some(Self::ArmLimb),
            "lower_body" => Some(Self::LowerBody),
            "whale_tail" | "tail" => Some(Self::WhaleTail),
            "skirt_pleated" => Some(Self::SkirtPleated),
            "cloth_sway" => Some(Self::ClothSway),
            "strap" => Some(Self::Strap),
            "hip_pouch" => Some(Self::HipPouch),
            "waist_ribbon" => Some(Self::WaistRibbon),
            "ribbon" => Some(Self::Ribbon),
            "prop_head" => Some(Self::PropHead),
            "prop_hand" => Some(Self::PropHand),
            "prop_float" => Some(Self::PropFloat),
            "pendant" => Some(Self::Pendant),
            "fallback_head" => Some(Self::FallbackHead),
            "fallback_body" => Some(Self::FallbackBody),
            _ => None,
        }
    }
}

pub fn moves_with_head(role: PartRole) -> bool {
    !matches!(
        role,
        PartRole::BodyInner
            | PartRole::BodyGeneric
            | PartRole::JacketTorso
            | PartRole::ChestAccessory
            | PartRole::NeckShadow
            | PartRole::ArmLimb
            | PartRole::LowerBody
            | PartRole::WhaleTail
            | PartRole::SkirtPleated
            | PartRole::ClothSway
            | PartRole::Strap
            | PartRole::HipPouch
            | PartRole::WaistRibbon
            | PartRole::Ribbon
            | PartRole::PropHand
            | PartRole::PropFloat
            | PartRole::FallbackBody
    )
}

pub fn is_eye_role(role: PartRole) -> bool {
    matches!(
        role,
        PartRole::EyeSclera
            | PartRole::EyeIris
            | PartRole::EyePupil
            | PartRole::EyeHighlightMain
            | PartRole::EyeHighlightSub
            | PartRole::EyeStarry
            | PartRole::EyeLashesUpper
            | PartRole::EyeLashesLower
            | PartRole::EyeCrease
            | PartRole::EyeClosed
            | PartRole::EyeGeneric
    )
}

pub fn is_mouth_role(role: PartRole) -> bool {
    matches!(
        role,
        PartRole::MouthClosed
            | PartRole::MouthPout
            | PartRole::MouthCavity
            | PartRole::MouthTeeth
            | PartRole::MouthTongue
            | PartRole::MouthTongueOut
            | PartRole::MouthGeneric
    )
}

pub fn follows_gaze(role: PartRole) -> bool {
    matches!(
        role,
        PartRole::EyeIris
            | PartRole::EyePupil
            | PartRole::EyeHighlightMain
            | PartRole::EyeHighlightSub
            | PartRole::EyeStarry
    )
}

/// Separate L/R side token detector matching `sideToken` in `rigRoles.ts`.
pub fn side_token(id: &str) -> i8 {
    let bytes = id.as_bytes();
    for (letter, sign) in [(b'L', 1i8), (b'R', -1i8)] {
        for i in 0..bytes.len() {
            if bytes[i] != letter {
                continue;
            }
            let before = i == 0 || bytes[i - 1] == b'_';
            let after = i + 1 == bytes.len()
                || bytes[i + 1] == b'_'
                || bytes[i + 1].is_ascii_digit();
            if before && after {
                return sign;
            }
        }
    }
    0
}

pub fn side_sign(side: Option<&str>) -> Option<i8> {
    match side {
        Some("L") => Some(1),
        Some("R") => Some(-1),
        Some("C") => Some(0),
        _ => None,
    }
}

fn has_token_prefix(id: &str, token: &str) -> bool {
    let bytes = id.as_bytes();
    let t = token.as_bytes();
    if bytes.len() < t.len() {
        return false;
    }
    for i in 0..=(bytes.len() - t.len()) {
        if &bytes[i..i + t.len()] != t {
            continue;
        }
        let before = i == 0 || bytes[i - 1] == b'_' || bytes[i - 1] == b'-';
        if !before {
            continue;
        }
        let mut j = i + t.len();
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j == bytes.len() || bytes[j] == b'_' || bytes[j] == b'-' {
            return true;
        }
    }
    false
}

/// Classifies a part purely from its id and group.
pub fn role_from_name(id: &str, group: &str) -> (PartRole, i8) {
    let token = side_token(id);
    if id.starts_with("prop_") {
        if id == "prop_glasses" || has_token_prefix(id, "glasses") && id.starts_with("prop_glasses") {
            return (PartRole::Glasses, 0);
        }
        if has_token_prefix(id, "hat") || has_token_prefix(id, "helmet") {
            return (PartRole::PropHead, 0);
        }
        if has_token_prefix(id, "hand") {
            return (PartRole::PropHand, token);
        }
        return (PartRole::PropFloat, token);
    }

    if id.starts_with("eye_L_") || id.starts_with("eye_R_") {
        let side = if id.as_bytes()[4] == b'L' { 1 } else { -1 };
        let layer = &id[6..];
        let role = if layer.starts_with("closed") {
            PartRole::EyeClosed
        } else if layer.starts_with("sclera") {
            PartRole::EyeSclera
        } else if layer == "pupil" || layer.starts_with("pupil_") || layer == "iris_pupil" || layer.starts_with("iris_pupil_") {
            PartRole::EyePupil
        } else if layer.starts_with("iris") {
            PartRole::EyeIris
        } else if layer.starts_with("highlight_main") {
            PartRole::EyeHighlightMain
        } else if layer.starts_with("highlight_sub") {
            PartRole::EyeHighlightSub
        } else if layer.starts_with("starry") {
            PartRole::EyeStarry
        } else if layer.starts_with("lashes_upper") {
            PartRole::EyeLashesUpper
        } else if layer.starts_with("lashes_lower") {
            PartRole::EyeLashesLower
        } else if layer.starts_with("crease") {
            PartRole::EyeCrease
        } else {
            PartRole::EyeGeneric
        };
        return (role, side);
    }

    if let Some(layer) = id.strip_prefix("mouth_") {
        let role = if layer.starts_with("closed") || layer.starts_with("corner_shadow") {
            PartRole::MouthClosed
        } else if layer.starts_with("pout") {
            PartRole::MouthPout
        } else if layer.starts_with("cavity") || layer.starts_with("lip_open") {
            PartRole::MouthCavity
        } else if layer.starts_with("teeth") {
            PartRole::MouthTeeth
        } else if layer.starts_with("tongue_out") {
            PartRole::MouthTongueOut
        } else if layer.starts_with("tongue") {
            PartRole::MouthTongue
        } else {
            PartRole::MouthGeneric
        };
        return (role, 0);
    }

    if id.starts_with("brow_L") { return (PartRole::Brow, 1); }
    if id.starts_with("brow_R") { return (PartRole::Brow, -1); }
    if id.starts_with("nose") { return (PartRole::Nose, 0); }
    if id.starts_with("ear_L") { return (PartRole::Ear, 1); }
    if id.starts_with("ear_R") { return (PartRole::Ear, -1); }
    if id == "face_base" { return (PartRole::FaceBase, 0); }
    if id.starts_with("face_") { return (PartRole::FaceExtra, token); }
    if id.starts_with("blush") { return (PartRole::Blush, token); }
    if id.starts_with("cat_ear_L") { return (PartRole::CatEar, 1); }
    if id.starts_with("cat_ear_R") { return (PartRole::CatEar, -1); }
    if id.starts_with("head_fin_L") || id.starts_with("head_fin_R") || id.starts_with("fin_L") || id.starts_with("fin_R") {
        return (PartRole::HeadFin, if id.contains("_L") { 1 } else { -1 });
    }
    if id == "glasses" || id.starts_with("glasses_") { return (PartRole::Glasses, 0); }
    if id.starts_with("maid_headdress") || id.starts_with("headdress_") || id.starts_with("bow_head_") {
        return (PartRole::MaidHeaddress, token);
    }
    if id.starts_with("butterfly_L") { return (PartRole::Butterfly, 1); }
    if id.starts_with("butterfly_R") { return (PartRole::Butterfly, -1); }
    if id == "back_hair" { return (PartRole::BackHairWarp, 0); }
    if id.starts_with("hair_back_") || id.starts_with("back_hair_") {
        return (PartRole::HairBackStrand, token);
    }
    if id.starts_with("twintail_L") { return (PartRole::Twintail, 1); }
    if id.starts_with("twintail_R") { return (PartRole::Twintail, -1); }
    if id.starts_with("hair_side_L") { return (PartRole::HairSide, 1); }
    if id.starts_with("hair_side_R") { return (PartRole::HairSide, -1); }
    if id.starts_with("hair_bangs") { return (PartRole::HairBangs, token); }
    if id.starts_with("ahoge") { return (PartRole::Ahoge, token); }
    if id.starts_with("whale_tail") { return (PartRole::WhaleTail, token); }
    if id == "body_inner" { return (PartRole::BodyInner, 0); }
    if id.starts_with("neck_shadow") { return (PartRole::NeckShadow, 0); }
    if id.starts_with("body_") { return (PartRole::BodyGeneric, token); }
    if id.starts_with("jacket_torso") { return (PartRole::JacketTorso, token); }
    if id == "skirt_pleated" { return (PartRole::SkirtPleated, 0); }
    if id.starts_with("skirt_") || id.starts_with("apron_") || id.starts_with("lace_") {
        return (PartRole::ClothSway, token);
    }
    if id.starts_with("strap_") {
        let s = if token != 0 { token } else if id.contains("_L") { 1 } else { -1 };
        return (PartRole::Strap, s);
    }
    if id.starts_with("hip_pouch_") { return (PartRole::HipPouch, token); }
    if id.starts_with("waist_ribbon") || id.starts_with("bow_waist_") {
        return (PartRole::WaistRibbon, token);
    }
    if id.starts_with("ribbon_") { return (PartRole::Ribbon, token); }
    if id.starts_with("arm_L") || id.starts_with("arm_R") || id.starts_with("sleeve_") || id.starts_with("hand_") {
        let s = if token != 0 {
            token
        } else if id.contains("right") && !id.contains("left") {
            -1
        } else {
            1
        };
        return (PartRole::ArmLimb, s);
    }
    if id.starts_with("leg_") || id.starts_with("shoe_") || id.starts_with("boot_") {
        return (PartRole::LowerBody, token);
    }
    if id.starts_with("bodice_") || id.starts_with("collar_") || id.starts_with("brooch") || id.starts_with("badge_") || id.starts_with("shoulder_lace_") {
        return (PartRole::ChestAccessory, token);
    }
    if id.starts_with("pendant_") || id == "pendant" {
        return (PartRole::Pendant, token);
    }

    let role = if matches!(group, "head" | "face" | "hair") {
        PartRole::FallbackHead
    } else {
        PartRole::FallbackBody
    };
    (role, token)
}

/// Resolves a part's role and side honoring `roleAs`, `role`, `side`, and name heuristics.
pub fn resolve_role(
    id: &str,
    group: &str,
    declared_role: Option<&str>,
    declared_side: Option<&str>,
    role_as: Option<&str>,
) -> ResolvedRole {
    if let Some(ra) = role_as.and_then(PartRole::from_declared) {
        return ResolvedRole {
            role: ra,
            side: 0,
            borrowed: true,
        };
    }
    let (name_role, name_side) = role_from_name(id, group);
    let side = side_sign(declared_side).unwrap_or(name_side);
    if let Some(role) = declared_role.and_then(PartRole::from_declared) {
        return ResolvedRole {
            role,
            side,
            borrowed: false,
        };
    }
    ResolvedRole {
        role: name_role,
        side,
        borrowed: false,
    }
}

/// Normalizes authored opacity for parameter-gated overlays (`eye_closed`, `eye_starry`, `mouth_tongue_out`).
pub fn authored_opacity(role: PartRole, raw: f32) -> f32 {
    let op = if raw.is_finite() { raw.clamp(0.0, 1.0) } else { 1.0 };
    if matches!(
        role,
        PartRole::EyeClosed | PartRole::EyeStarry | PartRole::MouthTongueOut
    ) && op <= 0.001
    {
        1.0
    } else {
        op
    }
}
