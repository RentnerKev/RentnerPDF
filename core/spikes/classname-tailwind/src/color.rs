//! CSS colors converted to sRGB (CSS Color 4 formulas, own implementation).

mod convert;
mod gamut;
mod parse;

pub use gamut::GamutMapping;
pub use parse::{ColorError, parse_color};

/// `deltaEOK` (Euclidean OKLab distance) between two sRGB colors, ignoring alpha.
/// 0.02 is the CSS Color 4 just-noticeable difference.
#[must_use]
pub fn delta_e_ok(first: Rgba, second: Rgba) -> f64 {
    let channels = |color: Rgba| [color.r, color.g, color.b].map(f64::from);
    convert::delta_e_ok_srgb(channels(first), channels(second))
}

/// A gamma-encoded sRGB color with straight alpha, channels in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self::new(0.0, 0.0, 0.0, 0.0);
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0, 1.0);
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0, 1.0);

    #[must_use]
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// `#rrggbb` or `#rrggbbaa` when not opaque.
    #[must_use]
    pub fn to_hex(&self) -> String {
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

    /// Multiplies alpha, as Tailwind's `/50` opacity modifier does
    /// (`color-mix(in oklab, color 50%, transparent)` keeps the hue).
    #[must_use]
    pub fn with_alpha_factor(self, factor: f32) -> Self {
        Self {
            a: (self.a * factor).clamp(0.0, 1.0),
            ..self
        }
    }
}

/// A resolved color value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    Rgba(Rgba),
    /// `currentColor`, resolved during layout; alpha from an opacity modifier.
    Current {
        alpha: f32,
    },
}

impl Color {
    #[must_use]
    pub fn with_alpha_factor(self, factor: f32) -> Self {
        match self {
            Self::Rgba(rgba) => Self::Rgba(rgba.with_alpha_factor(factor)),
            Self::Current { alpha } => Self::Current {
                alpha: (alpha * factor).clamp(0.0, 1.0),
            },
        }
    }
}
