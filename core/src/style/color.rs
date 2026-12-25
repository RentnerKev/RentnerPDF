//! CSS colors converted to sRGB with CSS Color 4 formulas and CSS gamut
//! mapping (own implementation, no color crate in shipped code; D-22).

mod convert;
mod css;
mod gamut;
mod interpolate;
mod parse;

pub(crate) use css::{ColorKeyword, parse_hex, parse_keyword};
pub(crate) use interpolate::{ColorSpace, HueMethod, Interpolation, MixColor, Ramp, lerp, ramp};
pub(crate) use parse::{ColorError, parse_color, wide_oklab};

/// A gamma-encoded sRGB color with straight alpha, channels in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rgba {
    pub(crate) r: f32,
    pub(crate) g: f32,
    pub(crate) b: f32,
    pub(crate) a: f32,
}

impl Rgba {
    pub(crate) const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub(crate) const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);

    pub(crate) const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Multiplies alpha, as Tailwind's `/50` opacity modifier does
    /// (`color-mix(in oklab, color 50%, transparent)` keeps the hue).
    pub(crate) fn with_alpha_factor(self, factor: f32) -> Self {
        Self {
            a: (self.a * factor).clamp(0.0, 1.0),
            ..self
        }
    }

    /// `#rrggbb`, or `#rrggbbaa` when not opaque.
    #[cfg(test)]
    pub(crate) fn to_hex(self) -> String {
        let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (r, g, b, a) = (
            channel(self.r),
            channel(self.g),
            channel(self.b),
            channel(self.a),
        );
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

/// A specified color value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Color {
    Rgba(Rgba),
    /// `currentColor`, resolved against the element's `color` during styling;
    /// `alpha` comes from an opacity modifier.
    Current {
        alpha: f32,
    },
}

impl Color {
    pub(crate) fn with_alpha_factor(self, factor: f32) -> Self {
        match self {
            Self::Rgba(rgba) => Self::Rgba(rgba.with_alpha_factor(factor)),
            Self::Current { alpha } => Self::Current {
                alpha: (alpha * factor).clamp(0.0, 1.0),
            },
        }
    }

    /// The sRGB color, with `currentColor` taken from `current`.
    pub(crate) fn resolve(self, current: Rgba) -> Rgba {
        match self {
            Self::Rgba(rgba) => rgba,
            Self::Current { alpha } => current.with_alpha_factor(alpha),
        }
    }
}

/// `deltaEOK` (Euclidean OKLab distance) between two sRGB colors, ignoring
/// alpha; 0.02 is the CSS Color 4 just-noticeable difference.
#[cfg(test)]
pub(crate) fn delta_e_ok(first: Rgba, second: Rgba) -> f64 {
    let channels = |color: Rgba| [color.r, color.g, color.b].map(f64::from);
    convert::delta_e_ok_srgb(channels(first), channels(second))
}

/// Converts an `oklch()` color to sRGB by clipping instead of gamut mapping,
/// for comparisons in tests.
#[cfg(test)]
pub(crate) fn oklch_clipped(lightness: f64, chroma: f64, hue: f64) -> Rgba {
    let [r, g, b] = convert::oklab_to_srgb(convert::oklch_to_oklab([lightness, chroma, hue]))
        .map(|channel| channel.clamp(0.0, 1.0) as f32);
    Rgba::new(r, g, b, 1.0)
}

/// OKLCH lightness, chroma and hue (degrees) of an sRGB color.
#[cfg(test)]
pub(crate) fn to_oklch(color: Rgba) -> [f64; 3] {
    let rgb = [color.r, color.g, color.b].map(f64::from);
    convert::oklab_to_oklch(convert::srgb_to_oklab(rgb))
}
