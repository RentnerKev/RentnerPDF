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
