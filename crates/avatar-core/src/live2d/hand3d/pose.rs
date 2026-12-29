//! 16-bone 3D hand forward kinematics, LBS skinning, anime gesture pose library,
//! and smooth per-finger staggered gesture animator.
use super::mesh::{HAND_BONE_COUNT, Hand3DMesh};

/// Joint curl & splay angles (radians) for one 3-phalanx finger.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FingerPose {
    /// Knuckle (MCP) flexion into palm (`0` = straight, `+1.5` = curled into palm).
    pub mcp: f32,
    /// Middle joint (PIP) flexion (`0` = straight, `+1.7` = curled).
    pub pip: f32,
    /// Tip joint (DIP) flexion (`0` = straight, `+1.2` = curled).
    pub dip: f32,
    /// Lateral spread away from middle finger (`+` = splay outward, `-` = close).
    pub spread: f32,
}

impl FingerPose {
    pub const fn new(mcp: f32, pip: f32, dip: f32, spread: f32) -> Self {
        Self {
            mcp,
            pip,
            dip,
            spread,
        }
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            mcp: self.mcp + (other.mcp - self.mcp) * t,
            pip: self.pip + (other.pip - self.pip) * t,
            dip: self.dip + (other.dip - self.dip) * t,
            spread: self.spread + (other.spread - self.spread) * t,
        }
    }
}

/// Complete 16-bone 3D hand pose (palm 3D orientation + 5 fingers).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hand3DPose {
    /// Rotation about hand's longitudinal axis (`+Y`): turns palm inward/outward (pronation/supination).
    pub palm_roll: f32,
    /// Fore/aft palm tilt toward/away from camera (`+` tilts fingertips toward viewer).
    pub palm_pitch: f32,
    /// Subtle lateral radial/ulnar wrist bend in the palm plane.
    pub palm_yaw: f32,
    /// `[thumb, index, middle, ring, pinky]`.
    pub fingers: [FingerPose; 5],
}

impl Hand3DPose {
    /// 0: Natural relaxed anime resting hand (slender 3/4 side-profile when hanging,
    /// thumb softly tucked downward, closely-nested gentle finger cascade).
    pub fn rest() -> Self {
        Self {
            palm_roll: -0.22, // gentle inward 3/4 turn when lifted; hanging arms roll to -1.84 in animator
            palm_pitch: 0.06,
            palm_yaw: -0.05,
            fingers: [
                FingerPose::new(0.22, 0.26, 0.18, -0.34), // thumb relaxed downward along inner palm
                FingerPose::new(0.18, 0.26, 0.18, -0.04), // index gracefully leading
                FingerPose::new(0.28, 0.38, 0.24, -0.02), // middle softly cascading past index
                FingerPose::new(0.40, 0.48, 0.30, 0.02),  // ring tucked behind middle
                FingerPose::new(0.52, 0.56, 0.36, 0.05),  // pinky delicately tucked behind ring
            ],
        }
    }

    /// 1: Expressive open waving hand (palm facing viewer, fingers gracefully open & slightly curved).
    pub fn open() -> Self {
        Self {
            palm_roll: 0.08, // palm faces viewer cleanly!
            palm_pitch: 0.10,
            palm_yaw: 0.0,
            fingers: [
                FingerPose::new(0.10, 0.08, 0.06, 0.26),  // thumb open
                FingerPose::new(0.06, 0.08, 0.05, 0.16),  // index splayed
                FingerPose::new(0.08, 0.10, 0.06, 0.02),  // middle
                FingerPose::new(0.11, 0.13, 0.08, -0.10), // ring splayed
                FingerPose::new(0.15, 0.16, 0.10, -0.22), // pinky splayed
            ],
        }
    }

    /// 2: Elegant pointing hand (index straight, other 3 curled, thumb tucked softly).
    pub fn point() -> Self {
        Self {
            palm_roll: 0.26,
            palm_pitch: 0.14,
            palm_yaw: 0.0,
            fingers: [
                FingerPose::new(0.75, 0.65, 0.42, -0.28), // thumb tucked over middle
                FingerPose::new(0.04, 0.04, 0.02, 0.04),  // index straight
                FingerPose::new(1.38, 1.48, 0.85, -0.04), // middle curled
                FingerPose::new(1.44, 1.52, 0.90, -0.05), // ring curled
                FingerPose::new(1.48, 1.54, 0.92, -0.06), // pinky curled
            ],
        }
    }

    /// 3: Soft anime fist (all 4 fingers curled into palm, thumb wrapped over front).
    pub fn fist() -> Self {
        Self {
            palm_roll: 0.18,
            palm_pitch: 0.12,
            palm_yaw: 0.0,
            fingers: [
                FingerPose::new(0.88, 0.82, 0.55, -0.34), // thumb wrapped across index/middle
                FingerPose::new(1.46, 1.58, 0.95, 0.02),
                FingerPose::new(1.50, 1.62, 0.98, 0.00),
                FingerPose::new(1.52, 1.62, 0.98, -0.02),
                FingerPose::new(1.54, 1.60, 0.96, -0.04),
            ],
        }
    }

    /// 4: Crisp anime V-sign / Peace (index & middle open V, ring & pinky curled, palm toward viewer).
    pub fn peace() -> Self {
        Self {
            palm_roll: 0.04,
            palm_pitch: 0.08,
            palm_yaw: 0.0,
            fingers: [
                FingerPose::new(0.82, 0.72, 0.45, -0.32), // thumb holds ring/pinky
                FingerPose::new(0.05, 0.06, 0.04, 0.24),  // index open V
                FingerPose::new(0.06, 0.07, 0.04, -0.18), // middle open V
                FingerPose::new(1.46, 1.56, 0.92, -0.06), // ring curled
                FingerPose::new(1.50, 1.58, 0.94, -0.08), // pinky curled
            ],
        }
    }

    // Opposing palms face inward, with spread thumbs and curved index fingers.
    pub fn half_heart() -> Self {
        Self {
            palm_roll: 1.06,
            palm_pitch: 0.,
            palm_yaw: 0.,
            fingers: [
                FingerPose::new(0.28, 0.12, 0.06, 0.96),
                FingerPose::new(0.48, 1.02, 0.81, 0.06),
                FingerPose::new(0.62, 1.04, 0.84, 0.02),
                FingerPose::new(0.74, 1.08, 0.9, -0.02),
                FingerPose::new(0.88, 1.12, 0.94, -0.04),
            ],
        }
    }

    pub fn from_gesture_id(gesture: u8) -> Self {
        match gesture {
            1 => Self::open(),
            2 => Self::point(),
            3 => Self::fist(),
            4 => Self::peace(),
            5 => Self::half_heart(),
            _ => Self::rest(),
        }
    }
}

/// Stateful per-hand smooth gesture animator with cascading finger stagger
/// and automatic palm orientation matching arm lift & wrist twist.
#[derive(Debug, Clone)]
pub struct Hand3DAnimator {
    current: Hand3DPose,
    initialized: bool,
    elapsed: f32,
}

impl Default for Hand3DAnimator {
    fn default() -> Self {
        Self {
            current: Hand3DPose::rest(),
            initialized: false,
            elapsed: 0.0,
        }
    }
}

impl Hand3DAnimator {
    pub fn reset(&mut self) {
        self.initialized = false;
        self.elapsed = 0.0;
    }

    /// Advances smooth per-finger pose blending toward `gesture` (`0..=5`),
    /// adjusting palm roll naturally with forearm orientation (`dir_y`), `arm_lift`, and `wrist_twist`.
    ///
    /// - Hanging down (`dir_y ≈ +1`): forearm pronates so the back of the hand faces 3/4 forward,
    ///   palms face inward toward the thighs, and both thumbs sit naturally on the INNER side.
    /// - Lifted up (`dir_y ≈ -1`): forearm supinates smoothly through palm-inward to palm-forward
    ///   so waving / peace gestures face the camera with both thumbs staying on the INNER side.
    pub fn step(
        &mut self,
        dt: f32,
        gesture: f32,
        arm_lift: f32,
        wrist_twist: f32,
        dir_y: f32,
    ) -> Hand3DPose {
        let dt = dt.clamp(0.0, 0.05);
        self.elapsed += dt;
        let g = gesture.round().clamp(0.0, 5.0) as u8;
        let mut target = Hand3DPose::from_gesture_id(g);

        let lift = arm_lift.clamp(0.0, 1.0);
        // Smoothstep from lifted (`dir_y <= -0.15` -> 0.0) to hanging down (`dir_y >= 0.70` -> 1.0).
        let ht = ((dir_y + 0.15) / 0.85).clamp(0.0, 1.0);
        let hang = ht * ht * (3.0 - 2.0 * ht);
        let hang_roll = if g == 0 {
            -1.84 // -105°: slender anime 3/4 side-profile matching static hanging hand (palm inward)
        } else {
            -1.95 // -112°: active gesture while lowered keeps thumb anatomically inner
        };
        target.palm_roll = target.palm_roll + (hang_roll - target.palm_roll) * hang;
        target.palm_roll += wrist_twist.clamp(-1.0, 1.0) * 0.24;
        target.palm_pitch += lift * 0.10;
        if g == 0 {
            // Subtle natural inward drape of fingertips toward thigh when hanging relaxed
            target.palm_yaw = -0.06 * hang;
        }

        // Subtle idle finger breathing micro-curl so the hand feels alive.
        let breath = (self.elapsed * 1.9).sin() * 0.035;
        for (i, f) in target.fingers.iter_mut().enumerate() {
            let phase = ((self.elapsed * 1.9 - i as f32 * 0.35).sin()) * 0.025;
            f.mcp = (f.mcp + breath * 0.5 + phase).max(0.0);
            f.pip = (f.pip + breath * 0.7 + phase).max(0.0);
        }

        if !self.initialized || dt <= 1e-6 {
            self.current = target;
            self.initialized = true;
            return self.current;
        }

        // Smooth exponential follow with per-finger cascading stagger (index leads, pinky trails).
        let palm_k = 1.0 - (-dt * 12.0).exp();
        self.current.palm_roll += (target.palm_roll - self.current.palm_roll) * palm_k;
        self.current.palm_pitch += (target.palm_pitch - self.current.palm_pitch) * palm_k;
        self.current.palm_yaw += (target.palm_yaw - self.current.palm_yaw) * palm_k;

        let finger_rates = [15.0f32, 16.5, 14.5, 12.5, 11.0];
        for (i, &rate) in finger_rates.iter().enumerate() {
            let k = 1.0 - (-dt * rate).exp();
            self.current.fingers[i] = self.current.fingers[i].lerp(target.fingers[i], k);
        }
        self.current
    }
}

/// Skinned 3D hand vertex ready for GPU surface pass upload.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SkinnedHand3DVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub axis: f32,
    pub material: f32,
}

#[derive(Clone, Copy)]
struct Mat34 {
    /// 3x3 rotation matrix columns `c0, c1, c2` + translation `t`.
    c0: [f32; 3],
    c1: [f32; 3],
    c2: [f32; 3],
    t: [f32; 3],
}

impl Mat34 {
    fn from_rot(r: [[f32; 3]; 3], t: [f32; 3]) -> Self {
        Self {
            c0: [r[0][0], r[1][0], r[2][0]],
            c1: [r[0][1], r[1][1], r[2][1]],
            c2: [r[0][2], r[1][2], r[2][2]],
            t,
        }
    }

    #[inline]
    fn transform_point(self, p: [f32; 3]) -> [f32; 3] {
        [
            self.c0[0] * p[0] + self.c1[0] * p[1] + self.c2[0] * p[2] + self.t[0],
            self.c0[1] * p[0] + self.c1[1] * p[1] + self.c2[1] * p[2] + self.t[1],
            self.c0[2] * p[0] + self.c1[2] * p[1] + self.c2[2] * p[2] + self.t[2],
        ]
    }

    #[inline]
    fn transform_dir(self, v: [f32; 3]) -> [f32; 3] {
        [
            self.c0[0] * v[0] + self.c1[0] * v[1] + self.c2[0] * v[2],
            self.c0[1] * v[0] + self.c1[1] * v[1] + self.c2[1] * v[2],
            self.c0[2] * v[0] + self.c1[2] * v[1] + self.c2[2] * v[2],
        ]
    }
}

fn mat3_mul(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut out = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

fn rot_x(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn rot_y(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_z(a: f32) -> [[f32; 3]; 3] {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

fn rot_axis(axis: [f32; 3], angle: f32) -> [[f32; 3]; 3] {
    let l = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2])
        .sqrt()
        .max(1e-6);
    let (x, y, z) = (axis[0] / l, axis[1] / l, axis[2] / l);
    let (s, c) = angle.sin_cos();
    let omc = 1.0 - c;
    [
        [c + x * x * omc, x * y * omc - z * s, x * z * omc + y * s],
        [y * x * omc + z * s, c + y * y * omc, y * z * omc - x * s],
        [z * x * omc - y * s, z * y * omc + x * s, c + z * z * omc],
    ]
}

fn mat3_vec(m: [[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

/// Evaluates 16-bone forward kinematics and skins `mesh` into `out` in hand-local space.
/// Returns the tight `[min_x, min_y, max_x, max_y]` XY bounding box of the skinned vertices.
pub fn evaluate_hand_3d(
    mesh: &Hand3DMesh,
    pose: &Hand3DPose,
    out: &mut Vec<SkinnedHand3DVertex>,
) -> [f32; 4] {
    let sx = mesh.side.thumb_sign();

    // 1. Palm root transform (bone 0)
    // Mirror roll & yaw cleanly for Left vs Right hand so both sides turn inward symmetrically.
    let palm_rot = mat3_mul(
        rot_z(pose.palm_yaw * sx),
        mat3_mul(rot_y(pose.palm_roll * sx), rot_x(pose.palm_pitch)),
    );

    let mut world_rot = [[[0.0f32; 3]; 3]; HAND_BONE_COUNT];
    let mut world_pos = [[0.0f32; 3]; HAND_BONE_COUNT];
    world_rot[0] = palm_rot;
    world_pos[0] = [0.0, 0.0, 0.0];

    // 2. Five 3-phalanx finger chains
    for (f, fp) in pose.fingers.iter().enumerate() {
        let b0 = 1 + f * 3;
        let b1 = b0 + 1;
        let b2 = b0 + 2;

        // Thumb folds across the front (`+Z`) of the palm toward `-sx` (natural opposition);
        // the 4 fingers curl around `+X` directly into the `+Z` palm.
        let (curl_axis, spread_axis) = if f == 0 {
            ([0.40, -0.85 * sx, 0.25 * sx], [0.0, 0.0, -sx])
        } else {
            ([1.0, 0.0, 0.0], [0.0, 0.0, -sx])
        };

        // MCP (proximal)
        let r_mcp = mat3_mul(rot_axis(spread_axis, fp.spread), rot_axis(curl_axis, fp.mcp));
        world_rot[b0] = mat3_mul(world_rot[0], r_mcp);
        world_pos[b0] = mat3_vec(world_rot[0], mesh.joints[b0]);

        // PIP (middle)
        let d01 = [
            mesh.joints[b1][0] - mesh.joints[b0][0],
            mesh.joints[b1][1] - mesh.joints[b0][1],
            mesh.joints[b1][2] - mesh.joints[b0][2],
        ];
        let p01 = mat3_vec(world_rot[b0], d01);
        world_pos[b1] = [
            world_pos[b0][0] + p01[0],
            world_pos[b0][1] + p01[1],
            world_pos[b0][2] + p01[2],
        ];
        world_rot[b1] = mat3_mul(world_rot[b0], rot_axis(curl_axis, fp.pip));

        // DIP (distal)
        let d12 = [
            mesh.joints[b2][0] - mesh.joints[b1][0],
            mesh.joints[b2][1] - mesh.joints[b1][1],
            mesh.joints[b2][2] - mesh.joints[b1][2],
        ];
        let p12 = mat3_vec(world_rot[b1], d12);
        world_pos[b2] = [
            world_pos[b1][0] + p12[0],
            world_pos[b1][1] + p12[1],
            world_pos[b1][2] + p12[2],
        ];
        world_rot[b2] = mat3_mul(world_rot[b1], rot_axis(curl_axis, fp.dip));
    }

    // 3. Build skinning matrices: `M_i(p) = world_pos[i] + world_rot[i] * (p - rest_joint[i])`
    let mut skin_mats = [Mat34::from_rot([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]], [0.; 3]);
        HAND_BONE_COUNT];
    for i in 0..HAND_BONE_COUNT {
        let rj = mat3_vec(world_rot[i], mesh.joints[i]);
        let t = [
            world_pos[i][0] - rj[0],
            world_pos[i][1] - rj[1],
            world_pos[i][2] - rj[2],
        ];
        skin_mats[i] = Mat34::from_rot(world_rot[i], t);
    }

    // 4. Skin all vertices (4-bone LBS) and compute tight XY bounds
    out.clear();
    out.reserve(mesh.vertices.len());
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    for v in &mesh.vertices {
        let mut pos = [0.0f32; 3];
        let mut nrm = [0.0f32; 3];
        for (&bi, &w) in v.bones.iter().zip(&v.weights) {
            if w <= 0.0 {
                continue;
            }
            let m = skin_mats[bi as usize];
            let tp = m.transform_point(v.position);
            let tn = m.transform_dir(v.normal);
            pos[0] += w * tp[0];
            pos[1] += w * tp[1];
            pos[2] += w * tp[2];
            nrm[0] += w * tn[0];
            nrm[1] += w * tn[1];
            nrm[2] += w * tn[2];
        }
        let nl = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2])
            .sqrt()
            .max(1e-6);
        nrm = [nrm[0] / nl, nrm[1] / nl, nrm[2] / nl];
        min_x = min_x.min(pos[0]);
        min_y = min_y.min(pos[1]);
        max_x = max_x.max(pos[0]);
        max_y = max_y.max(pos[1]);
        out.push(SkinnedHand3DVertex {
            position: pos,
            normal: nrm,
            axis: v.axis,
            material: v.material,
        });
    }
    [min_x, min_y, max_x, max_y]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::hand3d::{Hand3DSide, build_anime_hand_mesh};

    #[test]
    fn anime_hand_mesh_is_valid_mirrored_and_skins_all_five_gestures() {
        for side in [Hand3DSide::Right, Hand3DSide::Left] {
            let mesh = build_anime_hand_mesh(side);
            assert!(mesh.vertices.len() > 400);
            assert!(mesh.indices.len() > 1200);
            for v in &mesh.vertices {
                let sum: f32 = v.weights.iter().sum();
                assert!((sum - 1.0).abs() < 1e-4, "weights must sum to 1, got {sum}");
                assert!(v.bones.iter().all(|&b| (b as usize) < HAND_BONE_COUNT));
            }
            let mut out = Vec::new();
            let mut bounds_open = [0.0; 4];
            let mut bounds_fist = [0.0; 4];
            for g in 0..=4u8 {
                let pose = Hand3DPose::from_gesture_id(g);
                let b = evaluate_hand_3d(&mesh, &pose, &mut out);
                assert_eq!(out.len(), mesh.vertices.len());
                assert!(b.iter().all(|x| x.is_finite()));
                assert!(out.iter().all(|v| v.position.iter().all(|x| x.is_finite())));
                if g == 1 {
                    bounds_open = b;
                } else if g == 3 {
                    bounds_fist = b;
                }
            }
            // A closed fist must curl fingers significantly shorter in Y than an open hand.
            assert!(
                bounds_fist[3] < bounds_open[3] - 0.25,
                "fist max_y ({}) should be shorter than open hand max_y ({})",
                bounds_fist[3],
                bounds_open[3]
            );
        }
    }

    #[test]
    fn animator_smoothly_blends_between_gestures_with_stagger() {
        let mut anim = Hand3DAnimator::default();
        let p0 = anim.step(1.0 / 60.0, 0.0, 0.0, 0.0, 1.0);
        let p_mid = anim.step(0.08, 3.0, 0.6, 0.2, -0.8);
        // Should move partway toward Fist (not snap instantly to 1.46 in 80ms)
        assert!(p_mid.fingers[1].mcp > p0.fingers[1].mcp + 0.2);
        assert!(p_mid.fingers[1].mcp < 1.45);
        // Index leads pinky during gesture transition
        assert!(p_mid.fingers[1].mcp > p_mid.fingers[4].mcp - 0.1);
    }

    #[test]
    fn thumb_opposes_in_front_of_palm_and_stays_inner_both_hanging_and_lifted() {
        for side in [Hand3DSide::Right, Hand3DSide::Left] {
            let sx = side.thumb_sign();
            let mesh = build_anime_hand_mesh(side);
            let mut out = Vec::new();

            // 1. Peace sign: curled thumb must fold IN FRONT of palm (+Z) and inward toward center.
            evaluate_hand_3d(&mesh, &Hand3DPose::peace(), &mut out);
            let thumb_tip_verts: Vec<[f32; 3]> = mesh
                .vertices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.bones[0] == 3 && v.weights[0] > 0.7)
                .map(|(i, _)| out[i].position)
                .collect();
            assert!(!thumb_tip_verts.is_empty());
            let avg_z = thumb_tip_verts.iter().map(|p| p[2]).sum::<f32>()
                / thumb_tip_verts.len() as f32;
            assert!(
                avg_z > 0.06,
                "peace thumb tip must fold in front of palm (+Z), got z={avg_z} for {side:?}"
            );

            // 2. Hanging down (`dir = [0, 1]`): Right thumb must point +X_canvas (inner toward thigh),
            //    Left thumb must point -X_canvas (inner toward thigh).
            let mut anim = Hand3DAnimator::default();
            let hang_pose = anim.step(1.0 / 60.0, 0.0, 0.0, 0.0, 1.0);
            evaluate_hand_3d(&mesh, &hang_pose, &mut out);
            let thumb_avg_lx = mesh
                .vertices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.bones[0] == 2 || v.bones[0] == 3)
                .map(|(i, _)| out[i].position[0])
                .sum::<f32>()
                / mesh
                    .vertices
                    .iter()
                    .filter(|v| v.bones[0] == 2 || v.bones[0] == 3)
                    .count() as f32;
            // Canvas projection for dir = [0, 1] has perp = [-1, 0], so canvas dx = -lx.
            let canvas_dx_hang = -thumb_avg_lx;
            assert!(
                canvas_dx_hang * sx > 0.05,
                "hanging {side:?} thumb must be on inner side (canvas_dx * sx > 0), got {canvas_dx_hang}"
            );

            // 3. Lifted up (`dir = [0, -1]`): perp = [+1, 0], so canvas dx = +lx;
            //    Right thumb (+sx) still inner (+canvas_x), Left thumb (-sx) still inner (-canvas_x).
            let mut anim_up = Hand3DAnimator::default();
            let up_pose = anim_up.step(1.0 / 60.0, 4.0, 0.7, 0.0, -1.0);
            evaluate_hand_3d(&mesh, &up_pose, &mut out);
            let thumb_base_lx = mesh
                .vertices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.bones[0] == 1 && v.weights[0] > 0.5)
                .map(|(i, _)| out[i].position[0])
                .sum::<f32>()
                / mesh
                    .vertices
                    .iter()
                    .filter(|v| v.bones[0] == 1 && v.weights[0] > 0.5)
                    .count() as f32;
            let canvas_dx_up = thumb_base_lx;
            assert!(
                canvas_dx_up * sx > 0.05,
                "lifted {side:?} thumb must stay on inner side (canvas_dx * sx > 0), got {canvas_dx_up}"
            );
        }
    }
}
