//! Configurable autonomous idle channels, independent of the character's bone layout.
use super::Live2DParams;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdleWave {
    pub amplitude: f32,
    pub frequency: f32,
    pub phase: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IdleChannel {
    pub parameter: String,
    pub offset: f32,
    pub waves: Vec<IdleWave>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NaturalStandMotion {
    pub strength: f32,
    pub speed: f32,
    pub channels: Vec<IdleChannel>,
}

fn channel(id: &str, offset: f32, waves: &[(f32, f32, f32)]) -> IdleChannel {
    IdleChannel {
        parameter: id.to_owned(),
        offset,
        waves: waves.iter().map(|&(amplitude, frequency, phase)| IdleWave {
            amplitude, frequency, phase,
        }).collect(),
    }
}

impl Default for NaturalStandMotion {
    fn default() -> Self {
        Self {
            strength: 1.0,
            speed: 1.0,
            channels: vec![
                // The same slow composite sway, with a more visible weight transfer.
                channel("ParamBodyAngleZ", 0.0, &[(8.0, 0.72, 0.0), (3.0, 1.18, 0.85)]),
                channel("ParamBodyAngleX", 0.0, &[(8.0, 0.46, 0.4), (4.0, 0.89, 2.1)]),
                channel("ParamBodyAngleY", 0.0, &[(3.2, 1.82, 0.0), (2.0, 0.58, 1.1)]),
                channel("ParamBodyPosX", 0.0, &[(0.10, 0.72, -0.35)]),
                channel("ParamAngleX", 0.0, &[(9.0, 0.46, 0.7), (4.0, 0.89, 2.4)]),
                channel("ParamAngleY", 0.0, &[(3.8, 0.41, 0.6)]),
                channel("ParamAngleZ", 0.0, &[(5.0, 0.72, 0.35), (2.0, 1.18, 1.2)]),
                // Negative planar arm offsets avoid crossing forward-lift thresholds.
                channel("ParamArmR", -0.21, &[(0.16, 0.72, -0.3), (0.025, 1.45, 0.0)]),
                channel("ParamArmL", -0.21, &[(0.16, 0.72, 2.84), (0.025, 1.45, 0.0)]),
                channel("ParamElbowR", -0.14, &[(0.12, 0.72, -0.75)]),
                channel("ParamElbowL", -0.14, &[(0.12, 0.72, 2.39)]),
                channel("ParamWristR", 0.0, &[(0.23, 0.72, -1.15)]),
                channel("ParamWristL", 0.0, &[(0.23, 0.72, 1.99)]),
                // Opposite-side weight transfer with lagging knees.
                channel("ParamLegL", 0.0, &[(0.15, 0.72, -0.30)]),
                channel("ParamLegR", 0.0, &[(0.15, 0.72, 2.84)]),
                channel("ParamKneeL", 0.0, &[(0.10, 0.72, -0.80)]),
                channel("ParamKneeR", 0.0, &[(0.10, 0.72, 2.34)]),
            ],
        }
    }
}

impl NaturalStandMotion {
    pub fn validated_strength(strength: f32) -> f32 {
        if strength.is_finite() { strength.clamp(0.25, 1.5) } else { 1.0 }
    }

    pub fn apply(&self, elapsed: f32, params: &mut Live2DParams) {
        let speed = if self.speed.is_finite() { self.speed.clamp(0.25, 3.0) } else { 1.0 };
        let t = elapsed * speed;
        let fade = (elapsed / 0.6).clamp(0.0, 1.0);
        let strength = Self::validated_strength(self.strength) * fade * fade * (3.0 - 2.0 * fade);
        for channel in &self.channels {
            let offset = channel.offset + channel.waves.iter().map(|wave| {
                wave.amplitude * (t * wave.frequency + wave.phase).sin()
            }).sum::<f32>();
            params.set(&channel.parameter, params.get(&channel.parameter) + offset * strength);
        }
    }
}
