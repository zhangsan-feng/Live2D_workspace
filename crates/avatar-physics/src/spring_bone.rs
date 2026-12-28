//! 3D SpringBone solver and sphere colliders (reserved for 3D VRM / glTF avatars).

/// Spherical anti-clipping collider attached to a character body part (head, shoulders).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider3D {
    pub center: [f32; 3],
    pub radius: f32,
}

/// Configuration for a single 3D SpringBone segment (VRM SpringBone compatible).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringBoneConfig {
    pub stiffness: f32,
    pub drag: f32,
    pub gravity_power: f32,
    pub gravity_dir: [f32; 3],
    pub hit_radius: f32,
    pub bone_length: f32,
}

impl Default for SpringBoneConfig {
    fn default() -> Self {
        Self {
            stiffness: 1.2,
            drag: 0.4,
            gravity_power: 0.5,
            gravity_dir: [0.0, -1.0, 0.0],
            hit_radius: 0.04,
            bone_length: 0.12,
        }
    }
}

/// Runtime Verlet state of a 3D SpringBone tip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringBoneState {
    pub current_tail: [f32; 3],
    pub prev_tail: [f32; 3],
}

impl SpringBoneState {
    pub fn new(initial_tail: [f32; 3]) -> Self {
        Self {
            current_tail: initial_tail,
            prev_tail: initial_tail,
        }
    }

    /// Advances the 3D SpringBone tip with Verlet integration and sphere collision projection.
    pub fn step_fixed(
        &mut self,
        dt: f32,
        head_pos: [f32; 3],
        rest_dir: [f32; 3],
        cfg: &SpringBoneConfig,
        colliders: &[Collider3D],
    ) {
        let mut next = [0.0_f32; 3];
        for i in 0..3 {
            let inertia = (self.current_tail[i] - self.prev_tail[i]) * (1.0 - cfg.drag);
            let stiffness = rest_dir[i] * cfg.stiffness * dt;
            let external = cfg.gravity_dir[i] * cfg.gravity_power * dt;
            next[i] = self.current_tail[i] + inertia + stiffness + external;
        }

        // Enforce fixed bone length from head joint.
        next = constrain_length(head_pos, next, cfg.bone_length);

        // Push outside spherical colliders to avoid hair/clothing clipping.
        for col in colliders {
            let diff = [
                next[0] - col.center[0],
                next[1] - col.center[1],
                next[2] - col.center[2],
            ];
            let min_dist = col.radius + cfg.hit_radius;
            let dist_sq = diff[0] * diff[0] + diff[1] * diff[1] + diff[2] * diff[2];
            if dist_sq < min_dist * min_dist && dist_sq > 1e-10 {
                let dist = dist_sq.sqrt();
                let push = min_dist / dist;
                let pushed = [
                    col.center[0] + diff[0] * push,
                    col.center[1] + diff[1] * push,
                    col.center[2] + diff[2] * push,
                ];
                next = constrain_length(head_pos, pushed, cfg.bone_length);
            }
        }

        self.prev_tail = self.current_tail;
        self.current_tail = next;
    }
}

fn constrain_length(origin: [f32; 3], point: [f32; 3], length: f32) -> [f32; 3] {
    let d = [
        point[0] - origin[0],
        point[1] - origin[1],
        point[2] - origin[2],
    ];
    let len_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if len_sq <= 1e-12 {
        return [origin[0], origin[1] - length, origin[2]];
    }
    let scale = length / len_sq.sqrt();
    [
        origin[0] + d[0] * scale,
        origin[1] + d[1] * scale,
        origin[2] + d[2] * scale,
    ]
}
