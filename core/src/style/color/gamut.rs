//! Mapping OKLab/OKLCH colors into the sRGB gamut. Most saturated Tailwind v4
//! shades are wide-gamut `oklch()` colors outside sRGB.

use super::convert::{delta_e_ok, oklab_to_oklch, oklab_to_srgb, srgb_to_oklab};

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

/// Whether sRGB can show an OKLab color as it is.
pub(crate) fn is_srgb(lab: [f64; 3]) -> bool {
    in_gamut(oklab_to_srgb(lab))
}

/// Converts an OKLab color to gamma-encoded sRGB within `0..=1` with the CSS
/// Color 4 §13.2 "binary search gamut mapping with local MINDE": reduce OKLCH
/// chroma at constant lightness and hue until the clipped color is within a
/// just-noticeable difference (`deltaEOK` < 0.02). Clipping as an option
/// follows with app themes (D-22).
pub(crate) fn oklab_to_srgb_mapped(lab: [f64; 3]) -> [f64; 3] {
    let rgb = oklab_to_srgb(lab);
    if in_gamut(rgb) {
        return clip(rgb);
    }
    css4_map(oklab_to_oklch(lab))
}

fn css4_map(origin: [f64; 3]) -> [f64; 3] {
    let [lightness, chroma, hue] = origin;
    if lightness >= 1.0 {
        return [1.0; 3];
    }
    if lightness <= 0.0 {
        return [0.0; 3];
    }
    let hue = hue.to_radians();
    let (cos_hue, sin_hue) = (hue.cos(), hue.sin());
    let to_lab = |chroma: f64| [lightness, chroma * cos_hue, chroma * sin_hue];
    let to_rgb = |chroma: f64| oklab_to_srgb(to_lab(chroma));
    let mut clipped = clip(to_rgb(chroma));
    let distance = |current_chroma: f64, clipped: [f64; 3]| {
        delta_e_ok(srgb_to_oklab(clipped), to_lab(current_chroma))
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
