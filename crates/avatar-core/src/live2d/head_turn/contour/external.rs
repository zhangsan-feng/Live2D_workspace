use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub near_cheek: f32,
    pub far_cheek: f32,
    pub jaw_width: f32,
    pub chin_shift: f32,
    pub chin_lift: f32,
    pub pitch_roundness: f32,
    pub anchor: f32,
    pub jaw_spread: f32,
    pub chin_drop_limit: f32,
    pub jaw_anchor: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            near_cheek: 0.16,
            far_cheek: 0.09,
            jaw_width: 0.19,
            chin_shift: 0.19,
            chin_lift: 0.045,
            pitch_roundness: 0.14,
            anchor: 0.32,
            jaw_spread: 0.68,
            chin_drop_limit: 0.07,
            jaw_anchor: 0.18,
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Profile {
    pub rows: Vec<[f32; 2]>,
    pub top: f32,
    pub step: f32,
    pub eye: f32,
    pub jaw: f32,
    pub chin: f32,
    pub width: f32,
}

#[derive(Debug, Clone)]
pub struct Mapping {
    pub(crate) profile: Arc<Profile>,
    pub settings: Settings,
    pub(super) rows: Arc<super::core::Rows>,
}
impl Mapping {
    pub fn new(profile: Arc<Profile>, settings: Settings, angles: [f32; 2]) -> Self {
        let pose = super::core::template(angles);
        let rows = Arc::new(super::core::rows(&profile, settings, pose));
        Self {
            profile,
            settings,
            rows,
        }
    }
    pub fn map(&self, rest: [f32; 2], projected: [f32; 2]) -> [f32; 2] {
        super::core::map(self, rest, projected)
    }
    pub fn jaw_drop(&self, x: f32, y: f32, center: f32, width: f32, drop: f32) -> f32 {
        let cfg = self.settings;
        let limit = self.profile.width * cfg.chin_drop_limit;
        let lateral = (x - center).abs() / width.max(1.);
        let weight = 1. - crate::live2d::math::smoothstep01(0.1, 0.65, lateral);
        let anchor = 1.
            - cfg.jaw_anchor
                * crate::live2d::math::smoothstep01(self.profile.jaw, self.profile.chin, y);
        drop.clamp(-limit, limit) * weight * anchor
    }
}
