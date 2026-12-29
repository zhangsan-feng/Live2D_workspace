//! Portrait gestures in local seconds. The full study reuses both gestures.
use super::{MotionBeat, MotionClip, MotionEase, kf};
use std::collections::HashMap;

fn portrait(id: &str, name: &str, label: &str, duration: f32) -> MotionClip {
    MotionClip {
        id: id.into(),
        name: name.into(),
        name_zh: label.into(),
        description: label.into(),
        duration,
        looping: true,
        beats: vec![],
        tracks: HashMap::new(),
    }
}

fn add(clip: &mut MotionClip, offset: f32, id: &str, points: &[(f32, f32)]) {
    let keys = clip.tracks.entry(id.into()).or_default();
    keys.extend(
        points
            .iter()
            .map(|&(t, v)| kf(offset + t, v, MotionEase::Smooth)),
    );
}

fn shake(clip: &mut MotionClip, at: f32) {
    // The eyes anticipate the turn, while the head roll settles slightly later.
    add(
        clip,
        at,
        "ParamAngleX",
        &[(0., 0.), (0.21, -17.), (0.5, 17.), (0.72, 0.), (1.4, 0.)],
    );
    add(
        clip,
        at,
        "ParamAngleZ",
        &[(0., 0.), (0.26, -4.5), (0.55, 4.5), (0.77, 0.), (1.45, 0.)],
    );
    add(
        clip,
        at,
        "ParamAngleY",
        &[(0., 0.), (0.32, -3.), (0.6, 1.), (0.96, -2.), (1.4, 0.)],
    );
    add(
        clip,
        at,
        "ParamEyeBallX",
        &[
            (0., 0.),
            (0.16, -0.26),
            (0.44, 0.29),
            (0.73, -0.16),
            (0.97, 0.08),
            (1.17, -0.03),
            (1.4, 0.),
        ],
    );
    for side in ["L", "R"] {
        add(
            clip,
            at,
            &format!("ParamEye{side}Open"),
            &[
                (0., 1.),
                (0.28, 0.74),
                (0.58, 0.69),
                (0.96, 0.82),
                (1.4, 1.),
            ],
        );
        add(
            clip,
            at,
            &format!("ParamBrow{side}Y"),
            &[(0., 0.), (0.35, -0.16), (0.9, -0.09), (1.4, 0.)],
        );
    }
}

fn nod(clip: &mut MotionClip, at: f32) {
    // A small lift before the dip keeps the nod readable against the neck.
    add(
        clip,
        at,
        "ParamAngleY",
        &[(0., 0.), (0.1, 3.), (0.31, -20.), (0.52, 0.), (1., 0.)],
    );
    add(
        clip,
        at,
        "ParamEyeBallY",
        &[
            (0., 0.),
            (0.32, -0.28),
            (0.61, 0.13),
            (0.82, -0.04),
            (1., 0.),
        ],
    );
    for side in ["L", "R"] {
        add(
            clip,
            at,
            &format!("ParamEye{side}Open"),
            &[
                (0., 1.),
                (0.16, 0.94),
                (0.36, 0.22),
                (0.43, 0.28),
                (0.69, 1.09),
                (0.88, 0.96),
                (1., 1.),
            ],
        );
        add(
            clip,
            at,
            &format!("ParamBrow{side}Y"),
            &[(0., 0.), (0.12, 0.09), (0.39, -0.2), (0.72, 0.13), (1., 0.)],
        );
    }
}

fn study() -> MotionClip {
    let mut clip = portrait(
        "portrait_shake_nod_10s",
        "Portrait study",
        "十秒·摇头点头",
        10.,
    );
    clip.beats = [
        (0., "正视"),
        (2.32, "轻声开口"),
        (7.4, "摇头"),
        (8.86, "侧望"),
        (9.0, "点头"),
    ]
    .into_iter()
    .map(|(t, label)| MotionBeat {
        t,
        label: label.into(),
    })
    .collect();
    add(
        &mut clip,
        0.,
        "ParamMouthOpenY",
        &[
            (0., 0.),
            (2.28, 0.),
            (2.5, 0.27),
            (2.69, 0.11),
            (2.97, 0.26),
            (3.28, 0.),
            (4.29, 0.),
            (4.5, 0.31),
            (4.84, 0.14),
            (5.13, 0.23),
            (5.54, 0.),
            (7.09, 0.),
            (7.32, 0.25),
            (7.55, 0.),
            (10., 0.),
        ],
    );
    add(
        &mut clip,
        0.,
        "ParamMouthForm",
        &[
            (0., 0.),
            (2.22, 0.),
            (2.68, 0.35),
            (3.46, 0.),
            (4.56, 0.22),
            (5.66, 0.),
            (7.28, 0.24),
            (7.79, -0.18),
            (8.86, 0.),
            (10., 0.),
        ],
    );
    add(
        &mut clip,
        0.,
        "ParamCheek",
        &[(0., 0.2), (3., 0.34), (6., 0.2), (8., 0.39), (10., 0.2)],
    );
    shake(&mut clip, 7.4);
    add(
        &mut clip,
        0.,
        "ParamAngleX",
        &[(8.86, 0.), (9.08, -14.), (9.31, 0.), (9.75, 0.)],
    );
    add(
        &mut clip,
        0.,
        "ParamAngleZ",
        &[(8.9, 0.), (9.13, -3.), (9.36, 0.), (9.8, 0.)],
    );
    nod(&mut clip, 9.0);
    clip
}

pub(super) fn clips() -> [MotionClip; 3] {
    let mut shake_clip = portrait("portrait_shake", "Head shake", "轻摇头", 1.8);
    shake(&mut shake_clip, 0.);
    let mut nod_clip = portrait("portrait_nod", "Nod", "轻点头", 1.3);
    nod(&mut nod_clip, 0.);
    [study(), shake_clip, nod_clip]
}
