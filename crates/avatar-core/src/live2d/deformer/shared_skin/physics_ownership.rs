//! Preserve model-authored secondary motion instead of re-simulating its artwork.
use crate::live2d::{manifest::PhysicsChainSpec, roles::PartRole};

pub(super) fn owns_secondary_motion(chains: Option<&[PhysicsChainSpec]>, role: PartRole) -> bool {
    // Match by output parameter, not by model name or the chain's display name.
    let params: &[&str] = match role {
        // Older sidecars included waist tassels in the long sleeve chain.
        // Keep authored edits, but let the skirt warp own their attachment.
        PartRole::WaistRibbon => return true,
        PartRole::HairBangs => &["ParamHairFront"],
        PartRole::HairSide => &["ParamHairSide1", "ParamHairSide2"],
        PartRole::BackHairWarp | PartRole::HairBackStrand => &["ParamHairBack1", "ParamHairBack2"],
        PartRole::Twintail => &[
            "ParamHairBack1",
            "ParamHairBack2",
            "ParamHairSide1",
            "ParamHairSide2",
        ],
        PartRole::Ahoge => &["ParamAhoge"],
        PartRole::Pendant => &["ParamHeadPendant"],
        PartRole::SkirtPleated | PartRole::ClothSway => &["ParamSkirtSway", "ParamSkirtSway2"],
        _ => return false,
    };
    chains.is_some_and(|chains| {
        chains
            .iter()
            .flat_map(|chain| &chain.outputs)
            .any(|out| params.contains(&out.param.as_str()))
    })
}
