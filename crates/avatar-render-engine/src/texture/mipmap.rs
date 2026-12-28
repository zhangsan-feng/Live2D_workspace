//! CPU mip generation for static 3D material uploads.

use avatar_asset::ColorSpace;
use std::sync::OnceLock;

struct SrgbTables {
    decode: [u32; 256],
    encode: Vec<u8>,
}

fn srgb_tables() -> &'static SrgbTables {
    static TABLES: OnceLock<SrgbTables> = OnceLock::new();
    TABLES.get_or_init(|| SrgbTables {
        decode: std::array::from_fn(|i| {
            let x = i as f64 / 255.0;
            let linear = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
            (linear * 65535.0).round() as u32
        }),
        encode: (0..=65535)
            .map(|i| {
                let x = i as f64 / 65535.0;
                let srgb = if x <= 0.0031308 {
                    x * 12.92
                } else {
                    1.055 * x.powf(1.0 / 2.4) - 0.055
                };
                (srgb * 255.0).round() as u8
            })
            .collect(),
    })
}

/// Average in linear light and weight RGB by alpha to avoid transparent-edge halos.
/// Partition odd dimensions so no edge texels are discarded.
pub(super) fn downsample(src: &[u8], width: u32, height: u32, color_space: ColorSpace) -> Vec<u8> {
    if width >= 2 && height >= 2 && (width & 1) == 0 && (height & 1) == 0 {
        return downsample_even(src, width as usize, height as usize, color_space);
    }
    downsample_general(src, width, height, color_space)
}

fn downsample_even(src: &[u8], width: usize, height: usize, color_space: ColorSpace) -> Vec<u8> {
    let w = width / 2;
    let h = height / 2;
    let row_stride = width * 4;
    let mut dst = vec![0u8; w * h * 4];
    match color_space {
        ColorSpace::Srgb => {
            let tables = srgb_tables();
            let decode = &tables.decode;
            let encode = &tables.encode;
            for y in 0..h {
                let r0 = (y * 2) * row_stride;
                let r1 = r0 + row_stride;
                let out_row = y * w * 4;
                for x in 0..w {
                    let c0 = x * 8;
                    let i00 = r0 + c0;
                    let i10 = i00 + 4;
                    let i01 = r1 + c0;
                    let i11 = i01 + 4;

                    let a00 = u32::from(src[i00 + 3]);
                    let a10 = u32::from(src[i10 + 3]);
                    let a01 = u32::from(src[i01 + 3]);
                    let a11 = u32::from(src[i11 + 3]);
                    let alpha = a00 + a10 + a01 + a11;

                    let o = out_row + x * 4;
                    if alpha == 0 {
                        dst[o] = 0;
                        dst[o + 1] = 0;
                        dst[o + 2] = 0;
                        dst[o + 3] = 0;
                    } else {
                        let half = alpha / 2;
                        for c in 0..3 {
                            let sum = decode[src[i00 + c] as usize] * a00
                                + decode[src[i10 + c] as usize] * a10
                                + decode[src[i01 + c] as usize] * a01
                                + decode[src[i11 + c] as usize] * a11;
                            dst[o + c] = encode[((sum + half) / alpha) as usize];
                        }
                        dst[o + 3] = ((alpha + 2) / 4) as u8;
                    }
                }
            }
        }
        ColorSpace::Linear => {
            for y in 0..h {
                let r0 = (y * 2) * row_stride;
                let r1 = r0 + row_stride;
                let out_row = y * w * 4;
                for x in 0..w {
                    let c0 = x * 8;
                    let i00 = r0 + c0;
                    let i10 = i00 + 4;
                    let i01 = r1 + c0;
                    let i11 = i01 + 4;

                    let a00 = u32::from(src[i00 + 3]);
                    let a10 = u32::from(src[i10 + 3]);
                    let a01 = u32::from(src[i01 + 3]);
                    let a11 = u32::from(src[i11 + 3]);
                    let alpha = a00 + a10 + a01 + a11;

                    let o = out_row + x * 4;
                    if alpha == 0 {
                        dst[o] = 0;
                        dst[o + 1] = 0;
                        dst[o + 2] = 0;
                        dst[o + 3] = 0;
                    } else {
                        let half = alpha / 2;
                        for c in 0..3 {
                            let sum = u32::from(src[i00 + c]) * 257 * a00
                                + u32::from(src[i10 + c]) * 257 * a10
                                + u32::from(src[i01 + c]) * 257 * a01
                                + u32::from(src[i11 + c]) * 257 * a11;
                            let v = (sum + half) / alpha;
                            dst[o + c] = ((v + 128) / 257) as u8;
                        }
                        dst[o + 3] = ((alpha + 2) / 4) as u8;
                    }
                }
            }
        }
    }
    dst
}

fn downsample_general(src: &[u8], width: u32, height: u32, color_space: ColorSpace) -> Vec<u8> {
    let w = (width / 2).max(1);
    let h = (height / 2).max(1);
    let tables = match color_space {
        ColorSpace::Srgb => Some(srgb_tables()),
        ColorSpace::Linear => None,
    };
    let mut dst = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let y0 = y * height / h;
        let y1 = (y + 1) * height / h;
        for x in 0..w {
            let x0 = x * width / w;
            let x1 = (x + 1) * width / w;
            let count = (x1 - x0) * (y1 - y0);
            let mut rgb = [0u32; 3];
            let mut alpha = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let i = (sy as usize * width as usize + sx as usize) * 4;
                    let a = u32::from(src[i + 3]);
                    alpha += a;
                    for c in 0..3 {
                        let v = tables.map_or(u32::from(src[i + c]) * 257, |t| {
                            t.decode[src[i + c] as usize]
                        });
                        rgb[c] += v * a;
                    }
                }
            }
            for sum in rgb {
                let v = if alpha == 0 {
                    0
                } else {
                    (sum + alpha / 2) / alpha
                };
                dst.push(tables.map_or(((v + 128) / 257) as u8, |t| t.encode[v as usize]));
            }
            dst.push(((alpha + count / 2) / count) as u8);
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_is_averaged_in_linear_light() {
        let src = [0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(
            downsample(&src, 2, 1, ColorSpace::Srgb),
            [188, 188, 188, 255]
        );
    }

    #[test]
    fn transparent_texels_do_not_bleed_color() {
        let src = [255, 0, 0, 255, 0, 0, 255, 0];
        assert_eq!(downsample(&src, 2, 1, ColorSpace::Srgb), [255, 0, 0, 128]);
    }

    #[test]
    fn odd_dimensions_keep_edge_pixels() {
        let src = [0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255, 255];
        assert_eq!(
            downsample(&src, 3, 1, ColorSpace::Linear),
            [85, 85, 85, 255]
        );
    }

    #[test]
    fn even_fast_path_matches_general_path() {
        let src: Vec<u8> = (0..(8 * 6 * 4))
            .map(|i| {
                if i % 4 == 3 && (i / 4) % 7 == 0 {
                    0
                } else {
                    ((i * 37 + 13) % 256) as u8
                }
            })
            .collect();
        for cs in [ColorSpace::Srgb, ColorSpace::Linear] {
            assert_eq!(
                downsample(&src, 8, 6, cs),
                downsample_general(&src, 8, 6, cs)
            );
        }
    }
}
