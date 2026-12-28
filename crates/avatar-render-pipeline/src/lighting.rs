//! Shared std140-aligned GPU lighting uniforms consumed by both 2D and 3D render pipelines.

use avatar_core::{LightRig, lighting::MAX_POINT_LIGHTS};
use bytemuck::{Pod, Zeroable};

/// GPU layout for one point light (32 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct PointLightGpu {
    /// `xyz` = position, `w` = effective attenuation radius.
    pub position_radius: [f32; 4],
    /// `rgb` = linear color, `w` = intensity.
    pub color_intensity: [f32; 4],
}

/// Global scene lighting uniform shared across `pipeline_2d` and `pipeline_3d`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct LightUniforms {
    /// `rgb` = ambient color, `w` = ambient intensity.
    pub ambient_color_intensity: [f32; 4],
    /// `xyz` = normalized direction toward key light, `w` = key intensity.
    pub key_dir_intensity: [f32; 4],
    /// `rgb` = key light color, `w` = `1.0` if lighting enabled else `0.0`.
    pub key_color_enabled: [f32; 4],
    /// `x` = active point light count (`0..=4`), `yzw` = reserved padding.
    pub counts_pad: [u32; 4],
    pub point_lights: [PointLightGpu; MAX_POINT_LIGHTS],
}

impl Default for LightUniforms {
    fn default() -> Self {
        pack_light_rig(&LightRig::default())
    }
}

/// Packs an [`avatar_core::LightRig`] into GPU-ready [`LightUniforms`].
pub fn pack_light_rig(rig: &LightRig) -> LightUniforms {
    let mut points = [PointLightGpu::default(); MAX_POINT_LIGHTS];
    let count = rig.point_lights.len().min(MAX_POINT_LIGHTS);

    for (dst, src) in points.iter_mut().zip(rig.point_lights.iter().take(count)) {
        dst.position_radius = [
            src.position[0],
            src.position[1],
            src.position[2],
            src.radius.max(0.05),
        ];
        dst.color_intensity = [src.color[0], src.color[1], src.color[2], src.intensity];
    }

    LightUniforms {
        ambient_color_intensity: [
            rig.ambient.color[0],
            rig.ambient.color[1],
            rig.ambient.color[2],
            rig.ambient.intensity,
        ],
        key_dir_intensity: [
            rig.key_light.direction[0],
            rig.key_light.direction[1],
            rig.key_light.direction[2],
            rig.key_light.intensity,
        ],
        key_color_enabled: [
            rig.key_light.color[0],
            rig.key_light.color[1],
            rig.key_light.color[2],
            if rig.enabled { 1.0 } else { 0.0 },
        ],
        counts_pad: [count as u32, 0, 0, 0],
        point_lights: points,
    }
}
