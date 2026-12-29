//! Automatic cel-shaded 3D hand palette sampling with bare-skin and glove auto-detection.
//!
//! Inspects `hand_R*`/`hand_L*` textures first (or the distal bottom 25% of `arm_R`/`arm_L`
//! on unsplit-arm models) and distinguishes warm bare skin from dark/light/colored gloves
//! so 3D hands automatically match both bare-handed and gloved characters.

use avatar_asset::live2d::LoadedPartTexture;
use avatar_core::live2d::hand3d::Hand3DPalette;

#[inline]
fn luma(rgb: [f32; 3]) -> f32 {
    0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2]
}

#[inline]
fn is_warm_skin(rgb: [f32; 3]) -> bool {
    let l = luma(rgb);
    l > 0.52 && rgb[0] >= rgb[1] * 0.94 && rgb[0] > rgb[2] + 0.025
}

fn collect_pixels(
    tex: &LoadedPartTexture,
    v_min: f32,
    all_out: &mut Vec<(f32, [f32; 3])>,
    warm_out: &mut Vec<(f32, [f32; 3])>,
    ink_out: &mut Vec<(f32, [f32; 3])>,
) {
    let w = tex.width as usize;
    let h = tex.height as usize;
    if w == 0 || h == 0 || tex.rgba8_premul.len() < w * h * 4 {
        return;
    }
    let y_start = ((h as f32) * v_min.clamp(0.0, 0.95)).floor() as usize;
    let row_count = h.saturating_sub(y_start).max(1);
    let total_px = w * row_count;
    let step = (total_px / 2400).max(1);
    let start_byte = y_start * w * 4;
    for chunk in tex.rgba8_premul[start_byte..].chunks_exact(4).step_by(step) {
        let a = chunk[3];
        if a < 215 {
            continue;
        }
        let alpha = a as f32 / 255.0;
        let rgb = [
            (chunk[0] as f32 / 255.0 / alpha).min(1.0),
            (chunk[1] as f32 / 255.0 / alpha).min(1.0),
            (chunk[2] as f32 / 255.0 / alpha).min(1.0),
        ];
        let l = luma(rgb);
        all_out.push((l, rgb));
        if is_warm_skin(rgb) {
            warm_out.push((l, rgb));
        } else if l < 0.44 {
            ink_out.push((l, rgb));
        }
    }
}

fn percentile(sorted: &[(f32, [f32; 3])], pct: usize) -> [f32; 3] {
    let idx = ((sorted.len().saturating_sub(1)) * pct) / 100;
    sorted[idx].1
}

fn build_glove_palette(
    all_samples: &mut [(f32, [f32; 3])],
    ink_samples: &mut [(f32, [f32; 3])],
) -> Hand3DPalette {
    all_samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let median_luma = all_samples[all_samples.len() / 2].0;

    if median_luma < 0.28 {
        // Dark glove mode (black / charcoal / dark navy leather or fabric gloves):
        // lift lit side slightly above pure black so finger creases remain crisp.
        let raw_hi = percentile(all_samples, 82);
        let raw_lo = percentile(all_samples, 34);
        let hi_max = raw_hi[0].max(raw_hi[1]).max(raw_hi[2]);
        let lift = if hi_max < 0.18 {
            0.18 - hi_max
        } else {
            0.0
        };
        let skin_light = [
            (raw_hi[0] + lift * 0.90).min(1.0),
            (raw_hi[1] + lift * 0.92).min(1.0),
            (raw_hi[2] + lift * 1.05).min(1.0),
        ];
        let skin_shadow = [
            raw_lo[0].min(skin_light[0] * 0.68),
            raw_lo[1].min(skin_light[1] * 0.68),
            raw_lo[2].min(skin_light[2] * 0.72),
        ];
        let raw_ink = percentile(all_samples, 6);
        let ink_color = [
            raw_ink[0].min(0.10),
            raw_ink[1].min(0.10),
            raw_ink[2].min(0.12),
        ];
        return Hand3DPalette {
            skin_light,
            skin_shadow,
            ink_color,
            nail_tint: skin_light,
        };
    }

    // Light or colored glove mode (white silk, red, blue, purple, gold, etc.):
    // drop darkest 12% outline pixels when sampling fill tones.
    let fill_start = (all_samples.len() * 12) / 100;
    let fill = &all_samples[fill_start..];
    let hi = percentile(fill, 76);
    let lo = percentile(fill, 22);
    let hi_max = hi[0].max(hi[1]).max(hi[2]).max(1e-4);
    let hi_min = hi[0].min(hi[1]).min(hi[2]);
    let sat = (hi_max - hi_min) / hi_max;
    // Neutral/white gloves get a delicate cool-lavender anime cel shadow;
    // colored gloves deepen saturation cleanly in shadow.
    let shadow_mul = if sat < 0.12 {
        [0.83, 0.85, 0.91]
    } else {
        [0.82, 0.78, 0.84]
    };
    let skin_shadow = [
        lo[0].min(hi[0] * shadow_mul[0]),
        lo[1].min(hi[1] * shadow_mul[1]),
        lo[2].min(hi[2] * shadow_mul[2]),
    ];

    let hi_l = luma(hi);
    let ink_color = if ink_samples.len() >= 8 {
        ink_samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let candidate = percentile(ink_samples, 25);
        if luma(candidate) < hi_l * 0.55 {
            candidate
        } else {
            [
                skin_shadow[0] * 0.42,
                skin_shadow[1] * 0.40,
                skin_shadow[2] * 0.45,
            ]
        }
    } else {
        [
            skin_shadow[0] * 0.42,
            skin_shadow[1] * 0.40,
            skin_shadow[2] * 0.45,
        ]
    };

    Hand3DPalette {
        skin_light: hi,
        skin_shadow,
        ink_color,
        nail_tint: hi,
    }
}

/// Automatically extracts skin or glove light, shadow, and anime ink tones from the
/// character's hand/arm textures so 3D cel-shaded hands match the illustration.
pub(crate) fn sample_hand_palette(textures: &[LoadedPartTexture]) -> Hand3DPalette {
    let mut hand_all = Vec::new();
    let mut hand_warm = Vec::new();
    let mut hand_ink = Vec::new();

    // 1. Primary source: dedicated `hand_R*` / `hand_L*` textures.
    let has_split_hands = textures
        .iter()
        .any(|t| t.part_id.starts_with("hand_R") || t.part_id.starts_with("hand_L"));
    if has_split_hands {
        for tex in textures {
            if tex.part_id.starts_with("hand_R") || tex.part_id.starts_with("hand_L") {
                collect_pixels(tex, 0.0, &mut hand_all, &mut hand_warm, &mut hand_ink);
            }
        }
    } else {
        // Unsplit arm+hand models: sample the bottom 25% distal hand region of `arm_R`/`arm_L`.
        for tex in textures {
            if tex.part_id == "arm_R"
                || tex.part_id == "arm_L"
                || tex.part_id.ends_with("_forearm")
            {
                collect_pixels(tex, 0.75, &mut hand_all, &mut hand_warm, &mut hand_ink);
            }
        }
    }

    // Detect gloved hand vs bare skin hand when hand pixels are available.
    if hand_all.len() >= 24 {
        let skin_ratio = hand_warm.len() as f32 / hand_all.len() as f32;
        if skin_ratio < 0.45 {
            return build_glove_palette(&mut hand_all, &mut hand_ink);
        }
    }

    // Bare skin mode: supplement with arm & face textures for stable warm tones & ink.
    let mut warm_samples = hand_warm;
    let mut ink_samples = hand_ink;
    let mut discard_all = Vec::new();
    for tex in textures {
        if tex.part_id == "arm_R" || tex.part_id == "arm_L" || tex.part_id == "face_base" {
            collect_pixels(tex, 0.0, &mut discard_all, &mut warm_samples, &mut ink_samples);
        }
    }

    let mut out = Hand3DPalette::default();
    if warm_samples.len() >= 24 {
        warm_samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let hi = percentile(&warm_samples, 74);
        let lo = percentile(&warm_samples, 22);
        out.skin_light = hi;
        // Soft warm rosy anime shadow: never muddy dark, always gently pink-shifted.
        let rosy = [hi[0] * 0.96, hi[1] * 0.84, hi[2] * 0.84];
        out.skin_shadow = [
            (lo[0] * 0.45 + rosy[0] * 0.55).clamp(hi[0] * 0.80, hi[0] * 0.97),
            (lo[1] * 0.45 + rosy[1] * 0.55).clamp(hi[1] * 0.72, hi[1] * 0.88),
            (lo[2] * 0.45 + rosy[2] * 0.55).clamp(hi[2] * 0.72, hi[2] * 0.88),
        ];
    }
    if ink_samples.len() >= 12 {
        ink_samples.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let sampled = percentile(&ink_samples, 45);
        // Keep bare-skin linework warm rosy-brown (matching delicate anime illustration outlines).
        let warm_line = [
            out.skin_shadow[0] * 0.60,
            out.skin_shadow[1] * 0.44,
            out.skin_shadow[2] * 0.44,
        ];
        out.ink_color = [
            (sampled[0] * 0.45 + warm_line[0] * 0.55).clamp(0.26, 0.62),
            (sampled[1] * 0.45 + warm_line[1] * 0.55).clamp(0.16, 0.46),
            (sampled[2] * 0.45 + warm_line[2] * 0.55).clamp(0.16, 0.46),
        ];
    } else {
        out.ink_color = [
            out.skin_shadow[0] * 0.58,
            out.skin_shadow[1] * 0.42,
            out.skin_shadow[2] * 0.42,
        ];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_tex(part_id: &str, w: u32, h: u32, fill: [u8; 4]) -> LoadedPartTexture {
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rgba.extend_from_slice(&fill);
        }
        LoadedPartTexture {
            part_id: part_id.to_owned(),
            width: w,
            height: h,
            rgba8_premul: rgba,
        }
    }

    #[test]
    fn detects_bare_skin_black_white_and_colored_gloves() {
        // 1. Bare warm skin hand
        let skin = sample_hand_palette(&[make_tex("hand_R", 16, 16, [246, 212, 198, 255])]);
        assert!(skin.skin_light[0] > 0.92 && skin.skin_light[0] > skin.skin_light[2] + 0.1);

        // 2. Black / dark leather glove (must NOT fall back to peach skin)
        let black = sample_hand_palette(&[make_tex("hand_R", 16, 16, [28, 30, 38, 255])]);
        assert!(black.skin_light[0] < 0.30, "black glove light={:?}", black.skin_light);
        assert!(black.skin_shadow[0] < black.skin_light[0]);
        assert!(black.ink_color[0] <= 0.10);

        // 3. White silk glove (neutral cool-white, not peach)
        let white = sample_hand_palette(&[make_tex("hand_L", 16, 16, [244, 246, 252, 255])]);
        assert!(white.skin_light[2] >= white.skin_light[0]);
        assert!(white.skin_shadow[2] > white.skin_shadow[0]);

        // 4. Red anime glove
        let red = sample_hand_palette(&[make_tex("hand_R", 16, 16, [195, 36, 48, 255])]);
        assert!(red.skin_light[0] > 0.70 && red.skin_light[1] < 0.20);
        assert!(red.skin_shadow[0] < red.skin_light[0]);
    }

    #[test]
    fn unsplit_arm_samples_distal_glove_instead_of_upper_skin() {
        let w = 16u32;
        let h = 32u32;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            // Top 75% warm skin forearm, bottom 25% dark navy glove hand.
            let px = if y < 24 {
                [246, 214, 198, 255]
            } else {
                [26, 36, 72, 255]
            };
            for _ in 0..w {
                rgba.extend_from_slice(&px);
            }
        }
        let arm = LoadedPartTexture {
            part_id: "arm_R".to_owned(),
            width: w,
            height: h,
            rgba8_premul: rgba,
        };
        let pal = sample_hand_palette(&[arm]);
        assert!(
            pal.skin_light[2] > pal.skin_light[0] && pal.skin_light[0] < 0.35,
            "distal dark-navy glove should be detected on unsplit arm, got {:?}",
            pal
        );
    }
}
