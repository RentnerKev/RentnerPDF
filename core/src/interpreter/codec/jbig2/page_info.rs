//! The page information segment, reduced to what composing the page needs.

use crate::interpreter::codec::jbig2::error::{ParseError, Result};
use crate::interpreter::codec::jbig2::reader::Reader;

#[derive(Debug, Clone)]
pub(crate) struct PageInformation {
    pub(crate) width: u32,
    /// The height, or `0xFFFF_FFFF` if end-of-stripe segments determine it.
    pub(crate) height: u32,
    /// The value of the pixels that no region covers.
    pub(crate) default_pixel: bool,
}

pub(crate) fn parse_page_information(reader: &mut Reader<'_>) -> Result<PageInformation> {
    let width = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;
    let height = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;

    // The X and Y resolutions.
    reader.skip_bytes(8).ok_or(ParseError::UnexpectedEof)?;

    let flags = reader.read_byte().ok_or(ParseError::UnexpectedEof)?;

    // The striping information.
    reader.skip_bytes(2).ok_or(ParseError::UnexpectedEof)?;

    Ok(PageInformation {
        width,
        height,
        default_pixel: flags & 0x04 != 0,
    })
}
