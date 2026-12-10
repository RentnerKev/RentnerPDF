//! Inverse pixel transforms (RFC 9649 §3.5).

use super::{read_pixels, BitReader, Error, Pixel, Result};

pub(super) enum Transform {
    Predict {
        shift: u8,
        modes: Vec<Pixel>,
    },
    Color {
        shift: u8,
        factors: Vec<Pixel>,
    },
    Green,
    Palette {
        width: usize,
        packed: u8,
        colors: Vec<Pixel>,
    },
}

impl Transform {
    pub(super) fn read(
        bits: &mut BitReader<'_>,
        kind: u32,
        width: &mut usize,
        height: usize,
    ) -> Result<Self> {
        match kind {
            0 | 1 => {
                let shift = bits.read(3)? as u8 + 2;
                let image = read_pixels(
                    bits,
                    width.div_ceil(1 << shift),
                    height.div_ceil(1 << shift),
                    false,
                )?;
                if kind == 0 {
                    if image.iter().any(|pixel| pixel[1] > 13) {
                        return Err(Error::Invalid("invalid VP8L predictor mode"));
                    }
                    Ok(Self::Predict {
                        shift,
                        modes: image,
                    })
                } else {
                    Ok(Self::Color {
                        shift,
                        factors: image,
                    })
                }
            }
            2 => Ok(Self::Green),
            _ => {
                let count = 1 + bits.read(8)? as usize;
                let mut colors = read_pixels(bits, count, 1, false)?;
                let mut previous = [0; 4];
                for color in &mut colors {
                    *color = add(*color, previous);
                    previous = *color;
                }
                let packed = match count {
                    1..=2 => 3,
                    3..=4 => 2,
                    5..=16 => 1,
                    _ => 0,
                };
                let original = *width;
                *width = width.div_ceil(1 << packed);
                Ok(Self::Palette {
                    width: original,
                    packed,
                    colors,
                })
            }
        }
    }

    pub(super) fn invert(
        self,
        pixels: &mut Vec<Pixel>,
        width: &mut usize,
        height: usize,
    ) -> Result<()> {
        match self {
            Self::Predict { shift, modes } => {
                let width = *width;
                let tiles = width.div_ceil(1 << shift);
                for y in 0..height {
                    for x in 0..width {
                        let position = y * width + x;
                        let predicted = match (x, y) {
                            (0, 0) => [0, 0, 0, 255],
                            (_, 0) => pixels[position - 1],
                            (0, _) => pixels[position - width],
                            _ => {
                                // At the right edge, top-right wraps to the first pixel on this row.
                                let mode = modes[(y >> shift) * tiles + (x >> shift)][1];
                                predict(
                                    mode,
                                    pixels[position - 1],
                                    &pixels[position - width - 1..=position - width + 1],
                                )
                            }
                        };
                        pixels[position] = add(pixels[position], predicted);
                    }
                }
            }
            Self::Color { shift, factors } => {
                let tiles = width.div_ceil(1 << shift);
                for (y, row) in pixels.chunks_exact_mut(*width).enumerate() {
                    for (x, [r, g, b, _]) in row.iter_mut().enumerate() {
                        let [red_blue, green_blue, green_red, _] =
                            factors[(y >> shift) * tiles + (x >> shift)];
                        *r = r.wrapping_add(delta(green_red, *g));
                        *b = b
                            .wrapping_add(delta(green_blue, *g))
                            .wrapping_add(delta(red_blue, *r));
                    }
                }
            }
            Self::Green => {
                for [r, g, b, _] in pixels {
                    *r = r.wrapping_add(*g);
                    *b = b.wrapping_add(*g);
                }
            }
            Self::Palette {
                width: original,
                packed,
                colors,
            } => {
                let field = 8 >> packed;
                let mask = ((1u16 << field) - 1) as u8;
                let expanded = original * height;
                pixels
                    .try_reserve_exact(expanded - pixels.len())
                    .map_err(|_| Error::TooLarge)?;
                pixels.resize(expanded, [0; 4]);
                // Expand backwards so unread packed pixels stay intact.
                for y in (0..height).rev() {
                    for x in (0..original).rev() {
                        let green = pixels[y * *width + (x >> packed)][1];
                        let index = (green >> ((x & ((1 << packed) - 1)) * field)) & mask;
                        pixels[y * original + x] =
                            colors.get(usize::from(index)).copied().unwrap_or([0; 4]);
                    }
                }
                *width = original;
            }
        }
        Ok(())
    }
}

fn add(a: Pixel, b: Pixel) -> Pixel {
    std::array::from_fn(|i| a[i].wrapping_add(b[i]))
}

fn average(a: Pixel, b: Pixel) -> Pixel {
    std::array::from_fn(|i| a[i].midpoint(b[i]))
}

fn delta(factor: u8, sample: u8) -> u8 {
    ((i16::from(factor as i8) * i16::from(sample as i8)) >> 5) as u8
}

fn predict(mode: u8, left: Pixel, top: &[Pixel]) -> Pixel {
    let [tl, t, tr] = [top[0], top[1], top[2]];
    match mode {
        0 => [0, 0, 0, 255],
        1 => left,
        2 => t,
        3 => tr,
        4 => tl,
        5 => average(average(left, tr), t),
        6 => average(left, tl),
        7 => average(left, t),
        8 => average(tl, t),
        9 => average(t, tr),
        10 => average(average(left, tl), average(t, tr)),
        11 => {
            let dl: u16 = t
                .iter()
                .zip(tl)
                .map(|(a, b)| u16::from(a.abs_diff(b)))
                .sum();
            let dt: u16 = left
                .iter()
                .zip(tl)
                .map(|(a, b)| u16::from(a.abs_diff(b)))
                .sum();
            if dl < dt {
                left
            } else {
                t
            }
        }
        12 => std::array::from_fn(|i| {
            (i16::from(left[i]) + i16::from(t[i]) - i16::from(tl[i])).clamp(0, 255) as u8
        }),
        _ => std::array::from_fn(|i| {
            let mean = i16::from(left[i].midpoint(t[i]));
            (mean + (mean - i16::from(tl[i])) / 2).clamp(0, 255) as u8
        }),
    }
}
