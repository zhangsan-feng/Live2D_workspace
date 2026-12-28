//! Unified 2D/3D scene lighting definitions.

/// Maximum point lights forwarded to the GPU per frame in v1.
pub const MAX_POINT_LIGHTS: usize = 4;

/// Uniform ambient base illumination.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AmbientLight {
    pub color: [f32; 3],
    pub intensity: f32,
}

/// Infinite directional light (key light / rim light).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DirectionalLight {
    /// Unit vector pointing *toward* the light source in view/world space.
    pub direction: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
}

/// Local point light (e.g., stream atmosphere lamp or cursor-following pet light).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PointLight {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub intensity: f32,
    pub radius: f32,
}

/// Complete scene lighting setup shared by both 2D and 3D render pipelines.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LightRig {
    pub enabled: bool,
    pub ambient: AmbientLight,
    pub key_light: DirectionalLight,
    pub point_lights: Vec<PointLight>,
}

impl Default for LightRig {
    fn default() -> Self {
        Self::studio()
    }
}

impl LightRig {
    /// Bright 3-point front studio lighting (Z-up, front is `-Y`) for crisp, luminous 3D & 2D look.
    pub fn studio() -> Self {
        Self {
            enabled: true,
            ambient: AmbientLight {
                color: [0.97, 0.97, 1.0],
                intensity: 0.78,
            },
            key_light: DirectionalLight {
                direction: normalize3([0.36, -0.76, 0.54]),
                color: [1.0, 0.98, 0.96],
                intensity: 1.05,
            },
            point_lights: vec![
                // Soft warm front-left fill light to lift facial & costume shadows.
                PointLight {
                    position: [-1.45, -1.65, 1.35],
                    color: [1.0, 0.96, 0.95],
                    intensity: 0.45,
                    radius: 5.5,
                },
                // Cool subtle back-right rim light for hair & silhouette separation.
                PointLight {
                    position: [1.35, 1.25, 1.85],
                    color: [0.84, 0.92, 1.0],
                    intensity: 0.55,
                    radius: 5.5,
                },
            ],
        }
    }

    /// Vibrant dual-tone rim lighting suited for live-streaming scenes.
    pub fn broadcast_neon() -> Self {
        Self {
            enabled: true,
            ambient: AmbientLight {
                color: [0.84, 0.87, 0.98],
                intensity: 0.58,
            },
            key_light: DirectionalLight {
                direction: normalize3([0.35, -0.72, 0.60]),
                color: [1.0, 0.95, 0.98],
                intensity: 0.92,
            },
            point_lights: vec![
                PointLight {
                    position: [-1.35, -1.15, 1.25],
                    color: [0.22, 0.86, 1.0],
                    intensity: 0.95,
                    radius: 4.5,
                },
                PointLight {
                    position: [1.35, -0.95, 1.25],
                    color: [1.0, 0.34, 0.72],
                    intensity: 0.90,
                    radius: 4.5,
                },
            ],
        }
    }

    /// Soft daytime lighting suited for transparent desktop-pet overlay.
    pub fn desktop_pet_soft() -> Self {
        Self {
            enabled: true,
            ambient: AmbientLight {
                color: [1.0, 0.99, 0.98],
                intensity: 0.82,
            },
            key_light: DirectionalLight {
                direction: normalize3([0.25, -0.78, 0.58]),
                color: [1.0, 0.99, 0.96],
                intensity: 0.78,
            },
            point_lights: Vec::new(),
        }
    }

    /// Bright anime cel-shading 3-point lighting for vibrant 3D-to-2D rendering.
    pub fn anime_soft() -> Self {
        Self {
            enabled: true,
            ambient: AmbientLight {
                color: [0.99, 0.97, 1.0],
                intensity: 0.86,
            },
            key_light: DirectionalLight {
                direction: normalize3([0.30, -0.82, 0.48]),
                color: [1.0, 0.99, 0.97],
                intensity: 1.12,
            },
            point_lights: vec![
                PointLight {
                    position: [-1.35, -1.60, 1.40],
                    color: [1.0, 0.96, 0.95],
                    intensity: 0.42,
                    radius: 5.5,
                },
                PointLight {
                    position: [1.20, 1.15, 1.90],
                    color: [0.88, 0.94, 1.0],
                    intensity: 0.58,
                    radius: 5.5,
                },
            ],
        }
    }

    /// High-contrast dramatic rim & side key light.
    pub fn dramatic_side() -> Self {
        Self {
            enabled: true,
            ambient: AmbientLight {
                color: [0.72, 0.76, 0.90],
                intensity: 0.45,
            },
            key_light: DirectionalLight {
                direction: normalize3([0.82, -0.42, 0.39]),
                color: [1.0, 0.92, 0.82],
                intensity: 1.25,
            },
            point_lights: vec![PointLight {
                position: [-1.4, -0.9, 1.5],
                color: [0.42, 0.76, 1.0],
                intensity: 0.90,
                radius: 5.0,
            }],
        }
    }

    /// Rotates the primary key light azimuth in radians (for UI controls).
    pub fn set_key_azimuth(&mut self, azimuth_rad: f32) {
        let (s, c) = azimuth_rad.sin_cos();
        self.key_light.direction = normalize3([s * 0.72, 0.48, c.abs().max(0.35) * 0.72]);
    }

    /// Sets key light direction in Z-up 3D stage coordinates (0° azimuth = front `-Y`).
    pub fn set_key_angles_3d(&mut self, azimuth_deg: f32, elevation_deg: f32) {
        let az = azimuth_deg.to_radians();
        let el = elevation_deg.clamp(-20.0, 85.0).to_radians();
        let ce = el.cos();
        self.key_light.direction = normalize3([ce * az.sin(), -ce * az.cos(), el.sin()]);
    }
}

pub fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len_sq = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if len_sq <= 1e-12 {
        return [0.0, 0.0, 1.0];
    }
    let inv = len_sq.sqrt().recip();
    [v[0] * inv, v[1] * inv, v[2] * inv]
}
