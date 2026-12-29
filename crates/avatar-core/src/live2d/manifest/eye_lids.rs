use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EyeLids {
    pub left: LidCurves,
    pub right: LidCurves,
    #[serde(default = "stroke")]
    pub lower_stroke: f32,
    #[serde(default)]
    pub overlap_gain: f32,
    #[serde(default = "window")]
    pub switch_window: [f32; 2],
}

fn stroke() -> f32 {
    0.15
}
fn window() -> [f32; 2] {
    [0.12, 0.04]
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LidCurves {
    pub corners: [f32; 2],
    pub upper: [f32; 9],
    pub lower: [f32; 9],
    pub neutral: [f32; 9],
    pub smile: [f32; 9],
    pub closed_source: [f32; 9],
    pub closed_weights: [f32; 9],
    #[serde(default)]
    pub upper_ink: Vec<f32>,
    #[serde(default)]
    pub closed_ink: Vec<f32>,
    #[serde(default = "unit")]
    pub closed_width: f32,
    pub tail: f32,
    pub normal_limit: f32,
    #[serde(default = "unit")]
    pub arc_strength: f32,
}

fn unit() -> f32 {
    1.
}

impl EyeLids {
    pub fn valid(&self) -> bool {
        let [high, low] = self.switch_window;
        (0.0..=1.0).contains(&self.overlap_gain)
            && low >= 0.
            && low < high
            && high < 1.
            && (0.0..=1.0).contains(&self.lower_stroke)
            && [&self.left, &self.right].iter().all(|eye| {
                (0.1..=2.).contains(&eye.closed_width)
                    && (eye.corners[1] - eye.corners[0]).abs() > 1.
                    && (0.0..=1.0).contains(&eye.arc_strength)
                    && (0.0..=1.0).contains(&eye.normal_limit)
                    && (0.0..=1.0).contains(&eye.tail)
                    && eye
                        .upper_ink
                        .iter()
                        .chain(&eye.closed_ink)
                        .all(|v| v.is_finite())
                    && (0..9).all(|i| {
                        eye.upper[i] <= eye.lower[i] && (0.0..=1.0).contains(&eye.closed_weights[i])
                    })
            })
    }
}
