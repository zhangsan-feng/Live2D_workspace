//! Sculpted procedural 16-bone 3D anime hand mesh (1 palm + 5 fingers × 3 phalanges).
//!
//! Local coordinates (normalized so wrist = `y=0.0`, middle fingertip = `y=1.0`):
//! - `+Y`: wrist -> fingertips
//! - `+Z`: palm front (toward camera)
//! - Right hand: `+X` toward thumb (inner when waving, outer when hanging palm-forward)
//! - Left hand: mirrored across X (`-X` toward thumb)
use std::f32::consts::TAU;

/// 1 palm bone (`0`) + 5 fingers × 3 phalanges (`1..=15`).
pub const HAND_BONE_COUNT: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hand3DSide {
    Right = 0,
    Left = 1,
}

impl Hand3DSide {
    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    /// `+1.0` for Right hand (thumb on `+X`), `-1.0` for Left hand (thumb on `-X`).
    #[inline]
    pub fn thumb_sign(self) -> f32 {
        match self {
            Self::Right => 1.0,
            Self::Left => -1.0,
        }
    }
}

/// Bind-pose vertex of the procedural 3D anime hand mesh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hand3DVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub bones: [u8; 4],
    pub weights: [f32; 4],
    /// Normalized distance from wrist base (`0.0` at wrist cuff -> `1.0` at fingertip)
    /// used to feather the wrist edge seamlessly into the 2D forearm.
    pub axis: f32,
    /// `0.0` = skin, `1.0` = subtle dorsal fingernail / knuckle highlight.
    pub material: f32,
}

/// Bind-pose 16-bone hand skeleton joint layout (in normalized hand units).
#[derive(Debug, Clone)]
pub struct Hand3DMesh {
    pub side: Hand3DSide,
    /// Joint rest positions (`[0]` = wrist `[0,0,0]`, `[1..=15]` = 5×3 finger joints).
    pub joints: [[f32; 3]; HAND_BONE_COUNT],
    /// Rest bone parent index (`None` for palm `0`).
    pub parents: [Option<usize>; HAND_BONE_COUNT],
    /// Rest tip position of each finger's distal phalanx (for unit-length reference).
    pub finger_tips: [[f32; 3]; 5],
    pub vertices: Vec<Hand3DVertex>,
    pub indices: Vec<u32>,
}

struct FingerSpec {
    base: [f32; 3],
    /// Unit rest direction in right-hand space (thumb on `+X`).
    dir: [f32; 3],
    /// Lengths of `[proximal, middle, distal]` phalanges.
    lens: [f32; 3],
    /// Base radius at MCP and tip radius at fingertip.
    r_base: f32,
    r_tip: f32,
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn mul3(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// Builds a sculpted, slender anime hand mesh with 16 bones (1 palm + 5×3 phalanges).
pub fn build_anime_hand_mesh(side: Hand3DSide) -> Hand3DMesh {
    let sx = side.thumb_sign();

    let finger_specs = [
        // 0: Thumb (angled softly forward in natural opposition plane)
        FingerSpec {
            base: [0.128 * sx, 0.155, 0.032],
            dir: normalize3([0.52 * sx, 0.82, 0.22]),
            lens: [0.150, 0.130, 0.100],
            r_base: 0.052,
            r_tip: 0.035,
        },
        // 1: Index
        FingerSpec {
            base: [0.120 * sx, 0.455, 0.004],
            dir: normalize3([0.05 * sx, 0.998, 0.0]),
            lens: [0.205, 0.135, 0.105],
            r_base: 0.043,
            r_tip: 0.029,
        },
        // 2: Middle (longest, reaches y ≈ 0.98)
        FingerSpec {
            base: [0.038 * sx, 0.472, 0.002],
            dir: normalize3([0.008 * sx, 0.999, 0.0]),
            lens: [0.225, 0.150, 0.115],
            r_base: 0.044,
            r_tip: 0.030,
        },
        // 3: Ring
        FingerSpec {
            base: [-0.046 * sx, 0.455, -0.004],
            dir: normalize3([-0.03 * sx, 0.999, 0.0]),
            lens: [0.205, 0.138, 0.105],
            r_base: 0.041,
            r_tip: 0.028,
        },
        // 4: Pinky
        FingerSpec {
            base: [-0.122 * sx, 0.425, -0.010],
            dir: normalize3([-0.07 * sx, 0.997, 0.0]),
            lens: [0.155, 0.105, 0.088],
            r_base: 0.037,
            r_tip: 0.025,
        },
    ];

    let mut joints = [[0.0f32; 3]; HAND_BONE_COUNT];
    let mut parents = [None; HAND_BONE_COUNT];
    let mut finger_tips = [[0.0f32; 3]; 5];

    for (f, spec) in finger_specs.iter().enumerate() {
        let b0 = 1 + f * 3;
        let b1 = b0 + 1;
        let b2 = b0 + 2;
        joints[b0] = spec.base;
        joints[b1] = add3(joints[b0], mul3(spec.dir, spec.lens[0]));
        joints[b2] = add3(joints[b1], mul3(spec.dir, spec.lens[1]));
        finger_tips[f] = add3(joints[b2], mul3(spec.dir, spec.lens[2]));
        parents[b0] = Some(0);
        parents[b1] = Some(b0);
        parents[b2] = Some(b1);
    }

    let mut vertices = Vec::with_capacity(1100);
    let mut indices = Vec::with_capacity(3200);

    // 1. Sculpted slender anime wrist + palm loft (smooth transition from wrist cuff into palm)
    let palm_rings: [(f32, f32, f32, f32, f32); 8] = [
        // (y, rx, rz, x_shift, axis)
        (-0.08, 0.118, 0.072, 0.000, 0.00),
        (0.00, 0.126, 0.075, 0.000, 0.06),
        (0.09, 0.144, 0.080, 0.008, 0.14),
        (0.19, 0.170, 0.083, 0.012, 0.24),
        (0.30, 0.180, 0.078, 0.008, 0.34),
        (0.40, 0.182, 0.068, 0.002, 0.43),
        (0.46, 0.168, 0.054, 0.000, 0.47),
        (0.485, 0.136, 0.026, 0.000, 0.49),
    ];
    let radial = 18usize;
    let palm_base_v = vertices.len() as u32;
    for &(y, rx, rz, x_shift, axis) in &palm_rings {
        for r in 0..radial {
            let theta = (r as f32 / radial as f32) * TAU;
            let (st, ct) = theta.sin_cos();
            // Subtle super-ellipse flattening for palm front/back + gentle thenar fullness
            let flat_z = st.signum() * st.abs().powf(0.86);
            let thenar = if ct * sx > 0.2 && st > 0.0 && y > 0.04 && y < 0.34 {
                let ty = 1.0 - ((y - 0.18) / 0.16).abs().min(1.0);
                0.026 * ty * (ct * sx).max(0.0) * st.max(0.0)
            } else {
                0.0
            };
            let px = x_shift * sx + rx * ct;
            let pz = rz * flat_z + thenar;
            let nx = ct / rx.max(0.02);
            let nz = st / rz.max(0.02);
            let ny = if y > 0.45 { 0.45 } else { 0.0 };
            // Subtle thumb-base blend on the thenar side so thumb movement pulls palm softly
            let thumb_w = if ct * sx > 0.45 && y > 0.08 && y < 0.34 {
                let ty = 1.0 - ((y - 0.19) / 0.14).abs().min(1.0);
                (0.28 * ty * (ct * sx - 0.45) / 0.55).clamp(0.0, 0.30)
            } else {
                0.0
            };
            let (bones, weights) = if thumb_w > 0.01 {
                ([0, 1, 0, 0], [1.0 - thumb_w, thumb_w, 0.0, 0.0])
            } else {
                ([0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
            };
            vertices.push(Hand3DVertex {
                position: [px, y, pz],
                normal: normalize3([nx, ny, nz]),
                bones,
                weights,
                axis,
                material: 0.0,
            });
        }
    }
    let ring_count = palm_rings.len();
    for ring in 0..(ring_count - 1) {
        let a = palm_base_v + (ring * radial) as u32;
        let b = palm_base_v + ((ring + 1) * radial) as u32;
        for r in 0..radial {
            let rn = (r + 1) % radial;
            let r0 = r as u32;
            let r1 = rn as u32;
            indices.extend_from_slice(&[a + r0, b + r0, b + r1, a + r0, b + r1, a + r1]);
        }
    }
    // Close top palm knuckle cap cleanly
    let top_center = vertices.len() as u32;
    vertices.push(Hand3DVertex {
        position: [0.0, 0.492, 0.0],
        normal: [0.0, 1.0, 0.0],
        bones: [0, 0, 0, 0],
        weights: [1.0, 0.0, 0.0, 0.0],
        axis: 0.50,
        material: 0.0,
    });
    let top_ring = palm_base_v + ((ring_count - 1) * radial) as u32;
    for r in 0..radial {
        let r0 = r as u32;
        let r1 = ((r + 1) % radial) as u32;
        indices.extend_from_slice(&[top_ring + r0, top_center, top_ring + r1]);
    }

    // 2. Five sculpted multi-ring fingers with smooth joint weight blending & rounded tips
    let f_radial = 10usize;
    let total_segs = 9usize; // 3 rings per phalanx + rounded dome tip
    for (f, spec) in finger_specs.iter().enumerate() {
        let b0 = (1 + f * 3) as u8;
        let b1 = b0 + 1;
        let b2 = b0 + 2;
        let l0 = spec.lens[0];
        let l1 = spec.lens[1];
        let l2 = spec.lens[2];
        let total_len = l0 + l1 + l2;

        // Orthonormal frame around finger direction
        let d = spec.dir;
        let ref_z = if d[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        let u_axis = normalize3(cross3(d, ref_z));
        let v_axis = normalize3(cross3(u_axis, d));

        let f_base_v = vertices.len() as u32;
        // Start slightly inside the palm (`-0.025`) so fingers root cleanly with zero gap
        let s_samples: [f32; 10] = [
            -0.025,
            l0 * 0.28,
            l0 * 0.68,
            l0,
            l0 + l1 * 0.45,
            l0 + l1,
            l0 + l1 + l2 * 0.45,
            l0 + l1 + l2 * 0.80,
            l0 + l1 + l2 * 0.94,
            total_len,
        ];
        let r_profile: [f32; 10] = [
            1.14, 1.00, 0.93, 0.90, 0.84, 0.81, 0.74, 0.66, 0.46, 0.16,
        ];

        for (ri, (&s, &rf)) in s_samples.iter().zip(&r_profile).enumerate() {
            let t_norm = (s / total_len).clamp(0.0, 1.0);
            let rad = (spec.r_base + (spec.r_tip - spec.r_base) * t_norm) * rf;
            let center = add3(spec.base, mul3(d, s));
            let axis = (0.42 + t_norm * 0.58).clamp(0.18, 1.0);
            let (bones, weights) = finger_weights(s, l0, l1, b0, b1, b2);

            for r in 0..f_radial {
                let theta = (r as f32 / f_radial as f32) * TAU;
                let (st, ct) = theta.sin_cos();
                // Slight oval profile (fingers slightly wider across than thick front-to-back)
                let rx = rad * 1.04;
                let rz = rad * 0.88;
                let offset = add3(mul3(u_axis, rx * ct), mul3(v_axis, rz * st));
                let pos = add3(center, offset);
                let mut n = add3(mul3(u_axis, ct / rx.max(1e-4)), mul3(v_axis, st / rz.max(1e-4)));
                if ri >= total_segs - 1 {
                    n = add3(normalize3(n), mul3(d, 0.9));
                }
                let normal = normalize3(n);
                // Subtle dorsal fingernail region on distal tip
                let mat = if ri >= 7 && normal[2] < -0.35 { 1.0 } else { 0.0 };
                vertices.push(Hand3DVertex {
                    position: pos,
                    normal,
                    bones,
                    weights,
                    axis,
                    material: mat,
                });
            }
        }

        let f_rings = s_samples.len();
        for ring in 0..(f_rings - 1) {
            let a = f_base_v + (ring * f_radial) as u32;
            let b = f_base_v + ((ring + 1) * f_radial) as u32;
            for r in 0..f_radial {
                let r0 = r as u32;
                let r1 = ((r + 1) % f_radial) as u32;
                indices.extend_from_slice(&[a + r0, b + r0, b + r1, a + r0, b + r1, a + r1]);
            }
        }
        // Rounded fingertip pole
        let tip_idx = vertices.len() as u32;
        vertices.push(Hand3DVertex {
            position: add3(spec.base, mul3(d, total_len + spec.r_tip * 0.25)),
            normal: d,
            bones: [b2, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
            axis: 1.0,
            material: 0.0,
        });
        let last_ring = f_base_v + ((f_rings - 1) * f_radial) as u32;
        for r in 0..f_radial {
            let r0 = r as u32;
            let r1 = ((r + 1) % f_radial) as u32;
            indices.extend_from_slice(&[last_ring + r0, tip_idx, last_ring + r1]);
        }
    }

    Hand3DMesh {
        side,
        joints,
        parents,
        finger_tips,
        vertices,
        indices,
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth two-bone skinning transition across Palm -> Proximal -> Middle -> Distal joints.
fn finger_weights(s: f32, l0: f32, l1: f32, b0: u8, b1: u8, b2: u8) -> ([u8; 4], [f32; 4]) {
    let blend_w = 0.032f32;
    if s < blend_w {
        let w = smoothstep(-0.025, blend_w, s);
        ([0, b0, 0, 0], [1.0 - w, w, 0.0, 0.0])
    } else if s < l0 - blend_w {
        ([b0, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    } else if s < l0 + blend_w {
        let w = smoothstep(l0 - blend_w, l0 + blend_w, s);
        ([b0, b1, 0, 0], [1.0 - w, w, 0.0, 0.0])
    } else if s < l0 + l1 - blend_w {
        ([b1, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    } else if s < l0 + l1 + blend_w {
        let w = smoothstep(l0 + l1 - blend_w, l0 + l1 + blend_w, s);
        ([b1, b2, 0, 0], [1.0 - w, w, 0.0, 0.0])
    } else {
        ([b2, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])
    }
}
