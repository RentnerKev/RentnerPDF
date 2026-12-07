use std::fmt;

/// An error in the container header, before pixel data is read.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RasterHeaderError {
    /// The container ends inside a header or block.
    Truncated,
    /// The header contradicts the container format.
    Invalid(&'static str),
}

impl fmt::Display for RasterHeaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => f.write_str("the file ends inside its header"),
            Self::Invalid(reason) => f.write_str(reason),
        }
    }
}

pub(super) fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], RasterHeaderError> {
    let (bytes, rest) = input
        .split_at_checked(len)
        .ok_or(RasterHeaderError::Truncated)?;
    *input = rest;
    Ok(bytes)
}
