//! Normalize provider channels into avatar-space, with calibration and eye compensation.
use avatar_core::{input::TrackingSettings, live2d::param_def};
use std::collections::BTreeMap;

pub fn is_calibration_channel(id: &str) -> bool {
    matches!(
        id,
        "ParamAngleX"
            | "ParamAngleY"
            | "ParamAngleZ"
            | "ParamBodyAngleX"
            | "ParamBodyAngleY"
            | "ParamBodyAngleZ"
            | "ParamEyeBallX"
            | "ParamEyeBallY"
            | "ParamEyeBallDiffX"
            | "ParamEyeBallDiffY"
    )
}

pub fn transform_pose(
    raw: &BTreeMap<String, f32>,
    calibration: &BTreeMap<String, f32>,
    settings: TrackingSettings,
) -> BTreeMap<String, f32> {
    let cfg = settings.validated();
    let mut out = BTreeMap::new();
    for (id, raw_value) in raw {
        let Some(def) = param_def(id) else { continue };
        if !raw_value.is_finite() || def.read_only_physics {
            continue;
        }
        let mut value = *raw_value - calibration.get(id).copied().unwrap_or(0.0);
        let gain = match def.group {
            "head" => cfg.head_sensitivity,
            "eyes" => cfg.eye_sensitivity,
            "mouth" => cfg.mouth_sensitivity,
            _ => 1.0,
        };
        value = def.default_value + (value - def.default_value) * gain;
        if matches!(id.as_str(), "ParamEyeLOpen" | "ParamEyeROpen") && *raw_value <= 0.1 {
            value = *raw_value;
        }
        if cfg.mirror
            && matches!(
                id.as_str(),
                "ParamAngleX"
                    | "ParamAngleZ"
                    | "ParamBodyAngleX"
                    | "ParamBodyAngleZ"
                    | "ParamEyeBallX"
                    | "ParamEyeBallDiffY"
                    | "ParamBodyPosX"
            )
        {
            value = -value;
        }
        let target = if cfg.mirror && matches!(id.as_str(), "ParamArmL" | "ParamArmR") {
            if id == "ParamArmL" {
                "ParamArmR".into()
            } else {
                "ParamArmL".into()
            }
        } else if cfg.mirror
            && (id.starts_with("ParamEyeL")
                || id.starts_with("ParamEyeR")
                || id.starts_with("ParamBrowL")
                || id.starts_with("ParamBrowR"))
        {
            let prefix = if id.starts_with("ParamEye") { 8 } else { 9 };
            let mut target = id.clone();
            let side = if &id[prefix..prefix + 1] == "L" {
                "R"
            } else {
                "L"
            };
            target.replace_range(prefix..prefix + 1, side);
            target
        } else {
            id.clone()
        };
        out.insert(target, value.clamp(def.min, def.max));
    }
    // Downward gaze can narrow both eyelids without representing an intentional blink.
    // Keep actual closed eyes closed; only compensate a bilateral, partial closure.
    if cfg.eye_compensation {
        let down = (-out.get("ParamEyeBallY").copied().unwrap_or(0.0)).max(0.0);
        if let (Some(&l), Some(&r)) = (out.get("ParamEyeLOpen"), out.get("ParamEyeROpen")) {
            if l > 0.30 && r > 0.30 && (l - r).abs() < 0.25 && down > 0.15 {
                let boost = (down * 0.55).min(0.35);
                out.insert("ParamEyeLOpen".into(), (l + boost).min(1.25));
                out.insert("ParamEyeROpen".into(), (r + boost).min(1.25));
            }
        }
        if let Some(y) = out.get_mut("ParamEyeBallY") {
            if *y < 0.0 {
                *y *= 0.65;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downward_gaze_mirrors_and_preserves_blinks() {
        let mut raw = [
            ("ParamEyeBallX".into(), 0.7),
            ("ParamEyeBallY".into(), -0.5),
            ("ParamEyeLOpen".into(), 0.7),
            ("ParamEyeROpen".into(), 0.65),
        ]
        .into();
        let cfg = TrackingSettings {
            mirror: true,
            ..Default::default()
        };
        let p = transform_pose(&raw, &BTreeMap::new(), cfg);
        assert!(p["ParamEyeBallX"] < -0.6 && p["ParamEyeBallY"].abs() < 0.35);
        assert!(p["ParamEyeLOpen"] > 0.9 && p["ParamEyeROpen"] > 0.9);
        raw.insert("ParamEyeLOpen".into(), 0.0);
        let p = transform_pose(&raw, &BTreeMap::new(), cfg);
        assert_eq!(p["ParamEyeROpen"], 0.0);
    }
}
