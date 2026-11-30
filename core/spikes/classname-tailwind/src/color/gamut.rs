//! Mapping OKLab/OKLCH colors into the sRGB gamut.

use super::convert::{delta_e_ok, oklab_to_oklch, oklab_to_srgb, oklch_to_oklab, srgb_to_oklab};

/// How out-of-gamut colors (most saturated Tailwind v4 shades) reach sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GamutMapping {
    /// CSS Color 4 §13.2 "binary search gamut mapping with local MINDE":
    /// reduce OKLCH chroma at constant lightness and hue until the clipped
    /// color is within a just-noticeable difference (`deltaEOK` < 0.02).
    #[default]
    Css4,
    /// Per-channel clamping, which is what browsers do today when they show
    /// wide-gamut colors on an sRGB display.
    Clip,
}

const JND: f64 = 0.02;
const EPSILON: f64 = 0.000_1;
const IN_GAMUT_TOLERANCE: f64 = 0.000_001;

fn in_gamut(rgb: [f64; 3]) -> bool {
    rgb.iter()
        .all(|channel| (-IN_GAMUT_TOLERANCE..=1.0 + IN_GAMUT_TOLERANCE).contains(channel))
}

fn clip(rgb: [f64; 3]) -> [f64; 3] {
    rgb.map(|channel| channel.clamp(0.0, 1.0))
}

/// Converts an OKLab color to gamma-encoded sRGB within `0..=1`.
pub(crate) fn oklab_to_srgb_mapped(lab: [f64; 3], mapping: GamutMapping) -> [f64; 3] {
    let rgb = oklab_to_srgb(lab);
    if in_gamut(rgb) {
        return clip(rgb);
    }
    match mapping {
        GamutMapping::Clip => clip(rgb),
        GamutMapping::Css4 => css4_map(oklab_to_oklch(lab)),
    }
}

fn css4_map(origin: [f64; 3]) -> [f64; 3] {
    let [lightness, chroma, hue] = origin;
    if lightness >= 1.0 {
        return [1.0; 3];
    }
    if lightness <= 0.0 {
        return [0.0; 3];
    }
    let to_rgb = |chroma: f64| oklab_to_srgb(oklch_to_oklab([lightness, chroma, hue]));
    let mut clipped = clip(to_rgb(chroma));
    let distance = |current_chroma: f64, clipped: [f64; 3]| {
        delta_e_ok(
            srgb_to_oklab(clipped),
            oklch_to_oklab([lightness, current_chroma, hue]),
        )
    };
    if distance(chroma, clipped) < JND {
        return clipped;
    }
    let (mut min, mut max) = (0.0, chroma);
    let mut min_in_gamut = true;
    while max - min > EPSILON {
        let current = (min + max) / 2.0;
        let candidate = to_rgb(current);
        if min_in_gamut && in_gamut(candidate) {
            min = current;
            continue;
        }
        clipped = clip(candidate);
        let error = distance(current, clipped);
        if error < JND {
            if JND - error < EPSILON {
                return clipped;
            }
            min_in_gamut = false;
            min = current;
        } else {
            max = current;
        }
    }
    clipped
}
