//! Blend the RGB components and composite straight-alpha raster pixels.

use crate::interpreter::BlendMode;

#[inline(always)]
pub(super) fn multiply_alpha(first: u8, second: u8) -> u8 {
    ((u16::from(first) * u16::from(second) + 127) / 255) as u8
}

/// Paints a row of pixels in one color with the coverage of each pixel.
///
/// Text ends up here, so the usual case has its own path: the pixels are
/// opaque and the color covers them. It calculates red and blue at once, in
/// the halves of a number, and gives the values of [`paint_pixel`].
pub(super) fn paint_row(target: &mut [[u8; 4]], color: [u8; 4], coverage: &[u8], mode: BlendMode) {
    let [red, green, blue, opacity] = color;
    let full = [red, green, blue, 255];
    let red_blue = u32::from_le_bytes([red, 0, blue, 0]);
    let green = u32::from(green);
    for (pixel, &coverage) in target.iter_mut().zip(coverage) {
        if coverage == 0 {
            continue;
        }
        if mode != BlendMode::Normal || opacity != 255 || pixel[3] != 255 {
            paint_pixel(pixel, color, coverage, mode);
            continue;
        }
        if coverage == 255 {
            *pixel = full;
            continue;
        }
        let alpha = u32::from(coverage);
        let remaining = 255 - alpha;
        let below = u32::from_le_bytes(*pixel);
        let red_blue = divide_by_255(red_blue * alpha + (below & HALVES) * remaining);
        let green = divide_by_255(green * alpha + (below >> 8 & 0xFF) * remaining);
        *pixel = (red_blue | green << 8 | 0xFF00_0000).to_le_bytes();
    }
}

const HALVES: u32 = 0x00FF_00FF;

/// Divides both halves of the number, which are at most 255 * 255, and rounds
/// the results.
#[inline(always)]
fn divide_by_255(halves: u32) -> u32 {
    let sum = halves + 0x007F_007F;
    (sum + 0x0001_0001 + (sum >> 8 & HALVES)) >> 8 & HALVES
}

#[inline]
pub(super) fn paint_pixel(
    target: &mut [u8; 4],
    [red, green, blue, source_alpha]: [u8; 4],
    coverage: u8,
    mode: BlendMode,
) {
    let alpha = multiply_alpha(source_alpha, coverage);
    if alpha == 0 {
        return;
    }
    #[cfg(not(rentnerpdf_layout_viewer))]
    let is_normal = mode == BlendMode::Normal;
    #[cfg(rentnerpdf_layout_viewer)]
    let is_normal = {
        let _ = mode;
        true
    };
    if is_normal {
        if alpha == 255 {
            *target = [red, green, blue, 255];
            return;
        }
        if target[3] == 255 {
            let a = u16::from(alpha);
            let inv = 255 - a;
            target[0] = ((u16::from(red) * a + u16::from(target[0]) * inv + 127) / 255) as u8;
            target[1] = ((u16::from(green) * a + u16::from(target[1]) * inv + 127) / 255) as u8;
            target[2] = ((u16::from(blue) * a + u16::from(target[2]) * inv + 127) / 255) as u8;
            return;
        }
    }
    let target_alpha = target[3];
    let source = [red, green, blue];
    let remaining = multiply_alpha(target_alpha, 255 - alpha);
    let total = u16::from(alpha) + u16::from(remaining);
    #[cfg(not(rentnerpdf_layout_viewer))]
    let source = if is_normal || target_alpha == 0 {
        source
    } else {
        let [red, green, blue, _] = *target;
        blended_source([red, green, blue], source, target_alpha, mode)
    };
    for (backdrop, source) in target[..3].iter_mut().zip(source) {
        let premultiplied =
            u16::from(source) * u16::from(alpha) + u16::from(*backdrop) * u16::from(remaining);
        *backdrop = ((premultiplied + total / 2) / total) as u8;
    }
    target[3] = total as u8;
}

/// The color that gives the blended result when it is composited with normal blending.
#[cfg(not(rentnerpdf_layout_viewer))]
pub(super) fn blend_colors(backdrop: [u8; 4], source: [u8; 4], mode: BlendMode) -> [u8; 4] {
    if mode == BlendMode::Normal || backdrop[3] == 0 {
        return source;
    }
    let [red, green, blue, backdrop_alpha] = backdrop;
    let [source_red, source_green, source_blue, alpha] = source;
    let [red, green, blue] = blended_source(
        [red, green, blue],
        [source_red, source_green, source_blue],
        backdrop_alpha,
        mode,
    );
    [red, green, blue, alpha]
}

/// The luminosity of an opaque color.
#[cfg(not(rentnerpdf_layout_viewer))]
pub(super) fn luminosity_of([red, green, blue, _]: [u8; 4]) -> u8 {
    luminosity([red, green, blue].map(f32::from)).round() as u8
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn blended_source(
    backdrop: [u8; 3],
    source: [u8; 3],
    backdrop_alpha: u8,
    mode: BlendMode,
) -> [u8; 3] {
    let unit = |byte: u8| f32::from(byte) / 255.0;
    let backdrop = backdrop.map(unit);
    let source = source.map(unit);
    let opacity = unit(backdrop_alpha);
    let mixed = match mode {
        BlendMode::Hue => set_luminosity(
            set_saturation(source, saturation(backdrop)),
            luminosity(backdrop),
        ),
        BlendMode::Saturation => set_luminosity(
            set_saturation(backdrop, saturation(source)),
            luminosity(backdrop),
        ),
        BlendMode::Color => set_luminosity(source, luminosity(backdrop)),
        BlendMode::Luminosity => set_luminosity(backdrop, luminosity(source)),
        _ => [
            blend_channel(mode, backdrop[0], source[0]),
            blend_channel(mode, backdrop[1], source[1]),
            blend_channel(mode, backdrop[2], source[2]),
        ],
    };
    // A transparent backdrop exposes the source color. Blend only the
    // portion overlapping the backdrop, then apply source-over.
    std::array::from_fn(|index| {
        let value = mixed[index] * opacity + source[index] * (1.0 - opacity);
        (value.clamp(0.0, 1.0) * 255.0).round() as u8
    })
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn blend_channel(mode: BlendMode, backdrop: f32, source: f32) -> f32 {
    match mode {
        BlendMode::Multiply => backdrop * source,
        BlendMode::Screen => backdrop + source - backdrop * source,
        BlendMode::Overlay => hard_light(source, backdrop),
        BlendMode::Darken => backdrop.min(source),
        BlendMode::Lighten => backdrop.max(source),
        BlendMode::ColorDodge if backdrop == 0.0 => 0.0,
        BlendMode::ColorDodge if source == 1.0 => 1.0,
        BlendMode::ColorDodge => (backdrop / (1.0 - source)).min(1.0),
        BlendMode::ColorBurn if backdrop == 1.0 => 1.0,
        BlendMode::ColorBurn if source == 0.0 => 0.0,
        BlendMode::ColorBurn => 1.0 - ((1.0 - backdrop) / source).min(1.0),
        BlendMode::HardLight => hard_light(backdrop, source),
        BlendMode::SoftLight => soft_light(backdrop, source),
        BlendMode::Difference => (backdrop - source).abs(),
        BlendMode::Exclusion => backdrop + source - 2.0 * backdrop * source,
        BlendMode::Normal
        | BlendMode::Hue
        | BlendMode::Saturation
        | BlendMode::Color
        | BlendMode::Luminosity => source,
    }
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn hard_light(backdrop: f32, source: f32) -> f32 {
    if source <= 0.5 {
        2.0 * backdrop * source
    } else {
        1.0 - 2.0 * (1.0 - backdrop) * (1.0 - source)
    }
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn soft_light(backdrop: f32, source: f32) -> f32 {
    if source <= 0.5 {
        backdrop - (1.0 - 2.0 * source) * backdrop * (1.0 - backdrop)
    } else {
        let light = if backdrop <= 0.25 {
            ((16.0 * backdrop - 12.0) * backdrop + 4.0) * backdrop
        } else {
            backdrop.sqrt()
        };
        backdrop + (2.0 * source - 1.0) * (light - backdrop)
    }
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn luminosity([red, green, blue]: [f32; 3]) -> f32 {
    0.30 * red + 0.59 * green + 0.11 * blue
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn saturation(color: [f32; 3]) -> f32 {
    let [min, max] = limits(color);
    max - min
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn limits([red, green, blue]: [f32; 3]) -> [f32; 2] {
    [red.min(green).min(blue), red.max(green).max(blue)]
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn set_saturation(color: [f32; 3], saturation: f32) -> [f32; 3] {
    let [min, max] = limits(color);
    if max == min {
        [0.0; 3]
    } else {
        color.map(|channel| (channel - min) * saturation / (max - min))
    }
}

#[cfg(not(rentnerpdf_layout_viewer))]
fn set_luminosity(color: [f32; 3], target: f32) -> [f32; 3] {
    let adjustment = target - luminosity(color);
    let color = color.map(|channel| channel + adjustment);
    let [min, max] = limits(color);
    if min < 0.0 {
        color.map(|channel| target + (channel - target) * target / (target - min))
    } else if max > 1.0 {
        color.map(|channel| target + (channel - target) * (1.0 - target) / (max - target))
    } else {
        color
    }
}

#[cfg(test)]
mod tests {
    use super::{BlendMode, paint_pixel, paint_row};

    #[test]
    fn a_row_has_the_same_values_as_its_pixels() {
        let coverage: Vec<u8> = (0..=255).collect();
        let shades: Vec<u8> = (0..=255).step_by(15).chain([1, 127, 128, 254]).collect();
        for &below in &shades {
            for &above in &shades {
                for opacity in [0, 1, 128, 255] {
                    for alpha in [0, 77, 255] {
                        for mode in [BlendMode::Normal, BlendMode::Multiply] {
                            let color = [above, 255 - above, above / 2, opacity];
                            let before = [below, below / 3, 255 - below, alpha];
                            let mut row = vec![before; coverage.len()];
                            let mut pixels = row.clone();
                            paint_row(&mut row, color, &coverage, mode);
                            for (pixel, &coverage) in pixels.iter_mut().zip(&coverage) {
                                paint_pixel(pixel, color, coverage, mode);
                            }
                            assert_eq!(row, pixels, "{color:?} over {before:?}");
                        }
                    }
                }
            }
        }
    }
}
