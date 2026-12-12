//! Segment headers (T.88 7.2) and the sequential segment organisation of embedded streams.

use crate::interpreter::codec::jbig2::error::{
    DecodeError, ParseError, Result, SegmentError, bail, err,
};
use crate::interpreter::codec::jbig2::reader::Reader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SegmentType {
    SymbolDictionary,
    IntermediateTextRegion,
    ImmediateTextRegion,
    ImmediateLosslessTextRegion,
    PatternDictionary,
    IntermediateHalftoneRegion,
    ImmediateHalftoneRegion,
    ImmediateLosslessHalftoneRegion,
    IntermediateGenericRegion,
    ImmediateGenericRegion,
    ImmediateLosslessGenericRegion,
    IntermediateGenericRefinementRegion,
    ImmediateGenericRefinementRegion,
    ImmediateLosslessGenericRefinementRegion,
    PageInformation,
    EndOfPage,
    EndOfStripe,
    EndOfFile,
    Profiles,
    Tables,
    ColourPalette,
    Extension,
    Reserved,
}

impl SegmentType {
    pub(crate) fn is_immediate_region(self) -> bool {
        matches!(
            self,
            Self::ImmediateTextRegion
                | Self::ImmediateLosslessTextRegion
                | Self::ImmediateHalftoneRegion
                | Self::ImmediateLosslessHalftoneRegion
                | Self::ImmediateGenericRegion
                | Self::ImmediateLosslessGenericRegion
                | Self::ImmediateGenericRefinementRegion
                | Self::ImmediateLosslessGenericRefinementRegion
        )
    }

    fn from_type_value(value: u8) -> Self {
        match value {
            0 => Self::SymbolDictionary,
            4 => Self::IntermediateTextRegion,
            6 => Self::ImmediateTextRegion,
            7 => Self::ImmediateLosslessTextRegion,
            16 => Self::PatternDictionary,
            20 => Self::IntermediateHalftoneRegion,
            22 => Self::ImmediateHalftoneRegion,
            23 => Self::ImmediateLosslessHalftoneRegion,
            36 => Self::IntermediateGenericRegion,
            38 => Self::ImmediateGenericRegion,
            39 => Self::ImmediateLosslessGenericRegion,
            40 => Self::IntermediateGenericRefinementRegion,
            42 => Self::ImmediateGenericRefinementRegion,
            43 => Self::ImmediateLosslessGenericRefinementRegion,
            48 => Self::PageInformation,
            49 => Self::EndOfPage,
            50 => Self::EndOfStripe,
            51 => Self::EndOfFile,
            52 => Self::Profiles,
            53 => Self::Tables,
            54 => Self::ColourPalette,
            62 => Self::Extension,
            _ => Self::Reserved,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct SegmentHeader {
    pub(crate) segment_number: u32,
    pub(crate) segment_type: SegmentType,
    pub(crate) referred_to_segments: Vec<u32>,
    /// The length of the segment data, or `None` for an immediate generic region whose
    /// end is marked in the data.
    pub(crate) data_length: Option<u32>,
}

#[derive(Debug)]
pub(crate) struct Segment<'a> {
    pub(crate) header: SegmentHeader,
    pub(crate) data: &'a [u8],
}

/// The most segments a stream may hold. Their headers are parsed before the memory budget of
/// a decode exists; pages hold a few segments per stripe or text line.
const MAX_SEGMENTS: usize = 1 << 16;

/// Parse segments, each header followed by its data, until the end of the data or an end
/// of file segment. Truncated data ends the list after the last complete segment, and so
/// does a segment whose end can't be found.
pub(crate) fn parse_segments_sequential<'a>(
    reader: &mut Reader<'a>,
    segments: &mut Vec<Segment<'a>>,
) -> Result<()> {
    loop {
        if reader.at_end() {
            break;
        }

        if segments.len() >= MAX_SEGMENTS {
            bail!(SegmentError::TooManySegments);
        }

        let segment = match parse_segment(reader) {
            Ok(segment) => segment,
            Err(
                DecodeError::Parse(ParseError::UnexpectedEof)
                | DecodeError::Segment(SegmentError::InvalidUnknownLength),
            ) => break,
            Err(e) => return Err(e),
        };

        let is_eof = matches!(segment.header.segment_type, SegmentType::EndOfFile);
        segments.push(segment);

        if is_eof {
            break;
        }
    }

    Ok(())
}

pub(crate) fn parse_segment_header(reader: &mut Reader<'_>) -> Result<SegmentHeader> {
    let segment_number = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;

    let flags = reader.read_byte().ok_or(ParseError::UnexpectedEof)?;

    let segment_type = SegmentType::from_type_value(flags & 0x3F);

    let page_association_long = flags & 0x40 != 0;

    let count_and_retention = reader.read_byte().ok_or(ParseError::UnexpectedEof)?;
    let short_count = (count_and_retention >> 5) & 0x07;

    if short_count == 5 || short_count == 6 {
        bail!(SegmentError::InvalidReferredCount);
    }

    let referred_to_count = if short_count < 7 {
        short_count as u32
    } else {
        let rest = reader.read_bytes(3).ok_or(ParseError::UnexpectedEof)?;
        u32::from_be_bytes([count_and_retention & 0x1F, rest[0], rest[1], rest[2]])
    };

    if short_count == 7 {
        let retention_bytes = (referred_to_count as usize + 1).div_ceil(8);
        reader
            .skip_bytes(retention_bytes)
            .ok_or(ParseError::UnexpectedEof)?;
    }

    let number_size = if segment_number <= 256 {
        1
    } else if segment_number <= 65536 {
        2
    } else {
        4
    };
    let numbers = (referred_to_count as usize)
        .checked_mul(number_size)
        .and_then(|len| reader.read_bytes(len))
        .ok_or(ParseError::UnexpectedEof)?;

    let mut referred_to_segments = Vec::with_capacity(referred_to_count as usize);
    for bytes in numbers.chunks_exact(number_size) {
        let referred = bytes
            .iter()
            .fold(0, |acc, &byte| (acc << 8) | u32::from(byte));

        if referred >= segment_number {
            bail!(SegmentError::InvalidReference);
        }

        referred_to_segments.push(referred);
    }

    // The page association; embedded streams hold a single page.
    let page_association_size = if page_association_long { 4 } else { 1 };
    reader
        .skip_bytes(page_association_size)
        .ok_or(ParseError::UnexpectedEof)?;

    let data_length_raw = reader.read_u32().ok_or(ParseError::UnexpectedEof)?;
    let data_length = if data_length_raw == 0xFFFFFFFF {
        None
    } else {
        Some(data_length_raw)
    };

    Ok(SegmentHeader {
        segment_number,
        segment_type,
        referred_to_segments,
        data_length,
    })
}

pub(crate) fn parse_segment<'a>(reader: &mut Reader<'a>) -> Result<Segment<'a>> {
    let header = parse_segment_header(reader)?;
    parse_segment_data(reader, header)
}

pub(crate) fn parse_segment_data<'a>(
    reader: &mut Reader<'a>,
    header: SegmentHeader,
) -> Result<Segment<'a>> {
    let data = if let Some(len) = header.data_length {
        reader
            .read_bytes(len as usize)
            .ok_or(ParseError::UnexpectedEof)?
    } else if header.segment_type == SegmentType::ImmediateGenericRegion {
        let len = scan_for_immediate_generic_region_size(reader)?;
        reader.read_bytes(len).ok_or(ParseError::UnexpectedEof)?
    } else {
        // T.88 7.2.7 allows the unknown length for immediate generic regions only; the
        // end of other segments is unknown.
        bail!(SegmentError::InvalidUnknownLength);
    };

    Ok(Segment { header, data })
}

// The length of an immediate generic region with unknown length: its data ends with an end
// marker followed by the row count.
fn scan_for_immediate_generic_region_size(reader: &Reader<'_>) -> Result<usize> {
    let mut scan = reader.clone();
    let start_offset = scan.byte_pos();

    scan.skip_bytes(17).ok_or(ParseError::UnexpectedEof)?;
    let flags = scan.read_byte().ok_or(ParseError::UnexpectedEof)?;
    let uses_mmr = (flags & 1) != 0;

    // The AT flags can contain the end marker, so the search starts after them.
    let at_bytes = match (uses_mmr, (flags >> 1) & 0x03, flags & 0x10 != 0) {
        (true, _, _) => 0,
        (false, 0, false) => 8,
        (false, 0, true) => 24,
        (false, _, _) => 2,
    };
    scan.skip_bytes(at_bytes).ok_or(ParseError::UnexpectedEof)?;

    let end_marker: [u8; 2] = if uses_mmr { [0x00, 0x00] } else { [0xFF, 0xAC] };

    while let Some(bytes) = scan.peek_bytes(6) {
        if bytes[..2] == end_marker {
            return Ok(scan.byte_pos() - start_offset + 2 + 4);
        }
        scan.skip_bytes(1).ok_or(ParseError::UnexpectedEof)?;
    }

    err!(SegmentError::MissingEndMarker)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // A segment header on page 1 with a one-byte number and no referred segments.
    fn header(number: u8, segment_type: u8, data_length: u32) -> Vec<u8> {
        let mut header = vec![0, 0, 0, number, segment_type, 0, 1];
        header.extend_from_slice(&data_length.to_be_bytes());
        header
    }

    fn parse(data: &[u8]) -> Result<Vec<Segment<'_>>> {
        let mut segments = Vec::new();
        parse_segments_sequential(&mut Reader::new(data), &mut segments)?;
        Ok(segments)
    }

    #[test]
    fn streams_hold_a_bounded_number_of_segments() {
        let profiles = header(0, 52, 0);
        assert_eq!(
            parse(&profiles.repeat(MAX_SEGMENTS)).unwrap().len(),
            MAX_SEGMENTS
        );

        let error = parse(&profiles.repeat(MAX_SEGMENTS + 1)).err();
        assert_eq!(
            error,
            Some(DecodeError::Segment(SegmentError::TooManySegments))
        );
    }

    // An MMR-coded immediate generic region whose data ends with the end marker `00 00` and
    // the row count.
    #[test]
    fn immediate_generic_regions_may_have_an_unknown_length() {
        let mut data = header(1, 38, u32::MAX);
        data.extend_from_slice(&[0; 17]);
        data.extend_from_slice(&[0x01, 0xAB, 0x00, 0x00, 0, 0, 0, 1]);

        let segments = parse(&data).unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].data.len(), 25);
    }

    // The end of other segments with an unknown length can't be found, so the list ends
    // before them.
    #[test]
    fn other_segments_with_an_unknown_length_end_the_list() {
        let mut data = header(0, 52, 0);
        data.extend(header(1, 6, u32::MAX));
        data.extend_from_slice(&[0; 32]);

        let segments = parse(&data).unwrap();
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].header.segment_type, SegmentType::Profiles);
    }

    // The first segment header example of T.88.
    #[test]
    fn test_segment_header_example_1() {
        let data = [
            0x00, 0x00, 0x00, 0x20, 0x86, 0x6B, 0x02, 0x1E, 0x05, 0x04, 0x00, 0x00, 0x00, 0x10,
        ];

        let mut reader = Reader::new(&data);
        let header = parse_segment_header(&mut reader).unwrap();

        assert_eq!(header.segment_number, 32);
        assert_eq!(header.segment_type, SegmentType::ImmediateTextRegion);
        assert_eq!(header.referred_to_segments, vec![2, 30, 5]);
        assert_eq!(header.data_length, Some(16));
        assert!(reader.at_end());
    }

    // The second segment header example of T.88.
    #[test]
    fn test_segment_header_example_2() {
        #[rustfmt::skip]
        let data = [
            0x00, 0x00, 0x02, 0x34,
            0x40,
            0xE0, 0x00, 0x00, 0x09,
            0x02, 0xFD,
            0x01, 0x00,
            0x00, 0x02,
            0x00, 0x1E,
            0x00, 0x05,
            0x02, 0x00,
            0x02, 0x01,
            0x02, 0x02,
            0x02, 0x03,
            0x02, 0x04,
            0x00, 0x00, 0x04, 0x01,
            0x00, 0x00, 0x00, 0x20,
        ];

        let mut reader = Reader::new(&data);
        let header = parse_segment_header(&mut reader).unwrap();

        assert_eq!(header.segment_number, 564);
        assert_eq!(header.segment_type, SegmentType::SymbolDictionary);
        assert_eq!(
            header.referred_to_segments,
            vec![256, 2, 30, 5, 512, 513, 514, 515, 516]
        );
        assert_eq!(header.data_length, Some(32));
        assert!(reader.at_end());
    }
}
