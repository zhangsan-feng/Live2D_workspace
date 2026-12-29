//! Procedural 16-bone 3D cel-shaded anime hand rig & smooth gesture animator
//! (Option C: 2D articulated arms + 3D cel-shaded 16-bone hands anchored at the wrist).
mod mesh;
mod pose;

pub use mesh::{HAND_BONE_COUNT, Hand3DMesh, Hand3DSide, Hand3DVertex, build_anime_hand_mesh};
pub use pose::{
    FingerPose, Hand3DAnimator, Hand3DPose, SkinnedHand3DVertex, evaluate_hand_3d,
};

/// Live canvas-space wrist anchor & drive parameters emitted per frame by `Live2DDeformState`
/// so `Live2DRenderer` can render a 16-bone 3D cel-shaded hand at the exact 2D wrist joint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand3DPlacement {
    pub side: Hand3DSide,
    /// Live wrist position in model canvas pixels (Y-down).
    pub wrist: [f32; 2],
    /// Unit pointing vector from wrist toward fingertips in canvas pixels.
    pub dir: [f32; 2],
    /// Live hand length in canvas pixels (from wrist to middle fingertip).
    pub hand_len: f32,
    /// Lateral scale factor from 2.5D arm projection (`~0.95..1.12`).
    pub across_scale: f32,
    /// Discrete/continuous gesture parameter (`0=Rest, 1=Open, 2=Point, 3=Fist, 4=Peace, 5=HalfHeart`).
    pub gesture: f32,
    /// Current arm lift (`ParamArmR/L`), used to naturally turn the palm toward the viewer.
    pub arm_lift: f32,
    /// Current wrist twist (`ParamWristR/L`), adds subtle 3D wrist roll/yaw expression.
    pub wrist_twist: f32,
    /// Opacity of the 3D hand (`base_opacity * smoothstep(blend)`).
    pub opacity: f32,
    /// Crossfade blend factor (`0.0` = pure 2D rest art, `1.0` = fully replaced by 3D hand).
    pub blend: f32,
}

/// Automatically sampled or authored anime cel-shading palette for 3D hands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand3DPalette {
    /// Warm base skin color (linear or sRGB 0..1 matching target format).
    pub skin_light: [f32; 3],
    /// Soft rosy/cool cel-shadow skin color.
    pub skin_shadow: [f32; 3],
    /// Dark anime lineart ink color for outer contour & finger-overlap creases.
    pub ink_color: [f32; 3],
    /// Subtle pale highlight tint for dorsal fingernails / knuckles.
    pub nail_tint: [f32; 3],
}

impl Default for Hand3DPalette {
    fn default() -> Self {
        // Warm anime peach skin fallback matching typical Live2D characters.
        Self {
            skin_light: [1.0, 0.91, 0.87],
            skin_shadow: [0.95, 0.78, 0.76],
            ink_color: [0.48, 0.30, 0.30],
            nail_tint: [1.0, 0.96, 0.95],
        }
    }
}
