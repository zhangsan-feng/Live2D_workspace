use super::parse_deformers::{f32_val, pair_f32};
use avatar_core::live2d::{
    manifest::{PhysicsChainSpec, PhysicsOutput},
    strand::{Channel, KeepOutZone, StrandSpec},
};
use serde_json::Value;

pub fn parse(v: &Value, id: &str) -> Option<PhysicsChainSpec> {
    let number = |key: &str, default| f32_val(v.get(key), default);
    let anchor = pair_f32(v.get("anchor"))?;
    let curve = v["restCurve"].as_array();
    let n = v["segments"]
        .as_u64()
        .map(|n| n as usize)
        .or_else(|| curve.map(|points| points.len().saturating_sub(1)))?;
    if !(2..=5).contains(&n) {
        return None;
    }
    let mut rest = Vec::with_capacity(n);
    if let Some(points) = curve {
        let mut previous = anchor;
        let mut points = points.iter();
        if points.len() == n + 1 {
            previous = pair_f32(points.next())?;
            if previous != anchor {
                return None;
            }
        }
        for point in points {
            let next = pair_f32(Some(point))?;
            rest.push([next[0] - previous[0], next[1] - previous[1]]);
            previous = next;
        }
    } else {
        let [x, y] = pair_f32(v.get("direction")).unwrap_or([0., 1.]);
        for i in 0..n {
            let len = f32_val(v["lengths"].get(i), number("length", 40.));
            if len <= 0. || x.hypot(y) < 1e-5 {
                return None;
            }
            rest.push([x * len / x.hypot(y), y * len / x.hypot(y)]);
        }
    }
    if rest.len() != n
        || rest
            .iter()
            .any(|[x, y]| !x.hypot(*y).is_finite() || x.hypot(*y) < 0.1)
    {
        return None;
    }
    let mut channels = Vec::new();
    let mut output_scales = Vec::new();
    let mut outputs = Vec::new();
    for output in v["outputs"].as_array().into_iter().flatten() {
        let Some(param) = output["param"].as_str() else {
            continue;
        };
        let channel = match output["channel"].as_str() {
            Some("Y") => Channel::Y,
            Some("compression") => Channel::Compression,
            Some("X1") => Channel::X(n / 2),
            Some("X2") => Channel::X(n),
            _ => Channel::X(
                output["node"]
                    .as_u64()
                    .map_or(n, |i| (i as usize).min(n - 1) + 1),
            ),
        };
        channels.push(channel);
        output_scales.push(f32_val(output.get("scale"), 1.));
        outputs.push(PhysicsOutput {
            param: param.to_owned(),
            node: channels.len() - 1,
            clamp: output["clamp"].as_f64().map(|f| f.abs() as f32),
        });
    }
    let fixed = matches!(
        v["kind"].as_str(),
        Some("pendant" | "tassel" | "earring" | "rigid")
    );
    let keep_out = v["keepOut"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|zone| {
            let center = pair_f32(zone.get("center"))?;
            let radius = pair_f32(zone.get("radius"))?;
            (radius[0] > 0. && radius[1] > 0.).then_some(KeepOutZone { center, radius })
        })
        .collect();
    let strand = StrandSpec {
        anchor,
        rest,
        channels,
        output_scales,
        damping: number("damping", 5.).clamp(0., 100.),
        restore: number("restore", number("stiffness", 45.)).clamp(0., 2000.),
        gravity: pair_f32(v.get("gravity")).unwrap_or([0., number("gravity", 180.)]),
        wind: pair_f32(v.get("wind")).unwrap_or_default(),
        angle_limit: number("angleLimit", 45.).clamp(1., 180.).to_radians(),
        compress: v["compress"]
            .as_bool()
            .or_else(|| v["compress"]["enabled"].as_bool())
            .unwrap_or(!fixed),
        compression_gain: f32_val(v["compress"].get("gain"), 0.000012).clamp(0., 0.001),
        compression_limit: f32_val(v["compress"].get("limit"), 0.035).clamp(0., 0.1),
        depth: number("depth", 0.12),
        keep_out,
    };
    Some(PhysicsChainSpec {
        id: id.into(),
        strand: Some(strand),
        outputs,
        nodes: vec![],
        angle: vec![],
        r#move: vec![],
        user_springs: false,
        stiffness: 1.,
        damping: 1.,
        intensity: Default::default(),
        hair_tuning: false,
        limit: None,
        mix: number("mix", 1.).clamp(0., 1.),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn solver_inheritance_and_fixed_length_defaults() {
        let raw = json!({"solver":"pendulum2d","chains":[
            {"id":"hair","segments":2,"anchor":[5,6],"lengths":[10,20],"keepOut":[{"center":[20,30],"radius":[12,8]}]},
            {"id":"pin","kind":"tassel","anchor":[0,0],"restCurve":[[0,0],[0,10],[0,20]]},
            {"id":"legacy","solver":"legacy1d","nodes":[{"length":1}]},
            {"id":"invalid","segments":6,"anchor":[0,0]}
        ]});
        let chains = super::super::parse_physics_motions::parse_physics(&raw)
            .0
            .unwrap();
        assert_eq!(chains.len(), 3);
        let hair = chains[0].strand.as_ref().unwrap();
        assert!(hair.compress);
        assert_eq!(hair.keep_out.len(), 1);
        assert_eq!(hair.keep_out[0].center, [20., 30.]);
        assert!(!chains[1].strand.as_ref().unwrap().compress);
        assert!(chains[2].strand.is_none());
    }
}
