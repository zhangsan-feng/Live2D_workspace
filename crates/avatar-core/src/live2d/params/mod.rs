//! Canonical Live2D parameters and presets.

mod core;
mod natural_stand;
pub use natural_stand::NaturalStandMotion;
mod hand;
pub use hand::map_vtube_hand;
pub(crate) use hand::CURL_IDS;
mod presets;
mod registry;

pub use core::{Live2DParams, Live2DPhysicsConfig, Live2DTrackingMode};
pub use presets::{
    EXPRESSION_FX_PRESETS, EXPRESSION_PRESETS, ExpressionFxPreset, ExpressionPreset, VOWEL_PRESETS,
    VowelPreset,
};
pub use registry::{Live2DParamDef, PARAM_DEFINITIONS, param_def, param_default, param_range};
