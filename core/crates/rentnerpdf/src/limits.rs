//! Resource limits for untrusted input (D-14): generous defaults, configurable.

/// Upper bounds checked while decoding and laying out a document.
///
/// Every render checks its own document against them, so a batch of
/// renders never adds up its documents. [`Limits::unlimited`] lifts the
/// configurable limits for trusted input. Fixed parser bounds still apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Size of the encoded IR input in bytes.
    pub max_input_bytes: usize,
    /// Pages in the output, including pages created by overflow.
    pub max_pages: usize,
    /// Content nodes, including marker assignments and text parts. Also bounds page marker entries.
    pub max_nodes: usize,
    /// Nesting depth of content nodes below a page.
    pub max_depth: usize,
    /// Bytes of one `className`, inline CSS value or marker name.
    pub max_class_name_bytes: usize,
    /// Classes in one `className` string.
    pub max_classes: usize,
    /// Bytes of all asset buffers of one render (images).
    pub max_asset_bytes: usize,
    /// Pixels (width × height) of one image, read from its header before
    /// anything is decoded, so decompression bombs fail early. Raster
    /// images inside an SVG count too.
    pub max_image_pixels: u64,
    /// Combined raster pixels of one render, checked from the headers before
    /// decoding. Each referenced buffer counts once, including rasters within
    /// SVGs and assets already in the engine's cache.
    pub max_total_image_pixels: u64,
    /// Estimated parsing work for the letterhead PDFs of one render, in bytes.
    /// Counts object and page tree traversal, stream expansion and embedding
    /// selected pages, including work saved by the cache.
    pub max_letterhead_parse_bytes: u64,
    /// Elements of one SVG as it is drawn, counted while it is converted,
    /// so SVG bombs fail early: every element instance (`<use>` copies
    /// included), one per 32 path segments or dash entries and one per 32
    /// gradient stops per painted element, plus one per `<style>` rule.
    /// Fixed bounds also apply with `unlimited`: one million expanded
    /// elements, one million path segments and dash entries, four cubics
    /// per arc, 256 element or gradient reference levels and 16 clip path
    /// levels. The XML parser reservation for literal `<` and `=` bytes is
    /// also bounded, at eight times the element budget (256 to one million).
    /// Reference cycles are refused with any setting.
    pub max_svg_elements: usize,
    /// UTF-8 bytes of one paragraph: a text node, a table cell's text or a
    /// placeholder's text. Marker values also use this limit. Individual number format
    /// separators and affixes additionally have a fixed 256-byte cap. SVG text shares this budget across the asset.
    /// Preserved tabs count as the spaces they expand to.
    /// Shaping needs about 20 bytes of memory per byte
    /// of text, so one huge text node cannot exhaust memory.
    pub max_text_bytes: usize,
    /// Bytes of one font file, checked when the font is registered.
    pub max_font_bytes: usize,
}

impl Limits {
    /// Checks render buffer lengths before the bindings copy host-owned memory.
    ///
    /// # Errors
    ///
    /// Returns `LimitExceeded` if the request or the combined assets exceed their limits.
    pub fn check_input_sizes(
        &self,
        input: usize,
        assets: impl Iterator<Item = usize>,
    ) -> Result<(), crate::Error> {
        let asset_bytes = assets.fold(0_u64, |sum, len| sum.saturating_add(len as u64));
        if asset_bytes > self.max_asset_bytes as u64 {
            return Err(crate::Error::new(
                crate::ErrorCode::LimitExceeded,
                format!(
                    "assets have {asset_bytes} bytes, the limit is {}",
                    self.max_asset_bytes
                ),
            ));
        }
        if input > self.max_input_bytes {
            return Err(crate::Error::new(
                crate::ErrorCode::LimitExceeded,
                format!(
                    "input has {input} bytes, the limit is {}",
                    self.max_input_bytes
                ),
            ));
        }
        Ok(())
    }

    /// Checks one font before a binding takes ownership of its bytes.
    ///
    /// # Errors
    ///
    /// Returns `LimitExceeded` when a font exceeds the configured byte limit.
    pub fn check_font_size(&self, bytes: usize, index: usize) -> Result<(), crate::Error> {
        if bytes > self.max_font_bytes {
            return Err(crate::Error::new(
                crate::ErrorCode::LimitExceeded,
                format!(
                    "font {index} has {bytes} bytes, the limit is {}",
                    self.max_font_bytes
                ),
            ));
        }
        Ok(())
    }

    /// Sets the limit a binding names `name` (for example `maxPages`) from a
    /// JavaScript number. `Infinity` lifts the limit; finite values truncate
    /// and saturate below that unlimited sentinel.
    ///
    /// # Errors
    ///
    /// Returns `InvalidDocument` for an unknown name or a negative or NaN value.
    #[doc(hidden)]
    pub fn set_by_name(&mut self, name: &str, value: f64) -> Result<(), crate::Error> {
        let target = match name {
            "maxInputBytes" => &mut self.max_input_bytes,
            "maxPages" => &mut self.max_pages,
            "maxNodes" => &mut self.max_nodes,
            "maxDepth" => &mut self.max_depth,
            "maxClassNameBytes" => &mut self.max_class_name_bytes,
            "maxClasses" => &mut self.max_classes,
            "maxAssetBytes" => &mut self.max_asset_bytes,
            "maxSvgElements" => &mut self.max_svg_elements,
            "maxTextBytes" => &mut self.max_text_bytes,
            "maxFontBytes" => &mut self.max_font_bytes,
            "maxImagePixels" => {
                self.max_image_pixels = limit_u64(value)?;
                return Ok(());
            }
            "maxTotalImagePixels" => {
                self.max_total_image_pixels = limit_u64(value)?;
                return Ok(());
            }
            "maxLetterheadParseBytes" => {
                self.max_letterhead_parse_bytes = limit_u64(value)?;
                return Ok(());
            }
            _ => {
                return Err(crate::Error::new(
                    crate::ErrorCode::InvalidDocument,
                    format!("unknown limit {name}"),
                ));
            }
        };
        *target = limit_usize(value)?;
        Ok(())
    }

    /// No configurable limit: for trusted batch jobs only.
    ///
    /// ```
    /// let limits = rentnerpdf::Limits::unlimited();
    /// assert_eq!(limits.max_pages, usize::MAX);
    /// ```
    #[must_use]
    pub fn unlimited() -> Self {
        Self {
            max_input_bytes: usize::MAX,
            max_pages: usize::MAX,
            max_nodes: usize::MAX,
            max_depth: usize::MAX,
            max_class_name_bytes: usize::MAX,
            max_classes: usize::MAX,
            max_asset_bytes: usize::MAX,
            max_image_pixels: u64::MAX,
            max_total_image_pixels: u64::MAX,
            max_letterhead_parse_bytes: u64::MAX,
            max_svg_elements: usize::MAX,
            max_text_bytes: usize::MAX,
            max_font_bytes: usize::MAX,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 256 * 1024 * 1024,
            max_pages: 100_000,
            max_nodes: 10_000_000,
            // The IR reader accepts up to 127 JSON containers; a node level uses two
            // (object and `children` array), so deeper trees fail during parsing.
            max_depth: 60,
            max_class_name_bytes: 16 * 1024,
            max_classes: 512,
            max_asset_bytes: 256 * 1024 * 1024,
            // About eight times a 12-megapixel photo; decoding one needs up
            // to 4 bytes per pixel (8 for 16-bit images).
            max_image_pixels: 100_000_000,
            // Ten images at the per-image limit, or 115 A4 pages scanned at
            // 300 dpi. JPEGs and opaque PNGs are embedded without decoding;
            // decoded images take 4 bytes per pixel (8 for 16-bit PNGs).
            max_total_image_pixels: 1_000_000_000,
            // Parsing work includes repeated reads and stream expansion.
            max_letterhead_parse_bytes: 256 * 1024 * 1024,
            // A detailed chart has a few thousand elements.
            max_svg_elements: 200_000,
            // A whole novel chapter without a break is far below; shaping
            // 4 MiB takes about 100 MiB of memory.
            max_text_bytes: 4 * 1024 * 1024,
            // Large CJK fonts have 20–30 MiB; collections are read up to
            // their first face, but the whole file stays in memory.
            max_font_bytes: 64 * 1024 * 1024,
        }
    }
}

fn invalid_limit() -> crate::Error {
    crate::Error::new(
        crate::ErrorCode::InvalidDocument,
        "a resource limit must be non-negative or Infinity",
    )
}

// Finite values truncate and saturate below the unlimited sentinel.
fn limit_usize(value: f64) -> Result<usize, crate::Error> {
    match value {
        f64::INFINITY => Ok(usize::MAX),
        value if value >= 0.0 => Ok((value as usize).min(usize::MAX - 1)),
        _ => Err(invalid_limit()),
    }
}

fn limit_u64(value: f64) -> Result<u64, crate::Error> {
    match value {
        f64::INFINITY => Ok(u64::MAX),
        value if value >= 0.0 => Ok((value as u64).min(u64::MAX - 1)),
        _ => Err(invalid_limit()),
    }
}

#[cfg(test)]
mod tests {
    use super::{Limits, limit_u64, limit_usize};
    use crate::ErrorCode;

    #[test]
    fn invalid_resource_limits_are_rejected() {
        for value in [-1.0, f64::NEG_INFINITY, f64::NAN] {
            assert!(
                limit_usize(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
            assert!(
                limit_u64(value).is_err_and(|error| error.code() == ErrorCode::InvalidDocument)
            );
        }
        assert!(
            Limits::default()
                .set_by_name("maxWidgets", 1.0)
                .is_err_and(|error| error.code() == ErrorCode::InvalidDocument
                    && error.message() == "unknown limit maxWidgets")
        );
    }

    #[test]
    fn valid_resource_limits_keep_their_existing_values() {
        let mut limits = Limits::default();
        for (value, expected) in [(0.0, 0), (-0.0, 0), (12.0, 12), (12.5, 12)] {
            assert!(limits.set_by_name("maxPages", value).is_ok());
            assert_eq!(limits.max_pages, expected);
            assert!(limits.set_by_name("maxImagePixels", value).is_ok());
            assert_eq!(limits.max_image_pixels, expected as u64);
        }
        assert!(limits.set_by_name("maxPages", f64::MAX).is_ok());
        assert_eq!(limits.max_pages, usize::MAX - 1);
        assert!(limits.set_by_name("maxImagePixels", f64::MAX).is_ok());
        assert_eq!(limits.max_image_pixels, u64::MAX - 1);
        assert!(limits.set_by_name("maxPages", f64::INFINITY).is_ok());
        assert_eq!(limits.max_pages, usize::MAX);
        assert!(limits.set_by_name("maxImagePixels", f64::INFINITY).is_ok());
        assert_eq!(limits.max_image_pixels, u64::MAX);
    }
}
