use super::parse_deformers::{f32_val, pair_f32};
use avatar_core::live2d::head_turn::{FaceTurn, LayerShift, PartTurn};
use serde_json::Value;

fn number(v: &Value, default: f32) -> f32 {
    f32_val(Some(v), default)
}

fn radius(v: &Value) -> Option<[f32; 2]> {
    pair_f32(Some(v)).filter(|r| r.iter().all(|n| n.is_finite() && *n > 0.))
}

pub fn parse(root: &Value) -> FaceTurn {
    let v = &root["faceTurn"];
    let mut config = FaceTurn::default();
    if v["version"].as_u64() == Some(2) {
        config.version = 2;
        config.inheritance[2] = 1.;
    }
    config.camera_input = v["headInputSpace"].as_str() == Some("camera");
    let weights = v
        .get("neckInheritance")
        .or_else(|| v.get("neckWeights"))
        .unwrap_or(&Value::Null);
    for (i, key) in ["x", "y", "z"].iter().enumerate() {
        config.inheritance[i] = number(&weights[*key], config.inheritance[i]);
    }
    config.chin_height = number(&v["chinHeight"], 1.).clamp(0.5, 2.);
    config.fair_outline = number(&v["fairOutline"], 0.7).clamp(0.2, 1.);
    config.perspective = number(&v["perspective"], 0.12).clamp(0., 0.45);
    if let Some(model) = v["hairModel"].as_str() {
        config.hair_model = model.to_owned();
    }
    let shape = &v["shape"];
    config.forehead_up = number(&shape["foreheadUp"], 0.).clamp(-0.4, 0.4);
    config.pitch_extra = number(&shape["pitchExtra"], 0.).clamp(-0.5, 0.5);
    config.pitch_extra_down = number(&shape["pitchExtraDown"], 0.).clamp(-0.5, 0.5);
    config.center = pair_f32(v["head"].get("center").or_else(|| v.get("center")));
    config.radius = radius(&v["head"]["radius"]).or_else(|| radius(&v["radius"]));
    let eye = &v["eyeSocket"];
    config.eye_radius = radius(&eye["radius"]).unwrap_or(config.eye_radius);
    config.eye_curvature = number(&eye["curvature"], config.eye_curvature).clamp(0., 1.);
    config.eye_depth = eye["depth"].as_f64().map(|n| n as f32);
    if let Some(depths) = v["depths"].as_object() {
        for (id, value) in depths {
            if let Some(depth) = value.as_f64() {
                config.depths.insert(id.clone(), depth as f32);
            }
        }
    }
    config
}

pub fn part(v: &Value) -> PartTurn {
    let layer = &v["zShiftByAngleX"];
    let angle = number(&layer["threshold"], number(&layer["angle"], 0.));
    let shift = number(&layer["shift"], number(layer, 0.));
    PartTurn {
        legacy: v["projection"].as_str() == Some("legacy"),
        depth: v["depth"].as_f64().map(|n| n as f32),
        strand: v["strand"].as_str().map(str::to_owned),
        layer: (shift != 0.).then(|| LayerShift {
            group: layer["group"].as_str().map(str::to_owned),
            threshold: angle.abs(),
            direction: number(&layer["direction"], if angle < 0. { -1. } else { 1. }).signum(),
            hysteresis: number(&layer["hysteresis"], number(&v["zShiftHysteresis"], 2.)).max(0.),
            shift,
        }),
    }
}
