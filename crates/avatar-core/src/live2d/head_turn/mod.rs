pub mod contour;
pub mod hair_keyforms;
mod rotation;
pub mod skull;
mod surface;
pub use rotation::Rotation;
pub use skull::SkullSurface;
pub use surface::{Surface, migrate_residual};

#[derive(Debug, Clone, PartialEq)]
pub struct FaceTurn {
    pub version: u8,
    pub contour: contour::Settings,
    pub profile: Option<std::sync::Arc<contour::Profile>>,
    pub camera_input: bool,
    pub inheritance: [f32; 3],
    pub chin_height: f32,
    pub fair_outline: f32,
    pub hair_model: String,
    pub forehead_up: f32,
    pub pitch_extra: f32,
    pub pitch_extra_down: f32,
    pub perspective: f32,
    pub yaw_relief: f32,
    pub feature_falloff: f32,
    pub residual_gain: f32,
    pub root_blend: f32,
    pub center: Option<[f32; 2]>,
    pub radius: Option<[f32; 2]>,
    pub eye_radius: [f32; 2],
    pub eye_curvature: f32,
    pub eye_depth: Option<f32>,
    pub depths: std::collections::HashMap<String, f32>,
}

impl Default for FaceTurn {
    fn default() -> Self {
        Self {
            version: 1,
            contour: Default::default(),
            profile: None,
            camera_input: false,
            inheritance: [0.25, 0.15, 0.78],
            chin_height: 1.,
            fair_outline: 0.7,
            hair_model: "analytic".into(),
            forehead_up: 0.,
            pitch_extra: 0.,
            pitch_extra_down: 0.,
            perspective: 0.12,
            yaw_relief: 0.22,
            feature_falloff: 0.75,
            residual_gain: 1.0,
            root_blend: 1.0,
            center: None,
            radius: None,
            eye_radius: [48., 30.],
            eye_curvature: 0.18,
            eye_depth: None,
            depths: Default::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartTurn {
    pub local_shape: Option<f32>,
    pub legacy: bool,
    pub depth: Option<f32>,
    pub strand: Option<String>,
    pub layer: Option<LayerShift>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerShift {
    pub group: Option<String>,
    pub threshold: f32,
    pub hysteresis: f32,
    pub shift: f32,
    pub direction: f32,
}
