//! The errors of JBIG2 decoding, grouped by where they occur.
//!
//! The PDF filter only needs to know whether decoding failed, but the decoder itself tells
//! some errors apart: running out of segment data ends the segment list, and exceeding the
//! memory limit aborts the page even for regions whose errors are otherwise skipped.

/// An error that occurred while decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DecodeError {
    /// Errors related to reading/parsing data.
    Parse(ParseError),
    /// Errors related to file structure.
    Format(FormatError),
    /// Errors related to segment processing.
    Segment(SegmentError),
    /// Errors related to Huffman decoding.
    Huffman(HuffmanError),
    /// Errors related to region parameters.
    Region(RegionError),
    /// Errors related to template configuration.
    Template(TemplateError),
    /// Errors related to symbol handling.
    Symbol(SymbolError),
    /// Arithmetic overflow in calculations.
    Overflow(OverflowError),
    /// Decoding would need more memory than the limit.
    MemoryLimitExceeded,
    /// Feature not yet implemented.
    Unsupported,
}

/// Errors related to reading/parsing data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ParseError {
    /// Unexpected end of input.
    UnexpectedEof,
}

/// Errors related to file structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatError {
    /// Missing required page information segment.
    MissingPageInfo,
    /// Page height unknown with no stripe segments.
    UnknownPageHeight,
    /// Page has zero width or height.
    EmptyPage,
}

/// Errors related to segment processing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegmentError {
    /// Invalid referred-to segment count.
    InvalidReferredCount,
    /// Segment refers to a segment it must not refer to.
    InvalidReference,
    /// Missing end marker for unknown-length region.
    MissingEndMarker,
    /// A segment other than an immediate generic region has an unknown length.
    InvalidUnknownLength,
    /// Missing required pattern dictionary.
    MissingPatternDictionary,
    /// A stream holds more segments than the decoder accepts.
    TooManySegments,
}

/// Errors related to Huffman decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HuffmanError {
    /// Invalid Huffman code sequence.
    InvalidCode,
    /// Invalid Huffman table selection.
    InvalidSelection,
    /// Not enough referred Huffman tables.
    MissingTables,
    /// Unexpected out-of-band value.
    UnexpectedOob,
    /// Huffman table has conflicting codes.
    ConflictingCodes,
}

/// Errors related to region parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegionError {
    /// Invalid combination operator value.
    InvalidCombinationOperator,
    /// Region with invalid dimension.
    InvalidDimension,
    /// The grid cells of a halftone region and the patterns drawn into them cover its area
    /// too many times.
    TooManyPatternPixels,
}

/// Errors related to template configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TemplateError {
    /// Invalid adaptive template pixel location.
    InvalidAtPixel,
}

/// Errors related to symbol handling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SymbolError {
    /// No symbols available for text region.
    NoSymbols,
    /// The symbol dictionary contains more symbols than expected.
    TooManySymbols,
    /// Symbol ID out of valid range.
    OutOfRange,
    /// Unexpected out-of-band value.
    UnexpectedOob,
    /// An invalid symbol was encountered.
    Invalid,
    /// Strip delta multiplication overflowed.
    InvalidStripDelta,
    /// A text region declares more symbol instances than its data can code.
    TooManyInstances,
    /// The symbol instances of a text region draw and refine too many pixels for its area.
    TooManyInstancePixels,
}

/// Arithmetic overflow errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverflowError {
    /// Bitmap dimension computation overflowed.
    BitmapDimension,
    /// Halftone grid dimension computation overflowed.
    GridDimension,
    /// Placement coordinate computation overflowed.
    PlacementCoordinate,
    /// Reference offset computation overflowed.
    ReferenceOffset,
    /// Index computation overflowed.
    Index,
    /// A symbol dictionary or region has too many symbols.
    SymbolCount,
}

impl From<ParseError> for DecodeError {
    fn from(e: ParseError) -> Self {
        Self::Parse(e)
    }
}

impl From<FormatError> for DecodeError {
    fn from(e: FormatError) -> Self {
        Self::Format(e)
    }
}

impl From<SegmentError> for DecodeError {
    fn from(e: SegmentError) -> Self {
        Self::Segment(e)
    }
}

impl From<HuffmanError> for DecodeError {
    fn from(e: HuffmanError) -> Self {
        Self::Huffman(e)
    }
}

impl From<RegionError> for DecodeError {
    fn from(e: RegionError) -> Self {
        Self::Region(e)
    }
}

impl From<TemplateError> for DecodeError {
    fn from(e: TemplateError) -> Self {
        Self::Template(e)
    }
}

impl From<SymbolError> for DecodeError {
    fn from(e: SymbolError) -> Self {
        Self::Symbol(e)
    }
}

impl From<OverflowError> for DecodeError {
    fn from(e: OverflowError) -> Self {
        Self::Overflow(e)
    }
}

/// Result type for JBIG2 decoding operations.
pub(crate) type Result<T> = core::result::Result<T, DecodeError>;

/// Return early with the given error, converted into a [`DecodeError`].
macro_rules! bail {
    ($err:expr) => {
        return Err($err.into())
    };
}

/// Wrap the given error, converted into a [`DecodeError`], into an `Err`.
macro_rules! err {
    ($err:expr) => {
        Err($err.into())
    };
}

pub(crate) use bail;
pub(crate) use err;
