pub(super) struct Blink {
    seed: u32,
    wait: f32,
    phase: f32,
    duration: [f32; 3],
    delay: [f32; 2],
    double: bool,
    previous: Option<[f32; 2]>,
    fast: bool,
    cooldown: f32,
}

impl Default for Blink {
    fn default() -> Self {
        Self {
            seed: 0x9E37_79B9,
            wait: 2.8,
            phase: 0.,
            duration: [0.; 3],
            delay: [0.; 2],
            double: false,
            previous: None,
            fast: false,
            cooldown: 0.,
        }
    }
}

impl Blink {
    pub(super) fn clear_turn_history(&mut self) {
        self.previous = None;
        self.fast = false;
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }

    fn start(&mut self, interval: f32, second: bool) {
        self.phase = 0.;
        self.duration = [
            0.06 + 0.04 * self.random(),
            0.02 + 0.03 * self.random(),
            0.09 + 0.06 * self.random(),
        ];
        self.delay = [0., self.random() * 0.012];
        if self.random() < 0.5 {
            self.delay.swap(0, 1);
        }
        self.double = !second && self.random() < 0.16;
        self.wait = interval.clamp(1.2, 8.) * (0.65 + 0.75 * self.random());
        self.cooldown = 1.2;
    }

    pub(super) fn advance(
        &mut self,
        dt: f32,
        interval: f32,
        angles: [f32; 2],
        enabled: bool,
    ) -> [f32; 2] {
        let prev = self.previous.replace(angles).unwrap_or(angles);
        let speed = (angles[0] - prev[0]).hypot(angles[1] - prev[1]) / dt.max(0.001);
        let rising = speed > 160. && !self.fast;
        self.fast = speed > 160.;
        self.cooldown = (self.cooldown - dt).max(0.);
        if !enabled {
            self.duration = [0.; 3];
            self.double = false;
            return [1.; 2];
        }
        if self.duration[0] == 0. {
            self.wait -= dt;
            if self.wait <= 0. || (rising && self.cooldown == 0. && self.random() < 0.38) {
                self.start(interval, false);
            }
            return [1.; 2];
        }
        self.phase += dt;
        let [close, hold, open] = self.duration;
        if self.phase >= close + hold + open + self.delay[0].max(self.delay[1]) {
            if self.double {
                self.start(interval, true);
            } else {
                self.duration = [0.; 3];
            }
            return [1.; 2];
        }
        self.delay.map(|delay| {
            let time = self.phase - delay;
            let x = if time < close {
                1. - time / close
            } else {
                (time - close - hold) / open
            };
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        })
    }
}
