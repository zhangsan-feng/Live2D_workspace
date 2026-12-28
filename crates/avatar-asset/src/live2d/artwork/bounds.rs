//! One alpha scan shared by texture decoding and cleanup passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AlphaBounds {
    pub x0: usize,
    pub y0: usize,
    pub x1: usize,
    pub y1: usize,
    pub has_partial: bool,
}
impl AlphaBounds {
    pub fn scan(rgba: &[u8], w: usize, h: usize) -> Option<Self> {
        let stride = w.checked_mul(4)?;
        let len = stride.checked_mul(h)?;
        if stride == 0 || h == 0 || rgba.len() < len {
            return None;
        }
        let mut bounds = Self {
            x0: w,
            y0: h,
            x1: 0,
            y1: 0,
            has_partial: false,
        };
        for (y, row) in rgba[..len].chunks_exact(stride).enumerate() {
            for (x, p) in row.chunks_exact(4).enumerate() {
                let alpha = p[3];
                if alpha == 0 {
                    continue;
                }
                bounds.x0 = bounds.x0.min(x);
                bounds.x1 = bounds.x1.max(x + 1);
                bounds.y0 = bounds.y0.min(y);
                bounds.y1 = bounds.y1.max(y + 1);
                bounds.has_partial |= alpha <= 250;
            }
        }
        (bounds.x0 < bounds.x1).then_some(bounds)
    }
    pub fn padded(self, w: usize, h: usize, pad: usize) -> (usize, usize, usize, usize) {
        (
            self.x0.saturating_sub(pad),
            self.y0.saturating_sub(pad),
            self.x1.saturating_add(pad).min(w),
            self.y1.saturating_add(pad).min(h),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_only_painted_pixels_and_keeps_partial_information() {
        let mut rgba = vec![0; 40 * 20 * 4];
        rgba[(4 * 40 + 9) * 4 + 3] = 255;
        rgba[(8 * 40 + 13) * 4 + 3] = 140;
        let b = AlphaBounds::scan(&rgba, 40, 20).unwrap();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (9, 4, 14, 9));
        assert!(b.has_partial);
        assert_eq!(b.padded(40, 20, 3), (6, 1, 17, 12));
    }
}
