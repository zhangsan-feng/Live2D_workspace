//! Ordered Studio catalogue. Imported clips remain intact in the rig.
use super::{MotionClip, MotionEase, head_expression::clips, kf};
use crate::live2d::param_default;

fn action(id: &str, name: &str, duration: f32) -> MotionClip {
    MotionClip {
        id: id.into(),
        name: id.into(),
        name_zh: name.into(),
        description: name.into(),
        duration,
        looping: true,
        beats: vec![],
        tracks: Default::default(),
    }
}

fn track(clip: &mut MotionClip, id: &str, keys: &[(f32, f32)]) {
    clip.tracks.insert(
        id.into(),
        keys.iter()
            .map(|&(t, v)| kf(t, v, MotionEase::Smooth))
            .collect(),
    );
}

fn expression(id: &str, label: &str, values: &[(&str, f32)]) -> MotionClip {
    let mut clip = action(id, label, 2.2);
    for &(key, value) in values {
        let rest = param_default(key);
        track(
            &mut clip,
            key,
            &[
                (0., rest),
                (0.45, value),
                (1.48, value),
                (1.98, rest),
                (2.2, rest),
            ],
        );
    }
    clip
}

fn hands(id: &str, label: &str, gesture: f32, both: bool) -> MotionClip {
    let mut clip = action(id, label, 2.8);
    let wave = id == "wave";
    for side in if both { &["L", "R"][..] } else { &["R"][..] } {
        if wave {
            track(
                &mut clip,
                &format!("ParamArm{side}"),
                &[
                    (0., 0.),
                    (0.58, 0.78),
                    (0.88, 0.82),
                    (1.18, 0.77),
                    (1.48, 0.81),
                    (1.70, 0.78),
                    (2.58, 0.),
                    (2.8, 0.),
                ],
            );
            track(
                &mut clip,
                &format!("ParamElbow{side}"),
                &[(0., 0.), (0.60, 0.94), (1.70, 0.94), (2.58, 0.), (2.8, 0.)],
            );
            // Ergonomic wave: the forearm pivots left and right from the elbow
            // while the wrist follows gently with a slight phase lag.
            track(
                &mut clip,
                &format!("ParamForearmSway{side}"),
                &[
                    (0., 0.),
                    (0.58, -0.52),
                    (0.88, 0.68),
                    (1.18, -0.64),
                    (1.48, 0.64),
                    (1.76, -0.34),
                    (2.04, 0.),
                    (2.8, 0.),
                ],
            );
        } else {
            for (joint, peak) in [("Arm", 0.82), ("Elbow", 0.98)] {
                track(
                    &mut clip,
                    &format!("Param{joint}{side}"),
                    &[(0., 0.), (0.62, peak), (1.68, peak), (2.56, 0.), (2.8, 0.)],
                );
            }
            let s = if *side == "R" { 1.0 } else { -1.0 };
            track(
                &mut clip,
                &format!("ParamForearmSway{side}"),
                &[
                    (0., 0.),
                    (0.68, -0.18 * s),
                    (1.22, 0.20 * s),
                    (1.78, -0.14 * s),
                    (2.48, 0.),
                    (2.8, 0.),
                ],
            );
        }
        // The two keys at each boundary select only the intended poses.
        // Interpolating 0 → 4 would briefly select open, point and fist.
        // The deformer owns the 150 ms crossfade.
        track(
            &mut clip,
            &format!("ParamHand{side}Gesture"),
            &[
                (0., 0.),
                (0.36, 0.),
                (0.36, gesture),
                (2.22, gesture),
                (2.22, 0.),
                (2.8, 0.),
            ],
        );
        // Keep painted palm-facing gestures (`open` / `peace`) un-squashed (`Flip = 0.0`)
        // so original hand proportions stay clean.
        let (curl, spread, flip) = if id == "peace_both" {
            ([0.84, 0.0, 0.0, 0.96, 0.98], 0.84, 0.0)
        } else {
            ([0.10, 0.02, 0.03, 0.06, 0.10], 0.32, 0.0)
        };
        for (i, peak) in curl.into_iter().enumerate() {
            let lag = i as f32 * 0.018;
            track(
                &mut clip,
                &format!("ParamHand{side}Finger{}Curl", i + 1),
                &[
                    (0., 0.),
                    (0.62 + lag, peak),
                    (1.16 + lag, peak * 0.78),
                    (1.7 + lag, peak),
                    (2.52 + lag, 0.),
                    (2.8, 0.),
                ],
            );
        }
        for (key, peak) in [("Spread", spread), ("Flip", flip)] {
            track(
                &mut clip,
                &format!("ParamHand{side}{key}"),
                &[
                    (0., 0.),
                    (0.74, peak),
                    (1.26, peak * 0.86),
                    (1.83, peak),
                    (2.56, 0.),
                    (2.8, 0.),
                ],
            );
        }
    }
    if wave {
        // Gentle lagged wrist follow-through (~70ms behind forearm sway) keeps
        // the wrist cuff intact and moves forearm + hand together naturally.
        track(
            &mut clip,
            "ParamWristR",
            &[
                (0., 0.),
                (0.65, -0.20),
                (0.95, 0.25),
                (1.25, -0.24),
                (1.55, 0.24),
                (1.83, -0.14),
                (2.12, 0.),
                (2.8, 0.),
            ],
        );
    }
    track(
        &mut clip,
        "ParamMouthForm",
        &[(0., 0.), (0.55, 0.9), (2., 0.9), (2.65, 0.)],
    );
    track(
        &mut clip,
        "ParamEyeLSmile",
        &[(0., 0.), (0.6, 0.55), (2., 0.55), (2.65, 0.)],
    );
    track(
        &mut clip,
        "ParamEyeRSmile",
        &[(0., 0.), (0.6, 0.55), (2., 0.55), (2.65, 0.)],
    );
    clip
}

pub fn studio_motion_clips() -> Vec<MotionClip> {
    let mut blink = action("blink", "眨眼睛", 1.45);
    for eye in ["ParamEyeLOpen", "ParamEyeROpen"] {
        track(
            &mut blink,
            eye,
            &[
                (0., 1.),
                (0.36, 1.),
                (0.46, 0.),
                (0.52, 0.),
                (0.69, 1.),
                (1.45, 1.),
            ],
        );
    }
    let [_, mut shake, mut nod] = clips();
    shake.name_zh = "摇头".into();
    nod.name_zh = "点头".into();
    vec![
        blink,
        shake,
        nod,
        expression(
            "mouth_open",
            "张嘴",
            &[
                ("ParamMouthOpenY", 0.92),
                ("ParamMouthFunnel", 0.24),
                ("ParamBrowLY", 0.18),
                ("ParamBrowRY", 0.18),
                ("ParamEyeLOpen", 1.06),
                ("ParamEyeROpen", 1.06),
                ("ParamAngleY", 2.0),
            ],
        ),
        expression(
            "smile",
            "笑",
            &[
                ("ParamMouthForm", 1.),
                ("ParamMouthOpenY", 0.36),
                ("ParamEyeLOpen", 0.0),
                ("ParamEyeROpen", 0.0),
                ("ParamEyeLSmile", 1.),
                ("ParamEyeRSmile", 1.),
                ("ParamBrowLY", 0.26),
                ("ParamBrowRY", 0.26),
                ("ParamAngleZ", 4.0),
                ("ParamAngleY", 2.0),
                ("ParamCheek", 0.52),
            ],
        ),
        expression(
            "cry",
            "哭",
            &[
                ("ParamTears", 1.),
                ("ParamEyeLOpen", 0.72),
                ("ParamEyeROpen", 0.72),
                ("ParamEyeBallY", -0.22),
                ("ParamBrowLAngle", 0.85),
                ("ParamBrowRAngle", 0.85),
                ("ParamBrowLY", -0.18),
                ("ParamBrowRY", -0.18),
                ("ParamMouthForm", -0.95),
                ("ParamMouthOpenY", 0.32),
                ("ParamMouthShrug", 0.65),
                ("ParamAngleY", -6.),
                ("ParamAngleZ", -3.5),
                ("ParamCheek", 0.28),
            ],
        ),
        expression(
            "tongue",
            "吐舌头",
            &[
                ("ParamMouthOpenY", 0.52),
                ("ParamMouthForm", 0.65),
                ("ParamMouthTongueOut", 1.),
                ("ParamEyeLOpen", 0.),
                ("ParamEyeLSmile", 1.),
                ("ParamEyeROpen", 1.04),
                ("ParamBrowRY", 0.22),
                ("ParamAngleZ", 6.0),
                ("ParamAngleX", -4.0),
                ("ParamCheek", 0.42),
            ],
        ),
        expression(
            "angry",
            "生气",
            &[
                ("ParamBrowLAngle", -0.95),
                ("ParamBrowRAngle", -0.95),
                ("ParamBrowLY", -0.55),
                ("ParamBrowRY", -0.55),
                ("ParamEyeLOpen", 0.73),
                ("ParamEyeROpen", 0.73),
                ("ParamMouthForm", -0.8),
                ("ParamMouthPress", 0.45),
                ("ParamCheekPuff", 0.72),
                ("ParamAngleY", -3.5),
                ("ParamAngleZ", -3.0),
                ("ParamCheek", 0.38),
            ],
        ),
        hands("peace_both", "双手比耶", 4., true),
        hands("wave", "单手打招呼", 1., false),
    ]
}
