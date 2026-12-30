//! Repair tiny enclosed alpha defects in the eye-white layer only.
use super::AlphaBounds;
use std::collections::VecDeque;

fn neighbors(p: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (p % w, p / w);
    [
        x.checked_sub(1).map(|_| p - 1),
        (x + 1 < w).then_some(p + 1),
        y.checked_sub(1).map(|_| p - w),
        (y + 1 < h).then_some(p + w),
    ]
    .into_iter()
    .flatten()
}

/// Repair only when total enclosed hole area is at most 2% of opaque sclera.
/// The original raster and UV extent are preserved; exterior and opaque pixels are untouched.
pub(crate) fn heal_sclera_pinholes(
    rgba: &mut [u8],
    w: usize,
    h: usize,
    bounds: AlphaBounds,
) -> usize {
    let (x0, y0, x1, y1) = bounds.padded(w, h, 1);
    let (bw, bh) = (x1 - x0, y1 - y0);
    let n = bw * bh;
    if bw < 3 || bh < 3 {
        return 0;
    }
    let global = |p: usize| ((p / bw + y0) * w + x0 + p % bw) * 4;
    // 0 = low alpha, 1 = solid, 2 = exterior.
    let mut mask = vec![0u8; n];
    let mut opaque = 0usize;
    for (p, m) in mask.iter_mut().enumerate() {
        if rgba[global(p) + 3] >= 200 {
            *m = 1;
            opaque += 1;
        }
    }
    if opaque == 0 {
        return 0;
    }
    let mut queue = VecDeque::new();
    for p in 0..n {
        if mask[p] == 0 && (p % bw == 0 || p % bw == bw - 1 || p / bw == 0 || p / bw == bh - 1) {
            mask[p] = 2;
            queue.push_back(p);
        }
    }
    while let Some(p) = queue.pop_front() {
        for q in neighbors(p, bw, bh) {
            if mask[q] == 0 {
                mask[q] = 2;
                queue.push_back(q);
            }
        }
    }
    let mut holes: Vec<usize> = mask
        .iter()
        .enumerate()
        .filter_map(|(p, m)| (*m == 0).then_some(p))
        .collect();
    if holes.is_empty() || holes.len() > opaque / 50 {
        return 0;
    }
    let count = holes.len();
    // Expand from known solid pixels inward in synchronized waves.
    while !holes.is_empty() {
        let mut updates = Vec::new();
        holes.retain(|&p| {
            let mut sums = [0u32; 3];
            let mut seen = 0;
            for q in neighbors(p, bw, bh) {
                if mask[q] != 1 {
                    continue;
                }
                let at = global(q);
                for c in 0..3 {
                    sums[c] += rgba[at + c] as u32;
                }
                seen += 1;
            }
            if seen == 0 {
                return true;
            }
            updates.push((
                p,
                [
                    (sums[0] / seen) as u8,
                    (sums[1] / seen) as u8,
                    (sums[2] / seen) as u8,
                    255,
                ],
            ));
            false
        });
        if updates.is_empty() {
            break;
        }
        for (p, color) in updates {
            let at = global(p);
            rgba[at..at + 4].copy_from_slice(&color);
            mask[p] = 1;
        }
    }
    count - holes.len()
}
