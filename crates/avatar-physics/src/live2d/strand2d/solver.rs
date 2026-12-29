use avatar_core::live2d::strand::{StrandMotion, StrandSpec};

const H: f32 = 1. / 120.;
type Point = [f32; 2];

fn rotate([x, y]: Point, angle: f32) -> Point {
    let (s, c) = angle.sin_cos();
    [x * c - y * s, x * s + y * c]
}

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: Point, b: Point) -> Point {
    [a[0] + b[0], a[1] + b[1]]
}

fn scale(a: Point, k: f32) -> Point {
    [a[0] * k, a[1] * k]
}

fn length([x, y]: Point) -> f32 {
    x.hypot(y)
}

fn angle([x, y]: Point) -> f32 {
    y.atan2(x)
}

fn wrap(t: f32) -> f32 {
    t.sin().atan2(t.cos())
}

#[derive(Clone, Copy, Debug)]
pub struct Anchor {
    pub position: Point,
    pub angle: f32,
}

pub struct Pendulum {
    spec: StrandSpec,
    previous: Option<Anchor>,
    root_velocity: Point,
    positions: Vec<Point>,
    old: Vec<Point>,
    velocities: Vec<Point>,
    lengths: Vec<f32>,
    remainder: f32,
    compression: f32,
    compression_velocity: f32,
    current: Anchor,
}

impl Pendulum {
    pub fn new(spec: StrandSpec) -> Self {
        let count = spec.rest.len() + 1;
        Self {
            lengths: spec.rest.iter().copied().map(length).collect(),
            spec,
            previous: None,
            root_velocity: [0.; 2],
            old: vec![[0.; 2]; count],
            positions: vec![[0.; 2]; count],
            velocities: vec![[0.; 2]; count],
            remainder: 0.,
            compression: 0.,
            compression_velocity: 0.,
            current: Anchor {
                position: [0.; 2],
                angle: 0.,
            },
        }
    }

    pub fn positions(&self) -> &[Point] {
        &self.positions
    }

    pub fn reset(&mut self) {
        self.previous = None;
    }

    fn initialize(&mut self, anchor: Anchor) {
        self.previous = Some(anchor);
        self.current = anchor;
        self.remainder = 0.;
        self.root_velocity = [0.; 2];
        self.velocities.fill([0.; 2]);
        self.compression = 0.;
        self.compression_velocity = 0.;
        self.positions[0] = anchor.position;
        for (i, &rest) in self.spec.rest.iter().enumerate() {
            self.positions[i + 1] = add(self.positions[i], rotate(rest, anchor.angle));
        }
    }

    pub fn advance(&mut self, dt: f32, anchor: Anchor) {
        let Some(prev) = self.previous else {
            self.initialize(anchor);
            return;
        };
        let delta = sub(anchor.position, prev.position);
        let turn = wrap(anchor.angle - prev.angle);
        if dt > 0.1 || length(delta) > self.lengths.iter().sum::<f32>().max(80.) || turn.abs() > 1.2
        {
            self.initialize(anchor);
            return;
        }
        if dt <= 0. {
            if delta != [0.; 2] || turn != 0. {
                self.initialize(anchor);
            }
            return;
        }
        let mut time = H - self.remainder;
        while time <= dt + 1e-7 {
            let t = (time / dt).min(1.);
            self.step(Anchor {
                position: add(prev.position, scale(delta, t)),
                angle: prev.angle + turn * t,
            });
            time += H;
        }
        self.remainder = (dt + H - time).max(0.);
        self.previous = Some(anchor);
    }

    fn step(&mut self, anchor: Anchor) {
        self.old.copy_from_slice(&self.positions);
        let velocity = scale(sub(anchor.position, self.old[0]), 1. / H);
        if self.spec.compress {
            let tangent = rotate(scale(self.spec.rest[0], 1. / self.lengths[0]), anchor.angle);
            let dv = sub(velocity, self.root_velocity);
            let acceleration = (dv[0] * tangent[0] + dv[1] * tangent[1]) / H;
            let limit = self.spec.compression_limit;
            let target = (acceleration * self.spec.compression_gain).clamp(-limit, limit);
            self.compression_velocity +=
                H * (400. * (target - self.compression) - 26. * self.compression_velocity);
            self.compression =
                (self.compression + H * self.compression_velocity).clamp(-limit, limit);
        }
        self.root_velocity = velocity;
        self.current = anchor;
        self.positions[0] = anchor.position;
        let decay = (-self.spec.damping * H).exp();
        let external = add(self.spec.gravity, self.spec.wind);
        for (i, &rest) in self.spec.rest.iter().enumerate() {
            let relative = sub(self.old[i + 1], self.old[i]);
            let restore = scale(sub(rotate(rest, anchor.angle), relative), self.spec.restore);
            let predicted = add(
                scale(self.velocities[i + 1], decay),
                scale(add(external, restore), H),
            );
            self.positions[i + 1] = add(self.old[i + 1], scale(predicted, H));
        }
        // Symmetric distance projections distribute the reaction through the chain.
        for _ in 0..5 {
            for i in (0..self.lengths.len()).rev() {
                let delta = sub(self.positions[i + 1], self.positions[i]);
                let distance = length(delta);
                if distance < 1e-5 {
                    continue;
                }
                let correction = scale(delta, 0.5 * (1. - self.lengths[i] / distance));
                if i > 0 {
                    self.positions[i] = add(self.positions[i], correction);
                }
                self.positions[i + 1] = sub(self.positions[i + 1], correction);
            }
            self.limit_angles();
        }
        for (i, &before) in self.old.iter().enumerate().skip(1) {
            self.velocities[i] = scale(sub(self.positions[i], before), 1. / H);
        }
    }

    fn limit_angles(&mut self) {
        let mut previous = self.current.angle;
        for (i, &rest) in self.spec.rest.iter().enumerate() {
            let delta = sub(self.positions[i + 1], self.positions[i]);
            let relative = wrap(angle(delta) - angle(rest) - previous);
            previous += relative.clamp(-self.spec.angle_limit, self.spec.angle_limit);
            self.positions[i + 1] = add(self.positions[i], rotate(rest, previous));
        }
    }

    pub fn motion(&self) -> StrandMotion {
        let mut rest = [0.; 2];
        let mut offsets = vec![[0.; 2]];
        for (i, &segment) in self.spec.rest.iter().enumerate() {
            rest = add(rest, segment);
            let relative = sub(self.positions[i + 1], self.current.position);
            let local = rotate(relative, -self.current.angle);
            offsets.push(sub(scale(local, 1. - self.compression), rest));
        }
        StrandMotion {
            anchor: self.spec.anchor,
            rest: self.spec.rest.clone(),
            offsets,
            compression: self.compression,
            positions: self.positions.clone(),
            keep_out: self.spec.keep_out.clone(),
        }
    }
}
