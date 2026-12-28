//! Expression, effect and vowel presets.

/// Built-in facial expression preset.
#[derive(Debug, Clone, Copy)]
pub struct ExpressionPreset {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub params: &'static [(&'static str, f32)],
}

pub const EXPRESSION_PRESETS: &[ExpressionPreset] = &[
    ExpressionPreset {
        id: "default",
        label_zh: "默认",
        params: &[
            ("ParamEyeLOpen", 1.0),
            ("ParamEyeROpen", 1.0),
            ("ParamEyeLSmile", 0.0),
            ("ParamEyeRSmile", 0.0),
            ("ParamEyeStarry", 0.0),
            ("ParamEyeHeart", 0.0),
            ("ParamBrowLY", 0.0),
            ("ParamBrowRY", 0.0),
            ("ParamBrowLAngle", 0.0),
            ("ParamBrowRAngle", 0.0),
            ("ParamMouthOpenY", 0.0),
            ("ParamMouthForm", 0.0),
            ("ParamMouthPucker", 0.0),
            ("ParamMouthFunnel", 0.0),
            ("ParamMouthTongueOut", 0.0),
            ("ParamMouthShrug", 0.0),
            ("ParamMouthPress", 0.0),
            ("ParamCheekPuff", 0.0),
            ("ParamCheek", 0.0),
        ],
    },
    ExpressionPreset {
        id: "happy",
        label_zh: "开心",
        params: &[
            ("ParamEyeLOpen", 0.92),
            ("ParamEyeROpen", 0.92),
            ("ParamEyeLSmile", 0.95),
            ("ParamEyeRSmile", 0.95),
            ("ParamEyeStarry", 0.25),
            ("ParamBrowLY", 0.35),
            ("ParamBrowRY", 0.35),
            ("ParamMouthOpenY", 0.45),
            ("ParamMouthForm", 0.95),
            ("ParamCheek", 0.55),
        ],
    },
    ExpressionPreset {
        id: "focused",
        label_zh: "专注",
        params: &[
            ("ParamEyeLOpen", 0.92),
            ("ParamEyeROpen", 0.92),
            ("ParamBrowLY", -0.22),
            ("ParamBrowRY", -0.22),
            ("ParamBrowLAngle", -0.25),
            ("ParamBrowRAngle", -0.25),
            ("ParamMouthOpenY", 0.0),
            ("ParamMouthForm", 0.05),
            ("ParamMouthPress", 0.35),
        ],
    },
    ExpressionPreset {
        id: "wink",
        label_zh: "俏皮眨眼",
        params: &[
            ("ParamEyeLOpen", 0.0),
            ("ParamEyeROpen", 1.05),
            ("ParamEyeLSmile", 1.0),
            ("ParamEyeRSmile", 0.35),
            ("ParamEyeStarry", 0.3),
            ("ParamMouthOpenY", 0.38),
            ("ParamMouthForm", 0.85),
            ("ParamCheek", 0.55),
            ("ParamAngleZ", 7.0),
        ],
    },
    ExpressionPreset {
        id: "sleepy",
        label_zh: "困倦",
        params: &[
            ("ParamEyeLOpen", 0.42),
            ("ParamEyeROpen", 0.42),
            ("ParamBrowLY", -0.25),
            ("ParamBrowRY", -0.25),
            ("ParamBrowLAngle", 0.35),
            ("ParamBrowRAngle", 0.35),
            ("ParamMouthOpenY", 0.22),
            ("ParamMouthFunnel", 0.4),
            ("ParamMouthForm", -0.1),
        ],
    },
    ExpressionPreset {
        id: "pout",
        label_zh: "鼓腮害羞",
        params: &[
            ("ParamEyeLOpen", 0.84),
            ("ParamEyeROpen", 0.84),
            ("ParamBrowLY", -0.2),
            ("ParamBrowRY", -0.2),
            ("ParamBrowLAngle", -0.35),
            ("ParamBrowRAngle", -0.35),
            ("ParamMouthOpenY", 0.0),
            ("ParamMouthForm", -0.55),
            ("ParamMouthPucker", 0.85),
            ("ParamCheekPuff", 0.88),
            ("ParamCheek", 0.78),
        ],
    },
    ExpressionPreset {
        id: "starry",
        label_zh: "星芒惊喜",
        params: &[
            ("ParamEyeLOpen", 1.15),
            ("ParamEyeROpen", 1.15),
            ("ParamEyeLSmile", 0.35),
            ("ParamEyeRSmile", 0.35),
            ("ParamEyeStarry", 1.0),
            ("ParamBrowLY", 0.65),
            ("ParamBrowRY", 0.65),
            ("ParamMouthOpenY", 0.58),
            ("ParamMouthForm", 0.9),
            ("ParamCheek", 0.65),
        ],
    },
    ExpressionPreset {
        id: "smug",
        label_zh: "得意坏笑",
        params: &[
            ("ParamEyeLOpen", 0.76),
            ("ParamEyeROpen", 0.76),
            ("ParamEyeLSmile", 0.4),
            ("ParamEyeRSmile", 0.4),
            ("ParamBrowLY", 0.35),
            ("ParamBrowRY", -0.15),
            ("ParamBrowLAngle", -0.35),
            ("ParamBrowRAngle", -0.1),
            ("ParamMouthOpenY", 0.16),
            ("ParamMouthForm", 0.85),
            ("ParamMouthX", 0.35),
        ],
    },
    ExpressionPreset {
        id: "blep",
        label_zh: "俏皮吐舌",
        params: &[
            ("ParamEyeLOpen", 0.0),
            ("ParamEyeROpen", 1.02),
            ("ParamEyeLSmile", 0.95),
            ("ParamEyeRSmile", 0.4),
            ("ParamMouthOpenY", 0.42),
            ("ParamMouthForm", 0.75),
            ("ParamMouthTongueOut", 1.0),
            ("ParamCheek", 0.5),
        ],
    },
    ExpressionPreset {
        id: "teary",
        label_zh: "委屈含泪",
        params: &[
            ("ParamEyeLOpen", 0.82),
            ("ParamEyeROpen", 0.82),
            ("ParamBrowLY", 0.25),
            ("ParamBrowRY", 0.25),
            ("ParamBrowLAngle", 0.75),
            ("ParamBrowRAngle", 0.75),
            ("ParamMouthOpenY", 0.15),
            ("ParamMouthForm", -0.65),
            ("ParamMouthShrug", 0.55),
            ("ParamCheek", 0.45),
        ],
    },
    ExpressionPreset {
        id: "heart",
        label_zh: "心动爱心",
        params: &[
            ("ParamEyeLOpen", 1.08),
            ("ParamEyeROpen", 1.08),
            ("ParamEyeLSmile", 0.45),
            ("ParamEyeRSmile", 0.45),
            ("ParamEyeHeart", 1.0),
            ("ParamBrowLY", 0.4),
            ("ParamBrowRY", 0.4),
            ("ParamMouthOpenY", 0.36),
            ("ParamMouthForm", 0.88),
            ("ParamCheek", 0.9),
        ],
    },
    ExpressionPreset {
        id: "gloom",
        label_zh: "黑脸无语",
        params: &[
            ("ParamEyeLOpen", 0.62),
            ("ParamEyeROpen", 0.62),
            ("ParamBrowLY", -0.45),
            ("ParamBrowRY", -0.45),
            ("ParamBrowLAngle", -0.25),
            ("ParamBrowRAngle", -0.25),
            ("ParamMouthOpenY", 0.0),
            ("ParamMouthForm", -0.45),
            ("ParamMouthPress", 0.5),
        ],
    },
    ExpressionPreset {
        id: "tsundere",
        label_zh: "傲娇生气",
        params: &[
            ("ParamEyeLOpen", 0.9),
            ("ParamEyeROpen", 0.9),
            ("ParamBrowLY", -0.42),
            ("ParamBrowRY", -0.42),
            ("ParamBrowLAngle", -0.78),
            ("ParamBrowRAngle", -0.78),
            ("ParamMouthOpenY", 0.22),
            ("ParamMouthForm", -0.6),
            ("ParamMouthShrug", 0.45),
            ("ParamCheek", 0.65),
        ],
    },
    ExpressionPreset {
        id: "shy",
        label_zh: "害羞心动",
        params: &[
            ("ParamEyeLOpen", 0.86),
            ("ParamEyeROpen", 0.86),
            ("ParamEyeLSmile", 0.38),
            ("ParamEyeRSmile", 0.38),
            ("ParamBrowLY", 0.25),
            ("ParamBrowRY", 0.25),
            ("ParamBrowLAngle", 0.55),
            ("ParamBrowRAngle", 0.55),
            ("ParamMouthOpenY", 0.12),
            ("ParamMouthForm", 0.42),
            ("ParamCheek", 0.98),
        ],
    },
];

/// Built-in toggleable expression FX preset (rendered in the right inspector's FX grid).
#[derive(Debug, Clone, Copy)]
pub struct ExpressionFxPreset {
    pub id: &'static str,
    pub label_zh: &'static str,
    pub params: &'static [(&'static str, f32)],
}

pub const EXPRESSION_FX_PRESETS: &[ExpressionFxPreset] = &[
    ExpressionFxPreset {
        id: "tear",
        label_zh: "委屈泪光",
        params: &[
            ("ParamEyeStarry", 0.55),
            ("ParamBrowLAngle", 0.6),
            ("ParamBrowRAngle", 0.6),
        ],
    },
    ExpressionFxPreset {
        id: "heart",
        label_zh: "心动爱心",
        params: &[("ParamEyeHeart", 1.0), ("ParamCheek", 0.8)],
    },
    ExpressionFxPreset {
        id: "gloom",
        label_zh: "黑脸阴影",
        params: &[("ParamBrowLY", -0.45), ("ParamBrowRY", -0.45)],
    },
    ExpressionFxPreset {
        id: "blush_lines",
        label_zh: "红晕斜线",
        params: &[("ParamCheek", 1.0)],
    },
    ExpressionFxPreset {
        id: "sweat",
        label_zh: "无语汗滴",
        params: &[("ParamBrowLY", 0.2), ("ParamBrowRY", -0.25)],
    },
    ExpressionFxPreset {
        id: "anger",
        label_zh: "生气青筋",
        params: &[
            ("ParamBrowLAngle", -0.8),
            ("ParamBrowRAngle", -0.8),
            ("ParamNoseSneer", 0.5),
        ],
    },
];

/// Built-in AIUEO mouth vowel preset.
#[derive(Debug, Clone, Copy)]
pub struct VowelPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub params: &'static [(&'static str, f32)],
}

pub const VOWEL_PRESETS: &[VowelPreset] = &[
    VowelPreset {
        id: "REST",
        label: "闭",
        params: &[
            ("ParamMouthOpenY", 0.0),
            ("ParamMouthForm", 0.15),
            ("ParamMouthFunnel", 0.0),
            ("ParamMouthPucker", 0.0),
            ("ParamMouthTongueOut", 0.0),
        ],
    },
    VowelPreset {
        id: "A",
        label: "A",
        params: &[
            ("ParamMouthOpenY", 0.95),
            ("ParamMouthForm", 0.45),
            ("ParamMouthFunnel", 0.15),
            ("ParamMouthPucker", 0.0),
        ],
    },
    VowelPreset {
        id: "I",
        label: "I",
        params: &[
            ("ParamMouthOpenY", 0.34),
            ("ParamMouthForm", 1.0),
            ("ParamMouthFunnel", 0.0),
            ("ParamMouthPucker", 0.0),
        ],
    },
    VowelPreset {
        id: "U",
        label: "U",
        params: &[
            ("ParamMouthOpenY", 0.36),
            ("ParamMouthForm", -0.25),
            ("ParamMouthFunnel", 0.35),
            ("ParamMouthPucker", 0.92),
        ],
    },
    VowelPreset {
        id: "E",
        label: "E",
        params: &[
            ("ParamMouthOpenY", 0.58),
            ("ParamMouthForm", 0.62),
            ("ParamMouthFunnel", 0.08),
            ("ParamMouthPucker", 0.0),
        ],
    },
    VowelPreset {
        id: "O",
        label: "O",
        params: &[
            ("ParamMouthOpenY", 0.78),
            ("ParamMouthForm", -0.18),
            ("ParamMouthFunnel", 0.92),
            ("ParamMouthPucker", 0.45),
        ],
    },
];
