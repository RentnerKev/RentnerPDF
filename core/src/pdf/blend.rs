//! Blend modes.

use crate::pdf::writer::types::BlendMode as PdfBlendMode;

/// How a drawing is combined with what is below it.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
#[allow(missing_docs)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}

impl BlendMode {
    pub(crate) fn to_pdf(self) -> PdfBlendMode {
        match self {
            Self::Normal => PdfBlendMode::Normal,
            Self::Multiply => PdfBlendMode::Multiply,
            Self::Screen => PdfBlendMode::Screen,
            Self::Overlay => PdfBlendMode::Overlay,
            Self::Darken => PdfBlendMode::Darken,
            Self::Lighten => PdfBlendMode::Lighten,
            Self::ColorDodge => PdfBlendMode::ColorDodge,
            Self::ColorBurn => PdfBlendMode::ColorBurn,
            Self::HardLight => PdfBlendMode::HardLight,
            Self::SoftLight => PdfBlendMode::SoftLight,
            Self::Difference => PdfBlendMode::Difference,
            Self::Exclusion => PdfBlendMode::Exclusion,
            Self::Hue => PdfBlendMode::Hue,
            Self::Saturation => PdfBlendMode::Saturation,
            Self::Color => PdfBlendMode::Color,
            Self::Luminosity => PdfBlendMode::Luminosity,
        }
    }
}
