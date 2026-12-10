//! The 14 standard Type 1 fonts, which form fields use for their default appearance.

/// One of the 14 standard Type 1 fonts (PDF 1.0 to 1.7).
#[derive(Copy, Clone, Debug, Hash, Eq, PartialEq)]
pub enum StandardFont {
    /// Courier.
    Courier,
    /// Courier-Bold.
    CourierBold,
    /// Courier-BoldOblique.
    CourierBoldOblique,
    /// Courier-Oblique.
    CourierOblique,
    /// Helvetica.
    Helvetica,
    /// Helvetica-Bold.
    HelveticaBold,
    /// Helvetica-BoldOblique.
    HelveticaBoldOblique,
    /// Helvetica-Oblique.
    HelveticaOblique,
    /// Symbol.
    Symbol,
    /// Times-Bold.
    TimesBold,
    /// Times-BoldItalic.
    TimesBoldItalic,
    /// Times-Italic.
    TimesItalic,
    /// Times-Roman.
    TimesRoman,
    /// ZapfDingbats.
    ZapfDingbats,
}

impl StandardFont {
    /// All standard fonts, in the order they are written to the file.
    pub(crate) const ALL: [Self; 14] = [
        Self::Courier,
        Self::CourierBold,
        Self::CourierBoldOblique,
        Self::CourierOblique,
        Self::Helvetica,
        Self::HelveticaBold,
        Self::HelveticaBoldOblique,
        Self::HelveticaOblique,
        Self::Symbol,
        Self::TimesBold,
        Self::TimesBoldItalic,
        Self::TimesItalic,
        Self::TimesRoman,
        Self::ZapfDingbats,
    ];

    /// The PostScript name of the font.
    pub fn base_font(self) -> &'static str {
        match self {
            Self::Courier => "Courier",
            Self::CourierBold => "Courier-Bold",
            Self::CourierBoldOblique => "Courier-BoldOblique",
            Self::CourierOblique => "Courier-Oblique",
            Self::Helvetica => "Helvetica",
            Self::HelveticaBold => "Helvetica-Bold",
            Self::HelveticaBoldOblique => "Helvetica-BoldOblique",
            Self::HelveticaOblique => "Helvetica-Oblique",
            Self::Symbol => "Symbol",
            Self::TimesBold => "Times-Bold",
            Self::TimesBoldItalic => "Times-BoldItalic",
            Self::TimesItalic => "Times-Italic",
            Self::TimesRoman => "Times-Roman",
            Self::ZapfDingbats => "ZapfDingbats",
        }
    }

    /// The predefined encoding of the font; Symbol and ZapfDingbats have their own.
    pub(crate) fn encoding(self) -> Option<&'static str> {
        match self {
            Self::Symbol | Self::ZapfDingbats => None,
            _ => Some("WinAnsiEncoding"),
        }
    }
}
