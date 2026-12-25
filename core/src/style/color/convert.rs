//! Color space conversions from CSS Color 4 (sRGB transfer function, OKLab
//! matrices by Björn Ottosson, HSL). All math in `f64`.

/// sRGB gamma decoding (CSS Color 4, extended to negative values).
pub(crate) fn srgb_to_linear(channel: f64) -> f64 {
    let magnitude = channel.abs();
    if magnitude <= 0.040_45 {
        channel / 12.92
    } else {
        channel.signum() * ((magnitude + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB gamma encoding (CSS Color 4, extended to negative values).
pub(crate) fn linear_to_srgb(channel: f64) -> f64 {
    let magnitude = channel.abs();
    if magnitude > 0.003_130_8 {
        channel.signum() * (1.055 * magnitude.powf(1.0 / 2.4) - 0.055)
    } else {
        12.92 * channel
    }
}

pub(crate) fn oklab_to_linear_srgb([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3,
        -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3,
    ]
}

pub(crate) fn linear_srgb_to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
    let (l_, m_, s_) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_255_3 * l_ + 0.793_617_785_0 * m_ - 0.004_072_046_8 * s_,
        1.977_998_495_1 * l_ - 2.428_592_205_0 * m_ + 0.450_593_709_9 * s_,
        0.025_904_037_1 * l_ + 0.782_771_766_2 * m_ - 0.808_675_766_0 * s_,
    ]
}

/// OKLCH (hue in degrees) to OKLab.
pub(crate) fn oklch_to_oklab([l, c, h]: [f64; 3]) -> [f64; 3] {
    let radians = h.to_radians();
    [l, c * radians.cos(), c * radians.sin()]
}

/// OKLab to OKLCH; achromatic colors get hue 0.
pub(crate) fn oklab_to_oklch([l, a, b]: [f64; 3]) -> [f64; 3] {
    let chroma = a.hypot(b);
    let hue = if chroma < 1e-9 {
        0.0
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.0)
    };
    [l, chroma, hue]
}

pub(crate) fn srgb_to_oklab(rgb: [f64; 3]) -> [f64; 3] {
    linear_srgb_to_oklab(rgb.map(srgb_to_linear))
}

pub(crate) fn oklab_to_srgb(lab: [f64; 3]) -> [f64; 3] {
    oklab_to_linear_srgb(lab).map(linear_to_srgb)
}

/// HSL (hue in degrees, saturation and lightness in `0..=1`) to sRGB.
pub(crate) fn hsl_to_srgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let hue = hue.rem_euclid(360.0);
    let channel = |offset: f64| {
        let k = (offset + hue / 30.0) % 12.0;
        let a = saturation * lightness.min(1.0 - lightness);
        lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    [channel(0.0), channel(8.0), channel(4.0)]
}

/// sRGB to HSL (hue in degrees, saturation and lightness in `0..=1`);
/// gray colors get hue 0.
pub(crate) fn srgb_to_hsl([r, g, b]: [f64; 3]) -> [f64; 3] {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (min + max) / 2.0;
    let range = max - min;
    if range <= 0.0 {
        return [0.0, 0.0, lightness];
    }
    let hue = if max == r {
        (g - b) / range
    } else if max == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    let saturation = (max - lightness) / lightness.min(1.0 - lightness);
    // Colors outside of sRGB can get a negative one (CSS Color 4 §7.2).
    let turn = if saturation < 0.0 { 3.0 } else { 0.0 };
    [
        ((hue + turn) * 60.0).rem_euclid(360.0),
        saturation.abs(),
        lightness,
    ]
}

/// Euclidean distance in OKLab (`deltaEOK`).
pub(crate) fn delta_e_ok(first: [f64; 3], second: [f64; 3]) -> f64 {
    let [l1, a1, b1] = first;
    let [l2, a2, b2] = second;
    ((l1 - l2).powi(2) + (a1 - a2).powi(2) + (b1 - b2).powi(2)).sqrt()
}

/// `deltaEOK` between two sRGB colors.
#[cfg(test)]
pub(crate) fn delta_e_ok_srgb(first: [f64; 3], second: [f64; 3]) -> f64 {
    delta_e_ok(srgb_to_oklab(first), srgb_to_oklab(second))
}
