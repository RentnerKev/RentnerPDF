//! The settings of the PDF writer.

use crate::fonts::sfnt::GlyphId;
use crate::pdf::color::rgb;
use crate::pdf::configure::{Configuration, PdfVersion, Validators};
use crate::pdf::icc::IccProfile;
use crate::pdf::surface::Surface;

/// Settings of the output.
#[derive(Clone, Debug)]
pub struct SerializeSettings {
    /// Whether to write the file so that it is easy to read, at the cost of its size.
    pub pretty: bool,
    /// Whether to compress content streams.
    pub compress_content_streams: bool,
    /// Whether colours are written device-independent (`ICCBased`). Validators that require
    /// this override a `false`.
    pub no_device_cs: bool,
    /// Whether to write XMP metadata.
    pub xmp_metadata: bool,
    /// The ICC profile for CMYK colours. Required for CMYK when `no_device_cs` is set.
    pub cmyk_profile: Option<IccProfile<4>>,
    /// The PDF version and validators.
    pub configuration: Configuration,
    /// Whether to write tagging structures.
    pub enable_tagging: bool,
    /// Draws an SVG glyph of a font (the `SVG` table). The function gets the SVG document of
    /// the glyph, the colour of the text, the glyph, the size of the em square and the surface
    /// to draw on, and returns `None` if it cannot draw the glyph. The default does not draw
    /// SVG glyphs; a glyph without another representation is then drawn from its outline, if
    /// it has one.
    pub render_svg_glyph_fn: RenderSvgGlyphFn,
}

/// Draws an SVG glyph; see `SerializeSettings::render_svg_glyph_fn`.
pub type RenderSvgGlyphFn =
    fn(&[u8], rgb::Color, GlyphId, (f32, f32), &mut Surface<'_>) -> Option<()>;

impl Default for SerializeSettings {
    fn default() -> Self {
        Self {
            pretty: false,
            compress_content_streams: true,
            no_device_cs: false,
            xmp_metadata: true,
            cmyk_profile: None,
            configuration: Configuration::default(),
            enable_tagging: true,
            render_svg_glyph_fn: |_, _, _, _, _| None,
        }
    }
}

impl SerializeSettings {
    /// The PDF version of the configuration.
    pub fn pdf_version(&self) -> PdfVersion {
        self.configuration.version()
    }

    /// The validators of the configuration.
    pub fn validators(&self) -> Validators {
        self.configuration.validators()
    }

    /// Whether the document has the `/AF` key for associated files.
    pub(crate) fn supports_associated_files(&self) -> bool {
        self.configuration.version().specifies_associated_files()
            || self.configuration.validators().specifies_associated_files()
    }
}
