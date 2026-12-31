//! Spine 4.2/4.3 world-space spring physics constraint ported from `zipzi-eval/src/physics.rs`.
//! Tracks real world-origin deltas with fixed-rate integration and substep lag interpolation
//! so hair, ribbons, sleeves, skirts, and soft-body bones ripple smoothly at any framerate.
use avatar_core::live2d::skeleton2d::*;
use std::collections::HashMap;

type V = [f64; 2];

#[inline]
fn len(v: V) -> f64 {
    v[0].hypot(v[1])
}

#[inline]
fn scaled2(v: V, s: f64) -> V {
    [v[0] * s, v[1] * s]
}

#[inline]
fn turn_rad(v: V, rad: f64) -> V {
    let (s, c) = rad.sin_cos();
    [c * v[0] - s * v[1], s * v[0] + c * v[1]]
}

#[inline]
fn wrap_rad64(a: f64) -> f64 {
    let mut r = a % std::f64::consts::TAU;
    if r > std::f64::consts::PI {
        r -= std::f64::consts::TAU;
    } else if r < -std::f64::consts::PI {
        r += std::f64::consts::TAU;
    }
    r
}

/// Interpolated spring displacement before applying the constraint's axis weights and mix.
#[derive(Debug, Clone, Copy, Default)]
pub struct BonePhysicsOffset {
    pub translation: V,
    pub angle: f64,
    pub strain: f64,
}

impl BonePhysicsOffset {
    fn origin(self, origin: V, c: &PhysicsConstraintConfig, mix: f64) -> V {
        [
            origin[0] + self.translation[0] * mix * f64::from(c.translation[0]),
            origin[1] + self.translation[1] * mix * f64::from(c.translation[1]),
        ]
    }

    pub fn apply(self, bone: &mut BoneTransform, rest_vec: Point, c: &PhysicsConstraintConfig, mix: f64) {
        let orig = [f64::from(bone.head[0]), f64::from(bone.head[1])];
        let next_origin = self.origin(orig, c, mix);
        bone.head = [next_origin[0] as f32, next_origin[1] as f32];

        let rest_axis = bone.rest_axis;
        let normal = [-rest_axis[1], rest_axis[0]];
        let [bx, by] = world_basis(*bone);
        let mut world_along = [
            f64::from(bx[0] * rest_axis[0] + by[0] * rest_axis[1]),
            f64::from(bx[1] * rest_axis[0] + by[1] * rest_axis[1]),
        ];
        let mut world_across = [
            f64::from(bx[0] * normal[0] + by[0] * normal[1]),
            f64::from(bx[1] * normal[0] + by[1] * normal[1]),
        ];

        let rot_rad = self.angle * mix;
        if rot_rad.abs() > 1e-9 && (c.rotate != 0.0 || c.shear != 0.0) {
            world_along = turn_rad(world_along, rot_rad * f64::from(c.rotate + c.shear));
            world_across = turn_rad(world_across, rot_rad * f64::from(c.rotate));
        }

        if c.scale > 0.0 && self.strain.abs() > 1e-9 {
            let factor = (1.0 + self.strain * mix * f64::from(c.scale)).clamp(0.4, 2.2);
            world_along = scaled2(world_along, factor);
            let y_factor = match c.scale_y {
                ScaleYMode::None => 1.0,
                ScaleYMode::Uniform => factor,
                ScaleYMode::Volume if factor.abs() < 0.7 => 4.0 - 3.67347 * factor.abs(),
                ScaleYMode::Volume => 1.0 / factor.abs(),
            };
            world_across = scaled2(world_across, y_factor);
        }

        // Reconstruct canvas-space 2x2 linear map from the updated bone-local axes.
        let wa = [world_along[0] as f32, world_along[1] as f32];
        let wc = [world_across[0] as f32, world_across[1] as f32];
        let map_canvas = |v: Point| add(mul(wa, dot(v, rest_axis)), mul(wc, dot(v, normal)));
        let lin = [map_canvas([1.0, 0.0]), map_canvas([0.0, 1.0])];
        bone.linear = Some(lin);
        bone.tail = add(
            bone.head,
            add(mul(lin[0], rest_vec[0]), mul(lin[1], rest_vec[1])),
        );
        let rest_ang = rest_axis[1].atan2(rest_axis[0]);
        bone.angle = wrap_rad(wa[1].atan2(wa[0]) - rest_ang);
    }
}

/// Persistent single-bone spring state matching `zipzi-eval/src/physics.rs::Spring`.
#[derive(Debug, Clone, Default)]
pub struct ZipziSpring {
    time: Option<f64>,
    skipped: bool,
    remainder: f64,
    anchor: V,
    center: V,
    tip: V,
    /// `[tx, ty, angle_rad, strain]`
    offset: [f64; 4],
    velocity: [f64; 4],
    lag: [f64; 4],
}

impl ZipziSpring {
    pub fn advance(
        &mut self,
        bone: &mut BoneTransform,
        rest_vec: Point,
        angle_limits: [f32; 2],
        c: &PhysicsConstraintConfig,
        mix: f64,
        wind: [f64; 2],
        gravity_dir: [f64; 2],
        time: f64,
    ) -> BonePhysicsOffset {
        let mut offset = BonePhysicsOffset::default();
        if self.skipped && self.time.is_some_and(|prev| time - prev > 1.0) {
            *self = Self::default();
        }
        self.skipped = false;

        let rest_len = f64::from(length(rest_vec).max(1.0));
        let bone_origin = [f64::from(bone.head[0]), f64::from(bone.head[1])];
        let world_along_f32 = bone.transform_vector(bone.rest_axis);
        let world_along = [f64::from(world_along_f32[0]), f64::from(world_along_f32[1])];

        let Some(previous) = self.time else {
            self.time = Some(time);
            self.center = bone_origin;
            self.anchor = bone_origin;
            self.tip = scaled2(world_along, rest_len);
            return offset;
        };

        let dt = (time - previous).clamp(0.0, 0.1);
        let h = 1.0 / f64::from(c.fps.clamp(15.0, 500.0));
        self.time = Some(time);

        let total = self.remainder + dt;
        let mut rest = total;
        let mut steps = 0u32;
        while rest >= h && steps < 12 {
            rest -= h;
            steps += 1;
        }
        if steps == 12 {
            rest = rest.min(h);
        }
        let old_lag = 1.0 - self.remainder / h;
        self.remainder = rest;
        let fraction = 1.0 - rest / h;

        let inertia = f64::from(c.inertia);
        let limit = f64::from(c.limit) * dt.max(1e-6);
        let displacement = |delta: f64| (delta * inertia).clamp(-limit, limit);
        let mass = f64::from(c.mass.max(1e-4));
        let damping = f64::from(c.damping.clamp(0.0, 0.9999)).powf(60.0 * h);
        let spring = f64::from(c.strength);
        let ref_scale = f64::from(c.reference_scale.max(1.0));
        let env = [
            wind[0] * f64::from(c.wind) + gravity_dir[0] * f64::from(c.gravity),
            wind[1] * f64::from(c.wind) + gravity_dir[1] * f64::from(c.gravity),
        ];

        let integrate = |idx: usize, force: f64, off: &mut [f64; 4], vel: &mut [f64; 4]| {
            vel[idx] += (force - spring * off[idx]) * h / mass;
            off[idx] += vel[idx] * h;
            vel[idx] *= damping;
        };

        for j in 0..2 {
            if c.translation[j] <= 0.0 {
                continue;
            }
            self.offset[j] += displacement(self.anchor[j] - bone_origin[j]);
            self.anchor[j] = bone_origin[j];
            let base = self.offset[j];
            let force = env[j] * ref_scale;
            for _ in 0..steps {
                integrate(j, force, &mut self.offset, &mut self.velocity);
            }
            if steps > 0 {
                self.lag[j] = self.offset[j] - base;
            }
            offset.translation[j] = self.offset[j] - self.lag[j] * fraction;
        }

        let rotational = c.rotate > 0.0 || c.shear > 0.0;
        let scale = c.scale > 0.0;
        let origin = offset.origin(bone_origin, c, mix);
        let dx = [
            (self.center[0] - origin[0]).clamp(-limit, limit),
            (self.center[1] - origin[1]).clamp(-limit, limit),
        ];
        self.center = origin;

        let base_angle = world_along[1].atan2(world_along[0]);
        let weight = f64::from(c.rotate + c.shear) * mix;
        let mut direction = base_angle;

        let min_ang = f64::from(angle_limits[0]).max(-1.4);
        let max_ang = f64::from(angle_limits[1]).min(1.4);
        if rotational {
            let previous_angle = (self.offset[2] - self.lag[2] * old_lag) * weight;
            let target = (dx[1] + self.tip[1]).atan2(dx[0] + self.tip[0]);
            self.offset[2] = (self.offset[2]
                + wrap_rad64(target - base_angle - previous_angle) * inertia)
                .clamp(min_ang, max_ang);
            direction += (self.offset[2] - self.lag[2] * old_lag) * weight;
        }

        if scale {
            let extent = rest_len * len(world_along)
                - if rotational {
                    0.0
                } else {
                    self.lag[3] * old_lag
                };
            if extent > 1e-4 {
                self.offset[3] = (self.offset[3]
                    + (dx[0] * direction.cos() + dx[1] * direction.sin()) * inertia / extent)
                    .clamp(-0.5, 0.5);
            }
        }

        let start = self.offset;
        for _ in 0..steps {
            let (sin, cos) = direction.sin_cos();
            if scale {
                let axial_force = env[0] * cos + env[1] * sin;
                integrate(3, axial_force, &mut self.offset, &mut self.velocity);
                self.offset[3] = self.offset[3].clamp(-0.5, 0.5);
            }
            if rotational {
                // Y-down tangent `(-sin, cos)` turns `+angle` from +X toward +Y.
                let torque = (-env[0] * sin + env[1] * cos) * rest_len / ref_scale;
                integrate(2, torque, &mut self.offset, &mut self.velocity);
                let clamped = self.offset[2].clamp(min_ang, max_ang);
                if clamped != self.offset[2] {
                    self.offset[2] = clamped;
                    self.velocity[2] *= 0.2;
                }
                direction = base_angle + self.offset[2] * weight;
            }
        }

        if steps > 0 {
            for j in 2..4 {
                self.lag[j] = self.offset[j] - start[j];
            }
        }
        offset.angle = self.offset[2] - self.lag[2] * fraction;
        offset.strain = self.offset[3] - self.lag[3] * fraction;
        offset.apply(bone, rest_vec, c, mix);

        let updated_along = bone.transform_vector(bone.rest_axis);
        self.tip = scaled2(
            [f64::from(updated_along[0]), f64::from(updated_along[1])],
            rest_len,
        );
        offset
    }

    pub fn skip(&mut self) {
        self.skipped = true;
    }
}

/// Manages all persistent Spine 4.2/4.3 physics constraint springs for one skeleton instance.
#[derive(Debug, Default)]
pub struct ZipziPhysicsRuntime {
    springs: HashMap<String, ZipziSpring>,
    clock: f64,
}

impl ZipziPhysicsRuntime {
    pub fn reset(&mut self) {
        self.springs.clear();
        self.clock = 0.0;
    }

    pub fn advance_clock(&mut self, dt: f32) -> f64 {
        self.clock += f64::from(dt.clamp(0.0, 0.1));
        self.clock
    }

    pub fn time(&self) -> f64 {
        self.clock
    }

    pub fn skip(&mut self, id: &str) {
        if let Some(spring) = self.springs.get_mut(id) {
            spring.skip();
        }
    }

    pub fn step_constraint(
        &mut self,
        id: &str,
        bone: &mut BoneTransform,
        rest_vec: Point,
        angle_limits: [f32; 2],
        cfg: &PhysicsConstraintConfig,
        mix: f32,
        wind: Point,
        gravity_dir: Point,
    ) {
        let spring = self.springs.entry(id.to_owned()).or_default();
        if mix <= 1e-6 {
            spring.skip();
            return;
        }
        spring.advance(
            bone,
            rest_vec,
            angle_limits,
            cfg,
            f64::from(mix),
            [f64::from(wind[0]), f64::from(wind[1])],
            [f64::from(gravity_dir[0]), f64::from(gravity_dir[1])],
            self.clock,
        );
    }
}
