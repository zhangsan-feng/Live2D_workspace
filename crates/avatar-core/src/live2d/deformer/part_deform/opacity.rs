use super::super::{anchors::UnifiedAnchors, eye_lids::Lids};
use super::{FrameKinematics, Live2DParams, PartRole, RigManifest, RuntimePart};
use crate::live2d::keyforms::eval_blend_scalar;
use crate::live2d::math::{clamp01, eval_angle_fade, star_alpha};

pub(super) fn apply(
    part: &mut RuntimePart,
    p: &Live2DParams,
    manifest: &RigManifest,
    anchors: &UnifiedAnchors,
    kin: &FrameKinematics,
    lids: Option<Lids<'_>>,
) {
    let role = part.role;
    let b = part.meta.bounds;
    let is_left = part.side_sign >= 0;
    // 2. Compute live opacity and shader effect parameters.
    let mut opacity = part.meta.opacity;
    let mut led_glow = 0.0f32;
    let mut cheek_blush = 0.0f32;
    let mut sparkle_boost = 0.0f32;
    let eye_open = if is_left { kin.open_l } else { kin.open_r };
    let eye_closed_f = if is_left {
        kin.closed_factor_l
    } else {
        kin.closed_factor_r
    };

    match role {
        role if lids.is_some() && crate::live2d::roles::is_eye_role(role) => {}
        PartRole::EyeClosed => opacity = clamp01(part.meta.opacity) * clamp01(eye_closed_f),
        PartRole::EyeSclera
        | PartRole::EyeIris
        | PartRole::EyePupil
        | PartRole::EyeHighlightMain
        | PartRole::EyeHighlightSub
        | PartRole::EyeLashesUpper
        | PartRole::EyeLashesLower
        | PartRole::EyeGeneric => {
            let close_fade = if eye_open < 0.16 {
                ((eye_open - 0.04) / 0.12).max(0.0)
            } else {
                1.0
            };
            opacity *= (1.0 - eye_closed_f * 1.15).max(0.0) * close_fade;
        }
        PartRole::EyeStarry => {
            opacity = star_alpha(part.meta.opacity, kin.starry, eye_closed_f, eye_open);
        }
        PartRole::EyeCrease => {
            opacity *= (1.0 - eye_closed_f * 0.7).max(0.28);
        }
        PartRole::MouthClosed => opacity *= kin.closed_mouth_alpha,
        PartRole::MouthPout => opacity *= kin.pout_alpha,
        PartRole::MouthTongue => {
            opacity = kin.tongue.inner_alpha(
                part.meta.opacity * kin.fine.cavity_alpha,
                kin.open_alpha,
                kin.pout_blend,
            );
        }
        PartRole::MouthCavity => {
            let dim = if part.meta.id.starts_with("mouth_lip_open") {
                1.0
            } else {
                kin.fine.cavity_alpha
            };
            opacity *= kin.open_alpha * (1.0 - kin.pout_blend) * dim;
        }
        PartRole::MouthTongueOut => {
            opacity = kin
                .tongue
                .out_layer_alpha(part.meta.opacity, kin.open_alpha);
        }
        PartRole::MouthTeeth => {
            opacity *= kin.open_alpha * (1.0 - kin.pout_blend) * kin.fine.teeth_alpha;
        }
        PartRole::MouthGeneric => {
            opacity *= kin.open_alpha.max(0.15) * kin.fine.cavity_alpha;
        }
        _ => {}
    }

    if role == PartRole::CatEar && part.meta.led_glow.unwrap_or(manifest.capabilities.led_glow) {
        led_glow = ((p.get("ParamCatEarGlow") - 0.45) * 0.95).max(0.0);
    }
    if role == PartRole::Butterfly {
        sparkle_boost =
            0.25 + (kin.smile_l + kin.smile_r) * 0.2 + p.get("ParamCatEarBounce").abs() * 0.35;
    }
    if role == PartRole::FaceBase && part.meta.role_as.is_none() && !anchors.has_dedicated_blush {
        let mut cb = p.get("ParamCheek").max(0.0);
        if let Some(curve) = manifest.render.cheek_curve {
            cb = cb.min(1.0).powf(curve);
        }
        cheek_blush = cb;
    }
    if role == PartRole::Blush {
        opacity *= (0.2 + p.get("ParamCheek") * 0.68).clamp(0.15, 0.88);
    }
    if matches!(
        role,
        PartRole::EyeHighlightMain | PartRole::EyeHighlightSub | PartRole::EyeStarry
    ) {
        sparkle_boost = 0.7 + (kin.smile_l + kin.smile_r) * 0.35 + kin.starry * 0.45;
    } else if part.is_iris_glow {
        sparkle_boost = 0.42 + (kin.smile_l + kin.smile_r) * 0.25 + kin.starry * 0.35;
    } else if part.is_tail_glow {
        sparkle_boost = 0.22 + p.get("ParamTailSway").abs() * 0.25;
    }
    if role == PartRole::NeckShadow && !kin.collar_pinned {
        opacity *= (0.72 - kin.ay * 0.35).clamp(0.35, 1.0);
    }
    if let Some(fade) = part.meta.angle_opacity {
        let (ax_d, ay_d) = if kin.turn_on {
            (kin.angle_x_deg, kin.angle_y_deg)
        } else {
            (0.0, 0.0)
        };
        opacity *= eval_angle_fade(fade, ax_d, ay_d);
    }
    for ob in &part.opacity_blends {
        opacity += eval_blend_scalar(&ob.keys, &ob.values, p.get(&ob.param));
    }
    if let Some(lids) = lids {
        opacity = lids.opacity(role, part.meta.opacity, kin.starry, opacity);
    }
    part.live_opacity = opacity.clamp(0.0, 1.0);
    part.live_led_glow = led_glow;
    part.live_cheek_blush = cheek_blush;
    part.live_sparkle_boost = sparkle_boost;
    part.live_v_clip = if role == PartRole::MouthTongueOut {
        kin.tongue.out_layer_cut(b.h)
    } else {
        [-1.0, 0.0]
    };
}
