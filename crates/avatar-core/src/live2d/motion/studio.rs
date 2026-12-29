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
    let heart = id == "chest_heart";
    for side in if both { &["L", "R"][..] } else { &["R"][..] } {
        // Chest placement owns the inward elbow bend. Driving the outward
        // wave bend at the same time crosses the polar interpolation seam.
        let (lift, bend) = if heart { (0.12, 0.) } else { (0.82, 0.98) };
        for (joint, peak) in [("Arm", lift), ("Elbow", bend)] {
            track(
                &mut clip,
                &format!("Param{joint}{side}"),
                &[(0., 0.), (0.62, peak), (1.68, peak), (2.56, 0.), (2.8, 0.)],
            );
        }
        let mut keys = vec![
            kf(0., 0., MotionEase::Step),
            kf(0.35, gesture, MotionEase::Step),
            kf(2.25, 0., MotionEase::Step),
        ];
        keys.push(kf(2.8, 0., MotionEase::Step));
        clip.tracks.insert(format!("ParamHand{side}Gesture"), keys);
    }
    if heart {
        track(
            &mut clip,
            "ParamChestHeart",
            &[(0., 0.), (0.7, 1.), (1.68, 1.), (2.56, 0.), (2.8, 0.)],
        );
    } else if !both {
        track(
            &mut clip,
            "ParamWristR",
            &[
                (0., 0.),
                (0.64, -0.65),
                (0.91, 0.76),
                (1.18, -0.7),
                (1.45, 0.72),
                (1.72, -0.55),
                (1.98, 0.36),
                (2.36, 0.),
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
            &[("ParamMouthOpenY", 0.93), ("ParamMouthFunnel", 0.24)],
        ),
        expression(
            "smile",
            "笑",
            &[
                ("ParamMouthForm", 1.),
                ("ParamMouthOpenY", 0.38),
                ("ParamEyeLOpen", 0.05),
                ("ParamEyeROpen", 0.05),
                ("ParamEyeLSmile", 1.),
                ("ParamEyeRSmile", 1.),
                ("ParamCheek", 0.65),
            ],
        ),
        expression(
            "cry",
            "哭",
            &[
                ("ParamTears", 1.),
                ("ParamEyeLOpen", 0.72),
                ("ParamEyeROpen", 0.72),
                ("ParamBrowLAngle", 0.85),
                ("ParamBrowRAngle", 0.85),
                ("ParamMouthForm", -0.95),
                ("ParamMouthOpenY", 0.33),
                ("ParamMouthShrug", 0.65),
                ("ParamAngleY", -6.),
            ],
        ),
        expression(
            "tongue",
            "吐舌头",
            &[
                ("ParamMouthOpenY", 0.54),
                ("ParamMouthForm", 0.6),
                ("ParamMouthTongueOut", 1.),
                ("ParamEyeLOpen", 0.),
                ("ParamEyeLSmile", 1.),
                ("ParamCheek", 0.4),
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
                ("ParamCheekPuff", 0.7),
                ("ParamCheek", 0.48),
            ],
        ),
        hands("peace_both", "双手比耶", 4., true),
        hands("chest_heart", "双手胸前比爱心", 1., true),
        hands("wave", "单手打招呼", 1., false),
    ]
}
