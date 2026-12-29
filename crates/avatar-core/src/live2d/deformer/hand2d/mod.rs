//! Native hand animation, evaluated in the same frame as the arm and its skin.
mod warp;

use super::{Live2DDeformState, Live2DParams, RuntimePart};
use crate::live2d::{
    motion::classify_hand_part,
    skeleton2d::{
        finger_curl,
        hand_fingers::{Finger, finger},
    },
};

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Default)]
struct Spring {
    value: f32,
    velocity: f32,
}

impl Spring {
    fn step(&mut self, target: f32, dt: f32) {
        // Exact critically damped solution for a constant target over this frame.
        let error = self.value - target;
        let slope = self.velocity + 42.0 * error;
        let decay = (-42.0 * dt).exp();
        self.value = target + (error + slope * dt) * decay;
        self.velocity = (self.velocity - 42.0 * slope * dt) * decay;
        if (self.value - target).abs() < 0.0001 && self.velocity.abs() < 0.001 {
            self.value = target;
            self.velocity = 0.0;
        }
    }
}

#[derive(Default)]
struct Hand {
    target: usize,
    elapsed: f32,
    start: [f32; 6],
    weights: [f32; 6],
    curls: [Spring; 5],
    spread: Spring,
    flip: f32,
    heart: f32,
}

impl Hand {
    fn step(&mut self, target: usize, params: &Live2DParams, side: char, dt: f32, initial: bool) {
        if initial {
            self.weights[target] = 1.0;
            self.elapsed = 0.15;
            self.target = target;
        } else if target != self.target {
            self.start = self.weights;
            self.elapsed = 0.0;
            self.target = target;
        }
        if self.elapsed < 0.15 {
            self.elapsed = (self.elapsed + dt).min(0.15);
            let t = smooth(self.elapsed / 0.15);
            for (i, weight) in self.weights.iter_mut().enumerate() {
                *weight = self.start[i] * (1.0 - t) + if i == target { t } else { 0.0 };
            }
        }
        let (spread_id, flip_id) = if side == 'L' {
            ("ParamHandLSpread", "ParamHandLFlip")
        } else {
            ("ParamHandRSpread", "ParamHandRFlip")
        };
        let spread = params.get(spread_id).clamp(-1.0, 1.0);
        self.flip = params.get(flip_id).clamp(-1.0, 1.0);
        self.heart = params.get("ParamChestHeart").clamp(0.0, 1.0);
        for (i, spring) in self.curls.iter_mut().enumerate() {
            let curl = finger_curl(params, side, i);
            if initial {
                spring.value = curl;
            }
            spring.step(curl, dt);
        }
        if initial {
            self.spread.value = spread;
        }
        self.spread.step(spread, dt);
    }

    fn width(&self) -> f32 {
        let edge = (std::f32::consts::PI * self.flip).cos().powi(2);
        let transition = 2.0 * (1.0 - self.weights.iter().map(|w| w * w).sum::<f32>());
        (0.22 + 0.78 * edge) * (1.0 - 0.06 * transition)
    }

    fn moving(&self) -> bool {
        self.elapsed < 0.15
            || self.spread.velocity != 0.0
            || self.curls.iter().any(|s| s.velocity != 0.0)
    }
}

#[derive(Default, Clone, Copy)]
struct Group {
    present: bool,
    palm: bool,
    back: bool,
    divided: bool,
    wrist: Option<usize>,
    priority: u8,
}

struct Layer {
    index: usize,
    side: usize,
    gesture: usize,
    face: Option<bool>,
    finger: Option<Finger>,
    driven: Option<usize>,
}

#[derive(Default)]
pub(super) struct Hands {
    layers: Vec<Layer>,
    groups: [[Group; 6]; 2],
    sides: [Hand; 2],
    initialized: bool,
}

impl Hands {
    pub fn new(parts: &[RuntimePart]) -> Self {
        let mut hands = Self::default();
        for (index, part) in parts.iter().enumerate() {
            let id = &part.meta.id;
            let Some((left, gesture)) = classify_hand_part(id) else {
                continue;
            };
            let side = usize::from(left);
            let gesture = gesture as usize;
            let group = &mut hands.groups[side][gesture];
            group.present = true;
            let face = id.split('_').find_map(|s| match s {
                "palm" => Some(false),
                "back" => Some(true),
                _ => None,
            });
            group.palm |= face == Some(false);
            group.back |= face == Some(true);
            let finger = finger(&part.meta);
            group.divided |= finger.is_some();
            let wrist = id.rsplit('_').next().is_some_and(|s| {
                matches!(
                    s,
                    "L" | "R" | "wrist" | "open" | "point" | "fist" | "peace" | "heart"
                )
            });
            let priority = if wrist {
                3
            } else if face == Some(false) {
                2
            } else if finger.is_none() {
                1
            } else {
                0
            };
            if group.wrist.is_none() || priority > group.priority {
                group.priority = priority;
                group.wrist = Some(index);
            }
            hands.layers.push(Layer {
                index,
                side,
                gesture,
                face,
                finger,
                driven: None,
            });
        }
        hands
    }

    pub fn sync_skin(
        &mut self,
        rig: &crate::live2d::skeleton2d::SkeletonRig,
        parts: &[RuntimePart],
    ) {
        for layer in &mut self.layers {
            layer.driven = layer.finger.and_then(|_| {
                let skin = rig.layers.get(&parts[layer.index].meta.id)?;
                let index = skin.points.first()?[0].bone;
                let driver = rig.bones.get(index)?.driver.as_ref()?;
                (driver.param.ends_with("Curl")
                    && skin.points.iter().all(|point| {
                        point[0].bone == index
                            && point[0].weight == 1.0
                            && point[1..].iter().all(|w| w.weight == 0.0)
                    }))
                .then_some(index)
            });
        }
    }

    pub fn moving(&self) -> bool {
        self.initialized && self.sides.iter().any(Hand::moving)
    }

    fn opacity(&self, layer: &Layer) -> f32 {
        let hand = &self.sides[layer.side];
        let group = self.groups[layer.side][layer.gesture];
        let mut weight = hand.weights[layer.gesture];
        if group.palm
            && group.back
            && let Some(back) = layer.face
        {
            let t = smooth((hand.flip.abs() - 0.38) / 0.24);
            weight *= if back { t } else { 1.0 - t };
        }
        weight
    }

    pub fn step(
        &mut self,
        params: &Live2DParams,
        dt: f32,
        hidden: &[String],
        parts: &mut [RuntimePart],
    ) {
        for (side, label) in ['R', 'L'].into_iter().enumerate() {
            let groups = &self.groups[side];
            let id = if side == 0 {
                "ParamHandRGesture"
            } else {
                "ParamHandLGesture"
            };
            let requested = params.get(id).round().clamp(0.0, 5.0) as usize;
            let target = if groups[requested].present {
                requested
            } else {
                groups.iter().position(|g| g.present).unwrap_or(0)
            };
            self.sides[side].step(target, params, label, dt, !self.initialized);
        }
        self.initialized = true;
        for layer in &self.layers {
            let part = &mut parts[layer.index];
            let group = self.groups[layer.side][layer.gesture];
            let selectable =
                layer.gesture != 0 || (group.palm && group.back && layer.face.is_some());
            part.meta.visible = (selectable || part.meta.visible)
                && self.opacity(layer) > 0.004
                && !hidden.contains(&part.meta.id);
        }
    }
}

impl Live2DDeformState {
    pub(super) fn update_hands(&mut self, params: &Live2DParams, hidden: &[String]) {
        self.hand3d_enabled = params.get("ParamHand3DEnabled") >= 0.5;
        if !self.hand3d_enabled {
            self.hand3d_blend = [0.0; 2];
        }
        self.hands
            .step(params, self.last_eval_dt, hidden, &mut self.parts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_transition_keeps_conserved_weights_and_finishes() {
        let params = Live2DParams::default();
        let mut hand = Hand::default();
        hand.step(0, &params, 'L', 0.0, true);
        hand.step(1, &params, 'L', 0.075, false);
        assert!((hand.width() - 0.94).abs() < 0.001);
        let previous = hand.weights;
        hand.step(4, &params, 'L', 0.0, false);
        assert_eq!(hand.weights, previous);
        hand.step(4, &params, 'L', 0.06, false);
        assert!((hand.weights.iter().sum::<f32>() - 1.0).abs() < 0.001);
        hand.step(4, &params, 'L', 0.10, false);
        assert_eq!(hand.weights, [0., 0., 0., 0., 1., 0.]);
        assert!(!hand.moving());
    }

    #[test]
    fn breathing_and_curl_spring_settle_at_rest() {
        let mut params = Live2DParams::default();
        let mut hand = Hand::default();
        hand.step(0, &params, 'R', 0., true);
        params.set("ParamBreath", 1.);
        hand.step(0, &params, 'R', 0.016, false);
        assert!((0.0..0.02).contains(&hand.curls[0].value) && hand.curls[0].value > 0.0);
        params.set("ParamHandRFinger2Curl", 1.);
        hand.step(0, &params, 'R', 0.016, false);
        assert!((0.05..0.5).contains(&hand.curls[1].value));
        for _ in 0..60 {
            hand.step(0, &params, 'R', 0.016, false);
        }
        assert_eq!(hand.curls[1].value, 1.);
        assert!(!hand.moving());
    }
}
