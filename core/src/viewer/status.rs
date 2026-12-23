//! What the entry points of the viewer's WebAssembly modules return.

use crate::viewer::Error;

#[repr(u32)]
pub(super) enum Status {
    Ok = 0,
    InvalidPdf = 1,
    EncryptedPdf = 2,
    PageNotFound = 3,
    InvalidScale = 4,
    Limit = 5,
    Cancelled = 6,
    UnsupportedContent = 7,
    NoInput = 8,
    NoDocument = 9,
    InvalidLayout = 10,
    MissingFormFont = 11,
    MissingFormGlyph = 12,
    FontNotFound = 13,
    UnsupportedFont = 14,
    UnshapedFormText = 15,
}

impl From<Error> for Status {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidPdf => Self::InvalidPdf,
            Error::InvalidLayout => Self::InvalidLayout,
            Error::EncryptedPdf => Self::EncryptedPdf,
            Error::PageNotFound => Self::PageNotFound,
            Error::InvalidScale => Self::InvalidScale,
            Error::Limit => Self::Limit,
            Error::Cancelled => Self::Cancelled,
            Error::UnsupportedContent => Self::UnsupportedContent,
            Error::MissingFormFont => Self::MissingFormFont,
            Error::MissingFormGlyph => Self::MissingFormGlyph,
            Error::FontNotFound => Self::FontNotFound,
            Error::UnsupportedFont => Self::UnsupportedFont,
        }
    }
}
