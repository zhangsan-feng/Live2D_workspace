use super::Live2DParamDef;

const fn hand(id: &'static str, label_zh: &'static str, min: f32) -> Live2DParamDef {
    Live2DParamDef {
        id,
        label_zh,
        group: "body",
        min,
        max: 1.0,
        default_value: 0.0,
        read_only_physics: false,
    }
}

pub(crate) const CURL_IDS: [[&str; 5]; 2] = [
    [
        "ParamHandRFinger1Curl",
        "ParamHandRFinger2Curl",
        "ParamHandRFinger3Curl",
        "ParamHandRFinger4Curl",
        "ParamHandRFinger5Curl",
    ],
    [
        "ParamHandLFinger1Curl",
        "ParamHandLFinger2Curl",
        "ParamHandLFinger3Curl",
        "ParamHandLFinger4Curl",
        "ParamHandLFinger5Curl",
    ],
];

pub(crate) const DEFINITIONS: &[Live2DParamDef] = &[
    Live2DParamDef {
        id: "ParamHandRGesture",
        label_zh: "右手手势",
        group: "body",
        min: 0.0,
        max: 5.0,
        default_value: 0.0,
        read_only_physics: false,
    },
    Live2DParamDef {
        id: "ParamHandLGesture",
        label_zh: "左手手势",
        group: "body",
        min: 0.0,
        max: 5.0,
        default_value: 0.0,
        read_only_physics: false,
    },
    Live2DParamDef {
        id: "ParamChestHeart",
        label_zh: "胸前比心",
        group: "body",
        min: 0.0,
        max: 1.0,
        default_value: 0.0,
        read_only_physics: false,
    },
    hand("ParamHand3DEnabled", "启用程序化3D手", 0.0),
    hand(CURL_IDS[1][0], "左拇指弯曲", 0.0),
    hand(CURL_IDS[1][1], "左食指弯曲", 0.0),
    hand(CURL_IDS[1][2], "左中指弯曲", 0.0),
    hand(CURL_IDS[1][3], "左无名指弯曲", 0.0),
    hand(CURL_IDS[1][4], "左小指弯曲", 0.0),
    hand(CURL_IDS[0][0], "右拇指弯曲", 0.0),
    hand(CURL_IDS[0][1], "右食指弯曲", 0.0),
    hand(CURL_IDS[0][2], "右中指弯曲", 0.0),
    hand(CURL_IDS[0][3], "右无名指弯曲", 0.0),
    hand(CURL_IDS[0][4], "右小指弯曲", 0.0),
    hand("ParamHandLSpread", "左手张合", -1.0),
    hand("ParamHandRSpread", "右手张合", -1.0),
    hand("ParamHandLFlip", "左手翻掌", -1.0),
    hand("ParamHandRFlip", "右手翻掌", -1.0),
    hand("ParamForearmSwayL", "左小臂摆动", -1.0),
    hand("ParamForearmSwayR", "右小臂摆动", -1.0),
];

/// Convert a VTube Studio input to a canonical parameter. Open is normalized
/// to 0..1 and AngleZ is in degrees. The named fingers measure extension, while _Curl measures flexion.
pub fn map_vtube_hand(name: &str, value: f32) -> Option<(&'static str, f32)> {
    if !value.is_finite() {
        return None;
    }
    let (suffix, side, spread, wrist) = if let Some(s) = name.strip_prefix("HandLeft") {
        (s, 1, "ParamHandLSpread", "ParamWristL")
    } else {
        (
            name.strip_prefix("HandRight")?,
            0,
            "ParamHandRSpread",
            "ParamWristR",
        )
    };
    match suffix {
        "Open" => Some((spread, value.clamp(0.0, 1.0) * 2.0 - 1.0)),
        "AngleZ" => Some((wrist, (value / 90.0).clamp(-1.0, 1.0))),
        "AngleX" => Some((
            if side == 0 {
                "ParamHandRFlip"
            } else {
                "ParamHandLFlip"
            },
            (value / 180.0).clamp(-1.0, 1.0),
        )),
        _ => {
            let (index, kind) = suffix.strip_prefix("Finger_")?.split_once('_')?;
            let i = index.parse::<usize>().ok()?.checked_sub(1)?;
            let id = *CURL_IDS[side].get(i)?;
            let value = value.clamp(0.0, 1.0);
            match kind {
                "Curl" => Some((id, value)),
                _ if kind == ["Thumb", "Index", "Middle", "Ring", "Pinky"][i] => {
                    Some((id, 1.0 - value))
                }
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live2d::{Live2DParams, param_def};

    #[test]
    fn hand_inputs_are_registered_and_use_the_correct_conventions() {
        let mut params = Live2DParams::default();
        assert_eq!(params.get("ParamHand3DEnabled"), 0.0);
        for (side, name) in ["Right", "Left"].into_iter().enumerate() {
            for (i, id) in CURL_IDS[side].iter().enumerate() {
                let alias = format!("Hand{name}Finger_{}_Curl", i + 1);
                assert_eq!(map_vtube_hand(&alias, 0.6), Some((*id, 0.6)));
                let def = param_def(id).unwrap();
                assert_eq!((def.min, def.max), (0., 1.));
                params.set(id, 2.0);
                assert_eq!(params.get(id), 1.0);
            }
        }
        assert_eq!(
            map_vtube_hand("HandLeftFinger_1_Thumb", 0.75),
            Some(("ParamHandLFinger1Curl", 0.25))
        );
        assert_eq!(
            map_vtube_hand("HandRightOpen", 0.0),
            Some(("ParamHandRSpread", -1.0))
        );
        assert_eq!(
            map_vtube_hand("HandLeftAngleZ", 45.),
            Some(("ParamWristL", 0.5))
        );
        assert_eq!(
            map_vtube_hand("HandRightAngleX", -180.),
            Some(("ParamHandRFlip", -1.0))
        );
        assert_eq!(map_vtube_hand("HandRightFinger_6_Curl", 1.0), None);
        assert_eq!(map_vtube_hand("HandLeftOpen", f32::NAN), None);
    }
}
