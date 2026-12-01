//! Output standards (Phase 5): the conformance levels a document selects.

use serde::Deserialize;

/// A standard the PDF conforms to. krilla validates the document while
/// writing it; content the standard forbids fails the render with
/// `STANDARD_VIOLATION` instead of producing an invalid file.
///
/// PDF/UA-1 (ISO 14289-1) writes a tagged PDF (see `tagged`) whose title
/// viewers show in their title bar, with the PDF/UA identification in the
/// XMP metadata. It needs `meta.title`, `meta.lang` and alt text for every
/// image, SVG and figure that is not decorative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum Standard {
    #[serde(rename = "pdf-ua-1")]
    PdfUa1,
}

impl Standard {
    /// The name in the IR and in messages, for example `pdf-ua-1`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PdfUa1 => "pdf-ua-1",
        }
    }
}
