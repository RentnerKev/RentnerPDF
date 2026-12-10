//! Errors of building a PDF.
//!
//! EXTENSION: later stages add the variants of the XMP, tagging and named-destination errors
//! here.

use std::fmt::{self, Display, Formatter};

use crate::configure::ValidationReport;
use crate::embed::{PdfDocument, PdfError};
use crate::image::Image;
use crate::surface::Location;
use crate::text::Font;

/// What went wrong when a document was written.
#[derive(Debug, Clone)]
pub enum Error {
    /// The document violates a standard. `finish_relaxed` returns the file anyway.
    Validation(ValidationReport),
    /// A limit of the PDF version is exceeded.
    Limit(LimitError),
    /// An image could not be decoded.
    Image(Image, Option<Location>, String),
    /// An image has 16 bits per component, which the PDF version does not support.
    SixteenBitImage(Image, Option<Location>),
    /// A page of another PDF could not be embedded.
    Pdf(PdfDocument, PdfError, Option<Location>),
    /// A font could not be embedded, for example because it has no outlines or its tables are
    /// malformed.
    Font(Font, String),
}

/// A limit that PDF 1.4 imposes on the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitError {
    /// A real number is larger than 32767.
    TooLargeFloat,
    /// An array has more than 8191 elements.
    TooLongArray,
    /// A dictionary has more than 4095 entries.
    TooLongDictionary,
}

/// The result of building a PDF.
pub type Result<T> = std::result::Result<T, Error>;

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Validation(errors) => write!(f, "{} validation error(s)", errors.len()),
            Self::Limit(error) => write!(f, "the PDF version's limits are exceeded: {error:?}"),
            Self::Image(_, _, message) => write!(f, "image error: {message}"),
            Self::SixteenBitImage(..) => f.write_str("16-bit images need a newer PDF version"),
            Self::Pdf(_, error, _) => write!(f, "cannot embed a PDF page: {error}"),
            Self::Font(_, message) => write!(f, "font error: {message}"),
        }
    }
}

impl std::error::Error for Error {}
