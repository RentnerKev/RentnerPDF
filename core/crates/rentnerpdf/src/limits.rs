//! Resource limits for untrusted input (D-14): generous defaults, configurable.

/// Upper bounds checked while decoding and laying out a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Size of the encoded IR input in bytes.
    pub max_input_bytes: usize,
    /// Pages in the output, including pages created by overflow.
    pub max_pages: usize,
    /// Content nodes in the input.
    pub max_nodes: usize,
    /// Nesting depth of content nodes below a page.
    pub max_depth: usize,
    /// Bytes of one `className` string.
    pub max_class_name_bytes: usize,
    /// Classes in one `className` string.
    pub max_classes: usize,
    /// Bytes of all asset buffers of one render (images).
    pub max_asset_bytes: usize,
    /// Pixels (width × height) of one image, read from its header before
    /// anything is decoded, so decompression bombs fail early. Raster
    /// images inside an SVG count too.
    pub max_image_pixels: u64,
    /// Elements of one SVG after `<use>` references are expanded, counted
    /// before the SVG is converted, so reference bombs fail early.
    pub max_svg_elements: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 256 * 1024 * 1024,
            max_pages: 100_000,
            max_nodes: 10_000_000,
            // serde_json stops at 128 nested JSON values; a node level uses two
            // (object and `children` array), so deeper trees fail during parsing.
            max_depth: 60,
            max_class_name_bytes: 16 * 1024,
            max_classes: 512,
            max_asset_bytes: 256 * 1024 * 1024,
            // About eight times a 12-megapixel photo; decoding one needs up
            // to 4 bytes per pixel (8 for 16-bit images).
            max_image_pixels: 100_000_000,
            // A detailed chart has a few thousand elements; usvg's own hard
            // limit is 1,000,000.
            max_svg_elements: 200_000,
        }
    }
}
