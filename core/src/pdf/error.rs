//! Errors of building a PDF.

use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use crate::pdf::configure::ValidationReport;
use crate::pdf::embedded_pdf::{PdfDocument, PdfError};
use crate::pdf::image::Image;
use crate::pdf::metadata::xmp::XmpError;
use crate::pdf::surface::Location;
use crate::pdf::tagging::TagId;
use crate::pdf::text::{Font, StandardFont};

/// What went wrong when a document was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The document violates a standard. `finish_relaxed` returns the file anyway.
    Validation(ValidationReport),
    /// A limit of the PDF version is exceeded.
    Limit(LimitError),
    /// The same destination name has been associated with two different destinations.
    DuplicateNamedDestination(Arc<String>),
    /// Two tags have the same [`TagId`].
    DuplicateTagId(TagId, Option<Location>),
    /// A [`TagId`] that a table cell refers to does not exist in the tag tree.
    UnknownTagId(TagId, Option<Location>),
    /// An invalid set of custom XMP properties was provided in the
    /// [`Metadata`](crate::pdf::metadata::Metadata).
    Xmp(XmpError),
    /// An image could not be decoded.
    Image(Image, Option<Location>, String),
    /// An image has 16 bits per component, which the PDF version does not support.
    SixteenBitImage(Image, Option<Location>),
    /// A page of another PDF could not be embedded.
    Pdf(PdfDocument, PdfError, Option<Location>),
    /// A font could not be embedded, for example because it has no outlines or its tables are
    /// malformed.
    Font(Font, String),
    /// A standard font was used in PDF 2.0, which does not have them.
    StandardFont(StandardFont),
    /// The API was used in a way that cannot produce a valid file, for example a tag tree
    /// that places an identifier twice or marked content that is started inside marked
    /// content. The message says what.
    Usage(&'static str),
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
            Self::Limit(error) => write!(f, "PDF version limit exceeded: {error}"),
            Self::DuplicateNamedDestination(name) => {
                write!(f, "duplicate named destination: {name}")
            }
            Self::DuplicateTagId(id, location) => {
                write!(f, "duplicate tag id {id:?}")?;
                write_location(f, *location)
            }
            Self::UnknownTagId(id, location) => {
                write!(f, "unknown tag id {id:?}")?;
                write_location(f, *location)
            }
            Self::Xmp(error) => write!(f, "invalid custom XMP metadata: {error}"),
            Self::Image(_, _, message) => write!(f, "image error: {message}"),
            Self::SixteenBitImage(..) => f.write_str("16-bit images need a newer PDF version"),
            Self::Pdf(_, error, _) => write!(f, "cannot embed a PDF page: {error}"),
            Self::Font(font, message) => match font.postscript_name() {
                Some(name) => write!(f, "failed to embed font {name}: {message}"),
                None => write!(f, "failed to embed font: {message}"),
            },
            Self::Usage(message) => write!(f, "invalid use: {message}"),
            Self::StandardFont(font) => write!(
                f,
                "the standard font {} is not available in PDF 2.0",
                font.base_font()
            ),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Limit(error) => Some(error),
            Self::Xmp(error) => Some(error),
            Self::Pdf(_, error, _) => Some(error),
            _ => None,
        }
    }
}

impl Display for LimitError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLargeFloat => "a float exceeded the maximum allowed size",
            Self::TooLongArray => "an array exceeded the maximum allowed length",
            Self::TooLongDictionary => {
                "a dictionary exceeded the maximum allowed number of entries"
            }
        })
    }
}

impl std::error::Error for LimitError {}

fn write_location(f: &mut Formatter<'_>, location: Option<Location>) -> fmt::Result {
    match location {
        Some(location) => write!(f, " at location {location}"),
        None => Ok(()),
    }
}
