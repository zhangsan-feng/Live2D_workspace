//! Procedural 2D prototype avatar rig with materials, UVs, and smooth dome normals.

use std::f32::consts::TAU;

use crate::{
    lighting::normalize3,
    material::{BlendMode, MaterialDesc, ShadingModel, TextureId},
    mesh2d::{DeformWeight, MeshLayer2D, Vertex2D},
};

const NECK_PIVOT: [f32; 2] = [0.0, -0.22];

/// Prototype scene bundle containing materials and deformable 2D mesh layers.
#[derive(Debug, Clone)]
pub struct PrototypeScene {
    pub materials: Vec<MaterialDesc>,
    pub layers: Vec<MeshLayer2D>,
}

/// Builds the default v1 prototype avatar using textured, normal-lit 2D layers.
pub fn build_prototype_scene() -> PrototypeScene {
    let materials = vec![
        MaterialDesc {
            id: 0,
            name: "avatar_lit_textured".to_owned(),
            albedo_tex: TextureId::PROTOTYPE_ALBEDO,
            normal_tex: TextureId::PROTOTYPE_NORMAL,
            emissive_tex: TextureId::BLACK_EMISSIVE,
            tint: [1.0, 1.0, 1.0, 1.0],
            emissive_factor: [0.0, 0.0, 0.0],
            normal_strength: 0.75,
            rim_strength: 0.42,
            rim_color: [0.58, 0.80, 1.0],
            shading: ShadingModel::Lit2D,
            blend: BlendMode::AlphaPremultiplied,
        },
        MaterialDesc {
            id: 1,
            name: "avatar_unlit_accent".to_owned(),
            albedo_tex: TextureId::WHITE_ALBEDO,
            normal_tex: TextureId::FLAT_NORMAL,
            emissive_tex: TextureId::BLACK_EMISSIVE,
            tint: [1.0, 1.0, 1.0, 1.0],
            emissive_factor: [0.08, 0.14, 0.25],
            normal_strength: 0.2,
            rim_strength: 0.15,
            rim_color: [0.85, 0.92, 1.0],
            shading: ShadingModel::Lit2D,
            blend: BlendMode::AlphaPremultiplied,
        },
    ];

    let layers = vec![
        build_back_hair(),
        build_torso(),
        build_neck(),
        build_ear("ear_left", -0.34, 0.14, 1.0),
        build_ear("ear_right", 0.34, 0.14, -1.0),
        build_face(),
        build_blush("blush_left", -0.18, 0.04),
        build_blush("blush_right", 0.18, 0.04),
        build_eye("eye_left", -0.135, 0.15, 1.0),
        build_eye("eye_right", 0.135, 0.15, -1.0),
        build_pupil("pupil_left", -0.135, 0.145, 1.0),
        build_pupil("pupil_right", 0.135, 0.145, -1.0),
        build_mouth(),
        build_front_bangs(),
    ];

    PrototypeScene { materials, layers }
}

fn build_back_hair() -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        "back_hair",
        0,
        0,
        [0.0, 0.12],
        [0.44, 0.56],
        28,
        [0.22, 0.27, 0.46, 1.0],
        [0.12, 0.15, 0.30, 1.0],
    );
    for (v, w) in layer.rest_vertices.iter().zip(layer.weights.iter_mut()) {
        let lower_factor = ((0.2 - v.position[1]).clamp(0.0, 0.8)) / 0.8;
        *w = DeformWeight {
            head_follow: 0.72,
            depth_parallax: -0.35,
            breath_scale: 0.35,
            sway_weight: 0.40 + lower_factor * 1.25,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_torso() -> MeshLayer2D {
    let mut layer = make_trapezoid_layer(
        "torso",
        10,
        0,
        [-0.38, -0.82],
        [0.38, -0.82],
        [0.24, -0.24],
        [-0.24, -0.24],
        [0.24, 0.33, 0.52, 1.0],
        [0.36, 0.48, 0.72, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 0.12,
            depth_parallax: -0.1,
            breath_scale: 1.0,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_neck() -> MeshLayer2D {
    let mut layer = make_trapezoid_layer(
        "neck",
        15,
        0,
        [-0.085, -0.28],
        [0.085, -0.28],
        [0.075, -0.06],
        [-0.075, -0.06],
        [0.91, 0.75, 0.69, 1.0],
        [0.98, 0.84, 0.77, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 0.45,
            depth_parallax: -0.05,
            breath_scale: 0.55,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_ear(id: &str, cx: f32, cy: f32, side: f32) -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        id,
        18,
        0,
        [cx, cy],
        [0.07, 0.11],
        14,
        [0.97, 0.83, 0.77, 1.0],
        [0.90, 0.72, 0.66, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 0.95,
            depth_parallax: -0.25 * side.abs(),
            breath_scale: 0.4,
            sway_weight: 0.25,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_face() -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        "face_base",
        20,
        0,
        [0.0, 0.15],
        [0.33, 0.36],
        32,
        [1.0, 0.91, 0.86, 1.0],
        [0.97, 0.84, 0.78, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.2,
            breath_scale: 0.45,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_blush(id: &str, cx: f32, cy: f32) -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        id,
        25,
        1,
        [cx, cy],
        [0.065, 0.032],
        14,
        [0.98, 0.56, 0.62, 0.48],
        [0.98, 0.56, 0.62, 0.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.55,
            breath_scale: 0.45,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_eye(id: &str, cx: f32, cy: f32, blink_sign: f32) -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        id,
        30,
        1,
        [cx, cy],
        [0.068, 0.072],
        18,
        [1.0, 1.0, 1.0, 1.0],
        [0.92, 0.95, 0.99, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.7,
            breath_scale: 0.45,
            blink_weight: blink_sign,
            pivot: [cx, cy],
            ..Default::default()
        };
    }
    layer
}

fn build_pupil(id: &str, cx: f32, cy: f32, blink_sign: f32) -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        id,
        35,
        1,
        [cx, cy],
        [0.038, 0.048],
        16,
        [0.24, 0.52, 0.94, 1.0],
        [0.10, 0.18, 0.38, 1.0],
    );
    for w in &mut layer.weights {
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.95,
            breath_scale: 0.45,
            blink_weight: blink_sign,
            pivot: [cx, cy + 0.005],
            ..Default::default()
        };
    }
    layer
}

fn build_mouth() -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        "mouth",
        40,
        1,
        [0.0, -0.025],
        [0.062, 0.024],
        16,
        [0.86, 0.32, 0.40, 1.0],
        [0.72, 0.22, 0.32, 1.0],
    );
    for (v, w) in layer.rest_vertices.iter().zip(layer.weights.iter_mut()) {
        let lower_lip = if v.position[1] < -0.025 { -1.0 } else { 0.25 };
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.72,
            breath_scale: 0.45,
            mouth_weight: lower_lip,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

fn build_front_bangs() -> MeshLayer2D {
    let mut layer = make_ellipse_layer(
        "front_bangs",
        50,
        0,
        [0.0, 0.35],
        [0.37, 0.20],
        24,
        [0.30, 0.37, 0.62, 1.0],
        [0.19, 0.23, 0.42, 1.0],
    );
    for (v, w) in layer.rest_vertices.iter().zip(layer.weights.iter_mut()) {
        let tip = (0.42 - v.position[1]).clamp(0.0, 0.35) / 0.35;
        *w = DeformWeight {
            head_follow: 1.0,
            depth_parallax: 0.85,
            breath_scale: 0.45,
            sway_weight: 0.55 * tip,
            pivot: NECK_PIVOT,
            ..Default::default()
        };
    }
    layer
}

#[allow(clippy::too_many_arguments)]
fn make_ellipse_layer(
    id: &str,
    z_order: i32,
    material_id: u32,
    center: [f32; 2],
    radius: [f32; 2],
    segments: usize,
    center_color: [f32; 4],
    edge_color: [f32; 4],
) -> MeshLayer2D {
    let mut rest_vertices = Vec::with_capacity(segments + 1);
    let mut indices = Vec::with_capacity(segments * 3);

    rest_vertices.push(Vertex2D {
        position: center,
        uv: [0.5, 0.5],
        normal: [0.0, 0.0, 1.0],
        color: center_color,
    });

    for i in 0..segments {
        let theta = (i as f32 / segments as f32) * TAU;
        let (s, c) = theta.sin_cos();
        rest_vertices.push(Vertex2D {
            position: [center[0] + c * radius[0], center[1] + s * radius[1]],
            uv: [0.5 + 0.5 * c, 0.5 - 0.5 * s],
            // Smooth dome normal along silhouette gives crisp 2D directional + rim lighting.
            normal: normalize3([c * 0.68, s * 0.68, 0.74]),
            color: edge_color,
        });
    }

    for i in 0..segments {
        let current = (i + 1) as u16;
        let next = ((i + 1) % segments + 1) as u16;
        indices.extend_from_slice(&[0, current, next]);
    }

    let weights = vec![DeformWeight::default(); rest_vertices.len()];
    MeshLayer2D {
        id: id.to_owned(),
        z_order,
        material_id,
        opacity: 1.0,
        visible: true,
        rest_vertices,
        weights,
        indices,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_trapezoid_layer(
    id: &str,
    z_order: i32,
    material_id: u32,
    bl: [f32; 2],
    br: [f32; 2],
    tr: [f32; 2],
    tl: [f32; 2],
    bottom_color: [f32; 4],
    top_color: [f32; 4],
) -> MeshLayer2D {
    let rest_vertices = vec![
        Vertex2D {
            position: bl,
            uv: [0.0, 1.0],
            normal: normalize3([-0.45, -0.15, 0.88]),
            color: bottom_color,
        },
        Vertex2D {
            position: br,
            uv: [1.0, 1.0],
            normal: normalize3([0.45, -0.15, 0.88]),
            color: bottom_color,
        },
        Vertex2D {
            position: tr,
            uv: [1.0, 0.0],
            normal: normalize3([0.38, 0.20, 0.90]),
            color: top_color,
        },
        Vertex2D {
            position: tl,
            uv: [0.0, 0.0],
            normal: normalize3([-0.38, 0.20, 0.90]),
            color: top_color,
        },
    ];
    let weights = vec![DeformWeight::default(); 4];
    MeshLayer2D {
        id: id.to_owned(),
        z_order,
        material_id,
        opacity: 1.0,
        visible: true,
        rest_vertices,
        weights,
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}
