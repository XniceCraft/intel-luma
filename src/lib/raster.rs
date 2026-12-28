use crate::theme::tokens::Rgb;

pub fn mul_255(value: u8, factor: u8) -> u8 {
    let product = u32::from(value) * u32::from(factor) + 127;
    u8::try_from(product / 255).unwrap_or(u8::MAX)
}

pub fn premultiplied_pixel(rgb: Rgb, alpha: u8) -> u32 {
    u32::from_le_bytes([
        mul_255(rgb.b, alpha),
        mul_255(rgb.g, alpha),
        mul_255(rgb.r, alpha),
        alpha,
    ])
}

pub fn composite_over(dst: u32, color: Rgb, alpha: u8) -> u32 {
    let [dst_b, dst_g, dst_r, dst_a] = dst.to_le_bytes();
    let inv = u8::MAX - alpha;
    let b = mul_255(color.b, alpha).saturating_add(mul_255(dst_b, inv));
    let g = mul_255(color.g, alpha).saturating_add(mul_255(dst_g, inv));
    let r = mul_255(color.r, alpha).saturating_add(mul_255(dst_r, inv));
    let a = alpha.saturating_add(mul_255(dst_a, inv));
    u32::from_le_bytes([b, g, r, a])
}

pub fn mask_coverage(pixel: u32) -> u8 {
    let [blue, _, _, _] = pixel.to_le_bytes();
    blue
}

#[inline]
pub fn average_block(pixels: &[u32], stride: usize, x: usize, y: usize, scale: usize) -> Rgb {
    if scale == 0 {
        return Rgb { r: 0, g: 0, b: 0 };
    }
    let mut r_sum = 0u32;
    let mut g_sum = 0u32;
    let mut b_sum = 0u32;
    let mut count = 0u32;
    for sy in 0..scale {
        let row_start = (y * scale + sy) * stride + x * scale;
        let Some(row) = pixels.get(row_start..) else {
            continue;
        };
        for pixel in row.iter().take(scale) {
            let [blue, green, red, _] = pixel.to_le_bytes();
            r_sum += u32::from(red);
            g_sum += u32::from(green);
            b_sum += u32::from(blue);
            count += 1;
        }
    }
    if count == 0 {
        return Rgb { r: 0, g: 0, b: 0 };
    }
    Rgb {
        r: u8::try_from((r_sum + count / 2) / count).unwrap_or(0),
        g: u8::try_from((g_sum + count / 2) / count).unwrap_or(0),
        b: u8::try_from((b_sum + count / 2) / count).unwrap_or(0),
    }
}

pub fn rounded_rect_alpha(
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    samples: i32,
) -> u8 {
    if samples <= 0 || width <= 0 || height <= 0 {
        return 0;
    }
    let radius = radius.clamp(0, width.min(height) / 2);
    let unit = samples * 2;
    let rect_width = width * unit;
    let rect_height = height * unit;
    let corner_radius = radius * unit;
    let mut inside = 0i32;
    for sy in 0..samples {
        let py = y * unit + sy * 2 + 1;
        for sx in 0..samples {
            let px = x * unit + sx * 2 + 1;
            if in_rounded_rect(px, py, rect_width, rect_height, corner_radius) {
                inside += 1;
            }
        }
    }
    let total = samples * samples;
    u8::try_from(inside * i32::from(u8::MAX) / total).unwrap_or(0)
}

fn in_rounded_rect(px: i32, py: i32, width: i32, height: i32, radius: i32) -> bool {
    if px < 0 || py < 0 || px >= width || py >= height {
        return false;
    }
    let dx = if px < radius {
        radius - px
    } else if px >= width - radius {
        px - (width - radius)
    } else {
        0
    };
    let dy = if py < radius {
        radius - py
    } else if py >= height - radius {
        py - (height - radius)
    } else {
        0
    };
    if dx == 0 || dy == 0 {
        return true;
    }
    dx * dx + dy * dy <= radius * radius
}

pub fn ellipse_alpha(x: i32, y: i32, rect: crate::lib::rect::Rect, samples: i32) -> u8 {
    if samples <= 0 {
        return 0;
    }
    let unit = samples * 2;
    let left = rect.left * unit;
    let top = rect.top * unit;
    let right = rect.right * unit;
    let bottom = rect.bottom * unit;
    let rx = (right - left) / 2;
    let ry = (bottom - top) / 2;
    if rx <= 0 || ry <= 0 {
        return 0;
    }
    let cx = left + rx;
    let cy = top + ry;
    let rx2 = i64::from(rx) * i64::from(rx);
    let ry2 = i64::from(ry) * i64::from(ry);
    let limit = rx2 * ry2;
    let mut inside = 0i32;
    for sy in 0..samples {
        let py = y * unit + sy * 2 + 1;
        for sx in 0..samples {
            let px = x * unit + sx * 2 + 1;
            let dx = i64::from(px - cx);
            let dy = i64::from(py - cy);
            if dx * dx * ry2 + dy * dy * rx2 <= limit {
                inside += 1;
            }
        }
    }
    let total = samples * samples;
    u8::try_from(inside * i32::from(u8::MAX) / total).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplies_bgra_channels_by_alpha() {
        let pixel = premultiplied_pixel(
            Rgb {
                r: 255,
                g: 128,
                b: 0,
            },
            128,
        );
        let [b, g, r, a] = pixel.to_le_bytes();
        assert_eq!(b, 0);
        assert_eq!(g, 64);
        assert_eq!(r, 128);
        assert_eq!(a, 128);
    }

    #[test]
    fn zero_alpha_produces_transparent_pixel() {
        let pixel = premultiplied_pixel(
            Rgb {
                r: 200,
                g: 100,
                b: 50,
            },
            0,
        );
        assert_eq!(pixel, 0);
    }

    #[test]
    fn downscales_uniform_block_to_same_color() {
        let pixels = [u32::from_le_bytes([30, 20, 10, 0]); 16];
        let rgb = average_block(&pixels, 4, 0, 0, 4);
        assert_eq!(
            rgb,
            Rgb {
                r: 10,
                g: 20,
                b: 30
            }
        );
    }

    #[test]
    fn downsample_averages_block_channels() {
        let mut pixels = [u32::from_le_bytes([0, 0, 0, 0]); 16];
        pixels[0] = u32::from_le_bytes([0, 0, 200, 0]);
        let rgb = average_block(&pixels, 4, 0, 0, 4);
        assert_eq!(rgb.r, 13);
    }

    #[test]
    fn text_mask_coverage_uses_blue_channel() {
        let pixel = u32::from_le_bytes([128, 0, 0, 0]);
        assert_eq!(mask_coverage(pixel), 128);
    }

    #[test]
    fn composites_premultiplied_source_over_destination() {
        let background = premultiplied_pixel(
            Rgb {
                r: 200,
                g: 100,
                b: 50,
            },
            255,
        );
        let full = composite_over(
            background,
            Rgb {
                r: 10,
                g: 20,
                b: 30,
            },
            255,
        );
        let [b, g, r, a] = full.to_le_bytes();
        assert_eq!(
            Rgb { r, g, b },
            Rgb {
                r: 10,
                g: 20,
                b: 30
            }
        );
        assert_eq!(a, 255);
        assert_eq!(
            composite_over(
                background,
                Rgb {
                    r: 10,
                    g: 20,
                    b: 30
                },
                0
            ),
            background
        );
    }

    #[test]
    fn composite_blends_half_transparent_color() {
        let background = premultiplied_pixel(Rgb { r: 0, g: 0, b: 0 }, 255);
        let result = composite_over(
            background,
            Rgb {
                r: 255,
                g: 255,
                b: 255,
            },
            128,
        );
        let [_, g, r, a] = result.to_le_bytes();
        assert_eq!(r, 128);
        assert_eq!(g, 128);
        assert_eq!(a, 255);
    }

    #[test]
    fn rounded_rect_corners_are_transparent_and_center_is_opaque() {
        let corner = rounded_rect_alpha(0, 0, 320, 90, 12, 4);
        let edge = rounded_rect_alpha(0, 45, 320, 90, 12, 4);
        let center = rounded_rect_alpha(160, 45, 320, 90, 12, 4);
        assert_eq!(corner, 0);
        assert_eq!(edge, 255);
        assert_eq!(center, 255);
    }

    #[test]
    fn rounded_rect_edge_pixels_have_partial_coverage() {
        let alpha = rounded_rect_alpha(3, 3, 320, 90, 12, 4);
        assert!(alpha > 0 && alpha < 255);
    }

    #[test]
    fn ellipse_coverage_is_full_center_and_zero_corner() {
        let rect = crate::lib::rect::Rect {
            left: 10,
            top: 10,
            right: 32,
            bottom: 32,
        };
        assert_eq!(ellipse_alpha(20, 20, rect, 4), 255);
        assert_eq!(ellipse_alpha(10, 10, rect, 4), 0);
    }
}
