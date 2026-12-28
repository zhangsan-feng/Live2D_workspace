//! White-matte edge decontamination and hair background-pocket cleanup for Live2D part PNGs.
//!
//! Ported from upstream `langcore-live2d-studio/scripts/rigkit/index.mjs` (`decontaminateEdges`)
//! and extended with a color-guarded hair pocket remover so enclosed white background holes
//! trapped inside dark/colored hair strands disappear cleanly on dark backdrops without
//! affecting white hair, sclera, teeth, or white garments.

use super::artwork::{AlphaBounds, heal_sclera_pinholes};
use std::collections::VecDeque;

const WHITE_KEY: [f32; 3] = [255.0, 255.0, 255.0];

/// Options matching upstream `decontaminateEdges` matte-unmixing parameters.
#[derive(Debug, Clone, Copy)]
pub struct DecontaminateOptions {
    pub key_rgb: [f32; 3],
    pub edge_ring: usize,
    pub fg_radius: usize,
    pub transparent_threshold: u8,
    pub min_alpha: u8,
    pub max_alpha: u8,
    pub interior_alpha: u8,
    pub min_key_dist: f32,
    pub max_projection: f32,
    pub residual_ratio: f32,
    pub residual_bias: f32,
    pub min_unmix_denom: f32,
    pub update_alpha: bool,
}

impl Default for DecontaminateOptions {
    fn default() -> Self {
        Self {
            key_rgb: WHITE_KEY,
            edge_ring: 3,
            fg_radius: 5,
            transparent_threshold: 4,
            min_alpha: 1,
            max_alpha: 250,
            interior_alpha: 250,
            min_key_dist: 60.0,
            max_projection: 0.97,
            residual_ratio: 0.35,
            residual_bias: 12.0,
            min_unmix_denom: 0.35,
            update_alpha: false,
        }
    }
}

/// Returns true for hair strand layers where enclosed pure-white matte pockets can remain
/// from outer-edge background keying, excluding hair accessories/ribbons.
pub fn is_hair_strand_part(part_id: &str, group: &str) -> bool {
    let id = part_id.to_ascii_lowercase();
    let grp = group.to_ascii_lowercase();
    if id.contains("hairpin")
        || id.contains("ribbon")
        || id.contains("ornament")
        || id.contains("flower")
        || id.contains("bow")
        || id.contains("clip")
        || id.contains("accessory")
        || id.contains("glow")
    {
        return false;
    }
    if grp == "hair" {
        return true;
    }
    if grp == "accessory" || grp == "headwear" || grp == "eyes" || grp == "mouth" || grp == "face" {
        return false;
    }
    id.contains("hair") || id.contains("bangs") || id.contains("ahoge")
}

/// Cleans straight RGBA8 part artwork before premultiplication:
/// 1. For colored/dark hair layers, keys enclosed/recessed pure-white matte pockets and unmixes
///    their 2px antialiased border against neighboring hair colors.
/// 2. For all non-mask layers, runs upstream `decontaminateEdges` against `[255, 255, 255]`
///    on semi-transparent contour pixels (`alpha 1..=250`), leaving opaque interiors untouched.
pub fn clean_part_artwork_in_place(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    part_id: &str,
    group: &str,
    mask_only: bool,
) {
    if let Some(bounds) = AlphaBounds::scan(rgba, width as usize, height as usize) {
        clean_part_with_bounds(
            rgba,
            width as usize,
            height as usize,
            part_id,
            group,
            mask_only,
            part_id
                .split('_')
                .any(|token| token.eq_ignore_ascii_case("sclera")),
            bounds,
        );
    }
}

/// Reuse the decoder's alpha scan rather than scanning every full-resolution layer again.
pub(super) fn clean_part_with_bounds(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    part_id: &str,
    group: &str,
    mask_only: bool,
    is_sclera: bool,
    bounds: AlphaBounds,
) {
    if mask_only {
        return;
    }
    if is_sclera {
        heal_sclera_pinholes(rgba, w, h, bounds);
    }
    let hair = is_hair_strand_part(part_id, group);
    if hair {
        remove_hair_pockets_in_bounds(rgba, w, h, bounds);
    }
    // Default matte unmixing only operates on partially covered pixels. Hair cleanup may
    // have created a new soft border, so still run that route even for originally opaque hair.
    if bounds.has_partial || hair {
        decontaminate_in_bounds(rgba, w, h, DecontaminateOptions::default(), bounds);
    }
}

#[inline]
fn rgb_luma(r: u8, g: u8, b: u8) -> f32 {
    0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32
}

#[inline]
fn rgb_chroma(r: u8, g: u8, b: u8) -> u8 {
    r.max(g).max(b) - r.min(g).min(b)
}

#[inline]
fn is_white_core(r: u8, g: u8, b: u8, a: u8) -> bool {
    a >= 24 && r.min(g).min(b) >= 247 && rgb_chroma(r, g, b) <= 8
}

#[inline]
fn is_white_pocket(r: u8, g: u8, b: u8, a: u8) -> bool {
    a >= 16 && rgb_luma(r, g, b) >= 236.0 && rgb_chroma(r, g, b) <= 13
}

/// Removes enclosed/recessed white background pockets from colored hair layers while protecting
/// genuine white/silver hair via a whole-layer color guard.
pub fn remove_hair_white_matte_pockets(rgba: &mut [u8], w: usize, h: usize) {
    if let Some(bounds) = AlphaBounds::scan(rgba, w, h) {
        remove_hair_pockets_in_bounds(rgba, w, h, bounds);
    }
}

fn remove_hair_pockets_in_bounds(rgba: &mut [u8], w: usize, h: usize, bounds: AlphaBounds) {
    let (bx0, by0, bx1, by1) = bounds.padded(w, h, 6);
    let bw = bx1 - bx0;
    let bh = by1 - by0;
    let n = bw * bh;

    let mut opaque_count = 0usize;
    let mut non_white_count = 0usize;
    let mut sum_luma = 0.0f64;
    let mut sum_chroma = 0.0f64;

    for ly in 0..bh {
        let row = (by0 + ly) * w * 4 + bx0 * 4;
        for lx in 0..bw {
            let i = row + lx * 4;
            let a = rgba[i + 3];
            if a < 200 {
                continue;
            }
            opaque_count += 1;
            let (r, g, b) = (rgba[i], rgba[i + 1], rgba[i + 2]);
            let luma = rgb_luma(r, g, b);
            let chroma = rgb_chroma(r, g, b);
            if !(luma >= 232.0 && chroma <= 20) {
                non_white_count += 1;
                sum_luma += luma as f64;
                sum_chroma += chroma as f64;
            }
        }
    }

    if opaque_count < 32 || non_white_count * 100 < opaque_count * 45 {
        return;
    }
    let avg_luma = sum_luma / non_white_count as f64;
    let avg_chroma = sum_chroma / non_white_count as f64;
    // White or silver hair has high luminance and low chroma; leave it completely untouched.
    if avg_chroma < 22.0 && avg_luma > 188.0 {
        return;
    }

    let mut visited = vec![0u8; n];
    let mut queue = VecDeque::new();
    let mut component = Vec::new();
    let mut removed_any = false;

    for start in 0..n {
        if visited[start] != 0 {
            continue;
        }
        let lx = start % bw;
        let ly = start / bw;
        let gi = ((by0 + ly) * w + (bx0 + lx)) * 4;
        if !is_white_pocket(rgba[gi], rgba[gi + 1], rgba[gi + 2], rgba[gi + 3]) {
            continue;
        }

        visited[start] = 1;
        queue.clear();
        component.clear();
        queue.push_back(start);

        let mut core_count = 0usize;
        let mut touches_transparent = false;

        while let Some(p) = queue.pop_front() {
            let px = p % bw;
            let py = p / bw;
            let idx = ((by0 + py) * w + (bx0 + px)) * 4;
            if is_white_core(rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]) {
                core_count += 1;
            }
            component.push(p);

            for (dx, dy) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                let nx = px as isize + dx;
                let ny = py as isize + dy;
                if nx < 0 || ny < 0 || nx >= bw as isize || ny >= bh as isize {
                    touches_transparent = true;
                    continue;
                }
                let q = ny as usize * bw + nx as usize;
                let qidx = ((by0 + ny as usize) * w + (bx0 + nx as usize)) * 4;
                if rgba[qidx + 3] <= 4 {
                    touches_transparent = true;
                    continue;
                }
                if visited[q] == 0
                    && is_white_pocket(rgba[qidx], rgba[qidx + 1], rgba[qidx + 2], rgba[qidx + 3])
                {
                    visited[q] = 1;
                    queue.push_back(q);
                }
            }
        }

        let area = component.len();
        let is_background_pocket = core_count >= 6
            && ((area >= 14 && core_count * 3 >= area) || (touches_transparent && area >= 6));

        if !is_background_pocket {
            continue;
        }

        for &p in &component {
            let px = p % bw;
            let py = p / bw;
            let idx = ((by0 + py) * w + (bx0 + px)) * 4;
            rgba[idx] = 0;
            rgba[idx + 1] = 0;
            rgba[idx + 2] = 0;
            rgba[idx + 3] = 0;
        }
        removed_any = true;
    }

    if removed_any {
        // Softly unmix the 2px border immediately around newly carved pockets so strand edges
        // stay smooth and free of pale matte halos.
        decontaminate_in_bounds(
            rgba,
            w,
            h,
            DecontaminateOptions {
                edge_ring: 2,
                fg_radius: 4,
                max_alpha: 255,
                interior_alpha: 250,
                update_alpha: true,
                ..DecontaminateOptions::default()
            },
            bounds,
        );
    }
}

/// Generalized edge color decontamination (foreground color estimation + matte unmixing).
///
/// Faithfully ports upstream `rigkit/index.mjs:decontaminateEdges`, operating only inside the
/// active alpha bounding box for fast parallel loading on 300+ layer rigs.
pub fn decontaminate_edges_in_place(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    opts: DecontaminateOptions,
) {
    if let Some(bounds) = AlphaBounds::scan(rgba, w, h) {
        decontaminate_in_bounds(rgba, w, h, opts, bounds);
    }
}

fn decontaminate_in_bounds(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    opts: DecontaminateOptions,
    bounds: AlphaBounds,
) {
    if opts.edge_ring == 0 {
        return;
    }
    let pad = opts
        .fg_radius
        .saturating_add(opts.edge_ring)
        .saturating_add(1);
    let (bx0, by0, bx1, by1) = bounds.padded(w, h, pad);
    let bw = bx1 - bx0;
    let bh = by1 - by0;
    let n = bw * bh;

    let mut dist = vec![255u8; n];
    for ly in 0..bh {
        let row = (by0 + ly) * w * 4 + bx0 * 4;
        for lx in 0..bw {
            if rgba[row + lx * 4 + 3] <= opts.transparent_threshold {
                dist[ly * bw + lx] = 0;
            }
        }
    }

    // Seed only transparent pixels adjacent to non-transparent pixels (matches upstream).
    let mut frontier = Vec::new();
    for ly in 0..bh {
        let up = if ly > 0 { -(bw as isize) } else { 0 };
        let down = if ly + 1 < bh { bw as isize } else { 0 };
        for lx in 0..bw {
            let p = ly * bw + lx;
            if dist[p] != 0 {
                continue;
            }
            let left = if lx > 0 { -1isize } else { 0 };
            let right = if lx + 1 < bw { 1isize } else { 0 };
            let pi = p as isize;
            if dist[(pi + left) as usize] != 0
                || dist[(pi + right) as usize] != 0
                || dist[(pi + up) as usize] != 0
                || dist[(pi + down) as usize] != 0
                || dist[(pi + up + left) as usize] != 0
                || dist[(pi + up + right) as usize] != 0
                || dist[(pi + down + left) as usize] != 0
                || dist[(pi + down + right) as usize] != 0
            {
                frontier.push(p);
            }
        }
    }

    let edge_ring_u8 = opts.edge_ring.min(254) as u8;
    let mut candidates = Vec::new();
    let mut next = Vec::new();
    for d in 1..=edge_ring_u8 {
        if frontier.is_empty() {
            break;
        }
        next.clear();
        for &p in &frontier {
            let px = p % bw;
            let py = p / bw;
            let y0 = py.saturating_sub(1);
            let y1 = (py + 1).min(bh - 1);
            let x0 = px.saturating_sub(1);
            let x1 = (px + 1).min(bw - 1);
            for yy in y0..=y1 {
                let rbase = yy * bw;
                for xx in x0..=x1 {
                    let q = rbase + xx;
                    if dist[q] == 255 {
                        dist[q] = d;
                        next.push(q);
                        let alpha = rgba[((by0 + yy) * w + bx0 + xx) * 4 + 3];
                        if alpha >= opts.min_alpha && alpha <= opts.max_alpha {
                            candidates.push(q);
                        }
                    }
                }
            }
        }
        std::mem::swap(&mut frontier, &mut next);
    }
    if candidates.is_empty() {
        return;
    }

    let [kr, kg, kb] = opts.key_rgb;
    let min_key_dist_sq = opts.min_key_dist * opts.min_key_dist;
    // Snapshot source colors in the bbox so updates never bleed into neighboring foreground estimates.
    let mut src_box = vec![0u8; n * 4];
    for ly in 0..bh {
        let src_start = ((by0 + ly) * w + bx0) * 4;
        let dst_start = ly * bw * 4;
        src_box[dst_start..dst_start + bw * 4]
            .copy_from_slice(&rgba[src_start..src_start + bw * 4]);
    }

    for p in candidates {
        let d = dist[p];
        let si = p * 4;
        let mut a = src_box[si + 3];
        if a < opts.min_alpha || a > opts.max_alpha {
            continue;
        }
        let mut r = src_box[si] as f32;
        let mut g = src_box[si + 1] as f32;
        let mut b = src_box[si + 2] as f32;

        let px = p % bw;
        let py = p / bw;
        let y0 = py.saturating_sub(opts.fg_radius);
        let y1 = (py + opts.fg_radius).min(bh - 1);
        let x0 = px.saturating_sub(opts.fg_radius);
        let x1 = (px + opts.fg_radius).min(bw - 1);

        let (mut fr, mut fg, mut fb, mut fn_cnt) = (0.0f32, 0.0f32, 0.0f32, 0u32);
        let (mut fbr, mut fbg, mut fbb, mut fbn_cnt) = (0.0f32, 0.0f32, 0.0f32, 0u32);

        for yy in y0..=y1 {
            let rbase = yy * bw;
            for xx in x0..=x1 {
                let q = rbase + xx;
                let qi = q * 4;
                if src_box[qi + 3] < opts.interior_alpha {
                    continue;
                }
                if dist[q] == 255 {
                    fr += src_box[qi] as f32;
                    fg += src_box[qi + 1] as f32;
                    fb += src_box[qi + 2] as f32;
                    fn_cnt += 1;
                } else if !opts.update_alpha && dist[q] > d {
                    fbr += src_box[qi] as f32;
                    fbg += src_box[qi + 1] as f32;
                    fbb += src_box[qi + 2] as f32;
                    fbn_cnt += 1;
                }
            }
        }

        if fn_cnt == 0 && fbn_cnt > 0 {
            fr = fbr;
            fg = fbg;
            fb = fbb;
            fn_cnt = fbn_cnt;
        }
        if fn_cnt == 0 {
            continue;
        }

        let inv = 1.0 / fn_cnt as f32;
        fr *= inv;
        fg *= inv;
        fb *= inv;

        let vr = fr - kr;
        let vg = fg - kg;
        let vb = fb - kb;
        let len2 = vr * vr + vg * vg + vb * vb;
        if len2 <= min_key_dist_sq {
            continue;
        }

        let cr = r - kr;
        let cg = g - kg;
        let cb = b - kb;
        let t = (cr * vr + cg * vg + cb * vb) / len2;
        let er = cr - t * vr;
        let eg = cg - t * vg;
        let eb = cb - t * vb;
        let residual = (er * er + eg * eg + eb * eb).sqrt();

        if t >= opts.max_projection
            || residual >= opts.residual_ratio * len2.sqrt() + opts.residual_bias
        {
            continue;
        }

        let af = t.clamp(0.0, 1.0);
        if opts.update_alpha {
            let na = (255.0 * af).round().clamp(0.0, 255.0) as u8;
            if na < a {
                a = na;
                if af > 0.02 {
                    r = ((r - (1.0 - af) * kr) / af).round().clamp(0.0, 255.0);
                    g = ((g - (1.0 - af) * kg) / af).round().clamp(0.0, 255.0);
                    b = ((b - (1.0 - af) * kb) / af).round().clamp(0.0, 255.0);
                } else {
                    r = 0.0;
                    g = 0.0;
                    b = 0.0;
                }
            }
        } else {
            let denom = af.max(opts.min_unmix_denom);
            r = (fr + er / denom).round().clamp(0.0, 255.0);
            g = (fg + eg / denom).round().clamp(0.0, 255.0);
            b = (fb + eb / denom).round().clamp(0.0, 255.0);
        }

        let gi = ((by0 + py) * w + (bx0 + px)) * 4;
        rgba[gi] = r as u8;
        rgba[gi + 1] = g as u8;
        rgba[gi + 2] = b as u8;
        rgba[gi + 3] = a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_rgba(w: usize, h: usize, mut paint: impl FnMut(usize, usize) -> [u8; 4]) -> Vec<u8> {
        let mut buf = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) * 4;
                buf[i..i + 4].copy_from_slice(&paint(x, y));
            }
        }
        buf
    }

    #[test]
    fn removes_white_fringe_on_dark_edges_and_preserves_opaque_and_white_lace() {
        let dark_outline = [40u8, 52, 84];
        let interior = [56u8, 74, 130];
        let alpha_edge = 90u8;
        let af = alpha_edge as f32 / 255.0;
        let fringe = [
            (dark_outline[0] as f32 * af + 255.0 * (1.0 - af)).round() as u8,
            (dark_outline[1] as f32 * af + 255.0 * (1.0 - af)).round() as u8,
            (dark_outline[2] as f32 * af + 255.0 * (1.0 - af)).round() as u8,
        ];

        let mut img = make_rgba(32, 32, |x, y| {
            let inside = |lo, hi| x >= lo && x <= hi && y >= lo && y <= hi;
            if inside(10, 21) {
                [interior[0], interior[1], interior[2], 255]
            } else if inside(7, 24) {
                [dark_outline[0], dark_outline[1], dark_outline[2], 255]
            } else if inside(6, 25) {
                [fringe[0], fringe[1], fringe[2], alpha_edge]
            } else {
                [0, 0, 0, 0]
            }
        });
        let before = img.clone();
        let before_luma = rgb_luma(fringe[0], fringe[1], fringe[2]);

        decontaminate_edges_in_place(&mut img, 32, 32, DecontaminateOptions::default());

        for (x, y) in [(6, 15), (25, 15), (15, 6), (15, 25)] {
            let i = (y * 32 + x) * 4;
            assert_eq!(img[i + 3], alpha_edge);
            let after_luma = rgb_luma(img[i], img[i + 1], img[i + 2]);
            assert!(
                after_luma < before_luma - 80.0 && after_luma < 110.0,
                "expected dark edge luma drop, before={before_luma} after={after_luma}"
            );
        }
        for i in (0..img.len()).step_by(4) {
            if before[i + 3] == 255 {
                assert_eq!(&img[i..i + 4], &before[i..i + 4]);
            }
        }

        // Genuine white lace must remain untouched.
        let mut lace = make_rgba(20, 20, |x, y| {
            let inside = |lo, hi| x >= lo && x <= hi && y >= lo && y <= hi;
            if inside(5, 14) {
                [238, 240, 248, 255]
            } else if inside(4, 15) {
                [245, 246, 250, 120]
            } else {
                [0, 0, 0, 0]
            }
        });
        let lace_before = lace.clone();
        decontaminate_edges_in_place(&mut lace, 20, 20, DecontaminateOptions::default());
        assert_eq!(lace, lace_before);
    }

    #[test]
    fn clears_enclosed_white_pocket_in_colored_hair_but_protects_white_hair() {
        // Blue hair ring enclosing a 6x6 pure-white matte hole.
        let mut blue_hair = make_rgba(30, 30, |x, y| {
            let in_ring = x >= 4 && x <= 25 && y >= 4 && y <= 25;
            let in_hole = x >= 12 && x <= 17 && y >= 12 && y <= 17;
            if in_hole {
                [253, 254, 255, 255]
            } else if in_ring {
                [48, 92, 168, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        clean_part_artwork_in_place(&mut blue_hair, 30, 30, "hair_side_L_2", "hair", false);
        let hole_center = (15 * 30 + 15) * 4;
        assert_eq!(blue_hair[hole_center + 3], 0);
        let hair_px = (6 * 30 + 6) * 4;
        assert_eq!(&blue_hair[hair_px..hair_px + 4], &[48, 92, 168, 255]);

        // Bright tinted hair highlight must remain opaque (never mistaken for white matte).
        let mut tinted_highlight = make_rgba(30, 30, |x, y| {
            let in_hair = x >= 4 && x <= 25 && y >= 4 && y <= 25;
            let in_spec = x >= 11 && x <= 18 && y >= 11 && y <= 18;
            if in_spec {
                [232, 245, 255, 255]
            } else if in_hair {
                [56, 112, 196, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        clean_part_artwork_in_place(&mut tinted_highlight, 30, 30, "back_hair_8", "hair", false);
        let spec_center = (14 * 30 + 14) * 4;
        assert_eq!(tinted_highlight[spec_center + 3], 255);

        // Genuine white/silver hair must NOT be keyed out.
        let mut white_hair = make_rgba(30, 30, |x, y| {
            if x >= 4 && x <= 25 && y >= 4 && y <= 25 {
                [246, 247, 250, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let white_before = white_hair.clone();
        clean_part_artwork_in_place(&mut white_hair, 30, 30, "back_hair", "hair", false);
        assert_eq!(white_hair, white_before);
    }

    #[test]
    fn hair_part_classifier_excludes_hairpin_ribbons() {
        assert!(is_hair_strand_part("hair_side_L_2", "hair"));
        assert!(is_hair_strand_part("back_hair_10", "hair"));
        assert!(is_hair_strand_part("ahoge", "hair"));
        assert!(!is_hair_strand_part("hairpin_ribbon_L_4", "accessory"));
        assert!(!is_hair_strand_part("hairpin_ribbon_L_4", "hair"));
        assert!(!is_hair_strand_part("eye_L_sclera", "eyes"));
    }
}
