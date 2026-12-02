//! Resource limits for untrusted input (D-14): generous defaults, configurable.

/// Upper bounds checked while decoding and laying out a document.
///
/// Every render checks its own document against them, so a batch of
/// renders never adds up its documents. [`Limits::unlimited`] lifts all of
/// them for trusted input; the parsers' fixed bounds stay (JSON nests at
/// most 128 values, React markup at most 256 elements, usvg reads at most
/// 1,000,000 SVG elements), so no input can exhaust the stack.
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
    /// Pixels of all images of one render together: every image buffer
    /// once (however many nodes use it, and whether or not the engine's
    /// image cache already holds it decoded) and the raster images inside
    /// SVGs. Counted from the headers before an image is decoded.
    pub max_total_image_pixels: u64,
    /// Parsing work for the letterhead PDFs of one render, in bytes read,
    /// decoded or allocated: what reading each file can cost (re-reading a
    /// damaged file, looking objects up again, decoding cross-reference and
    /// object streams) and the decoded content of every page it embeds.
    /// Measured before the PDF parser runs.
    pub max_letterhead_parse_bytes: u64,
    /// Elements of one SVG as usvg will build them, counted before the SVG
    /// is converted, so SVG bombs fail early: `<use>` copies, referenced
    /// content per reference, marker content per vertex, one per 32 curve
    /// segments and 256 per filtered element. Reference cycles and nesting
    /// deeper than 256 levels are refused with any setting.
    pub max_svg_elements: usize,
    /// UTF-8 bytes of one paragraph: a text node, a table cell's text or a
    /// placeholder's text. Shaping needs about 20 bytes of memory per byte
    /// of text, so one huge text node cannot exhaust memory.
    pub max_text_bytes: usize,
    /// Bytes of one font file, checked when the font is registered.
    pub max_font_bytes: usize,
}

impl Limits {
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
            // serde_json stops at 128 nested JSON values; a node level uses two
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
            // Valid letterheads cost a few times their size: this covers
            // files of about 25 MB and more (compressed images are cheap).
            max_letterhead_parse_bytes: 256 * 1024 * 1024,
            // A detailed chart has a few thousand elements; usvg's own hard
            // limit is 1,000,000.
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
