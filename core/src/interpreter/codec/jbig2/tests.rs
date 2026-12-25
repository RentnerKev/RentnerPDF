use super::*;
use error::{RegionError, SymbolError};

const TOO_MANY_INSTANCES: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstances);
pub(super) const TOO_MANY_PIXELS: DecodeError =
    DecodeError::Symbol(SymbolError::TooManyInstancePixels);

// The page information of a 32 × 32 page: width, height, resolutions, flags and striping.
pub(super) const PAGE_INFORMATION: [u8; 19] =
    [0, 0, 0, 32, 0, 0, 0, 32, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

// A Huffman-coded symbol dictionary that exports one black 1 × 1 symbol: height 1 (`0` in
// table B.4), width 1 (`10` in B.2), the end of the height class (`111111`), an
// uncompressed collective bitmap (`00000` in B.1) and the export runs 0 and 1 (B.1).
const DOT_DICTIONARY: [u8; 15] = [
    0x00, 0x01, 0, 0, 0, 1, 0, 0, 0, 1, 0x5F, 0x80, 0x80, 0x00, 0x40,
];

// An embedded segment with a one-byte number on page 1.
pub(super) fn segment(number: u8, segment_type: u8, referred_to: &[u8], data: &[u8]) -> Vec<u8> {
    let mut segment = vec![
        0,
        0,
        0,
        number,
        segment_type,
        (referred_to.len() as u8) << 5,
    ];
    segment.extend_from_slice(referred_to);
    segment.push(1);
    segment.extend_from_slice(&(data.len() as u32).to_be_bytes());
    segment.extend_from_slice(data);
    segment
}

// A page whose immediate text region covers it and places `instances` of the dot symbol,
// decoded with the given region flags from arithmetic-coded data.
fn text_page(region_flags: u16, instances: u32, coded: &[u8]) -> Vec<u8> {
    let mut region = PAGE_INFORMATION[..8].to_vec();
    region.extend_from_slice(&[0; 9]);
    region.extend_from_slice(&region_flags.to_be_bytes());
    region.extend_from_slice(&instances.to_be_bytes());
    region.extend_from_slice(coded);

    let mut page = segment(0, 48, &[], &PAGE_INFORMATION);
    page.extend(segment(1, 0, &[], &DOT_DICTIONARY));
    page.extend(segment(2, 6, &[1], &region));
    page
}

// A page whose immediate halftone region covers it with a grid of one-pixel cells, which
// all draw the only pattern of the dictionary: a white 1 × 1 pattern, MMR-coded.
fn halftone_page(grid_width: u32, grid_height: u32) -> Vec<u8> {
    let mut region = PAGE_INFORMATION[..8].to_vec();
    region.extend_from_slice(&[0; 9]);
    region.push(0x01);
    region.extend_from_slice(&grid_width.to_be_bytes());
    region.extend_from_slice(&grid_height.to_be_bytes());
    region.extend_from_slice(&[0; 8]);
    region.extend_from_slice(&[0x01, 0x00, 0x00, 0x00]);

    let mut page = segment(0, 48, &[], &PAGE_INFORMATION);
    page.extend(segment(1, 16, &[], &[0x01, 1, 1, 0, 0, 0, 0]));
    page.extend(segment(2, 22, &[1], &region));
    page
}

// The result of every segment of a page, which `Page::decode` hides for failed regions.
pub(super) fn segment_results(data: &[u8]) -> Vec<Result<ControlFlow<()>>> {
    let page = Page::new_embedded(data, None).unwrap();
    let mut state = DecodeState::new();
    let mut bitmap = Bitmap::new(page.size.width, page.size.height, &mut state.budget).unwrap();
    let mut page_state = PageState::new(page.size.default_pixel);

    page.segments
        .iter()
        .map(|seg| {
            let result = decode_segment(seg, &mut bitmap, &mut page_state, None, &mut state);
            state.budget.end_segment();
            result
        })
        .collect()
}

// Modelled on a fuzzed page that decoded for over a minute: a text region (arithmetic
// coding, reference corner top left) that declares 370 million instances in one byte of
// data. Without the limit, this one decodes for 13 seconds in a release build.
#[test]
fn text_region_instances_are_bounded_by_the_coded_data() {
    let data = text_page(0x0010, 370_000_000, &[0x0A]);
    let results = segment_results(&data);
    assert!(results[1].is_ok());
    assert_eq!(results[2], Err(TOO_MANY_INSTANCES));

    let page = Page::new_embedded(&data, None).unwrap().decode().unwrap();
    assert!(page.rows().all(|row| row[0] == 0));
}

// A text region whose instances refine the dot (refinement template 1) into bitmaps far
// larger than the region: six bytes pay for its 192 instances, which decoded for a second
// without the limit.
#[test]
fn text_region_refinements_are_bounded_by_the_region_area() {
    let data = text_page(0x8012, 192, &[0xF0, 0x3B, 0x85, 0x18, 0x1E, 0xF6]);
    assert_eq!(segment_results(&data)[2], Err(TOO_MANY_PIXELS));
}

// The aggregated symbols of a dictionary draw on its coded data like a text region. This
// dictionary is Huffman-coded with refinement template 1 and aggregates 370 million
// instances (`111` and 32 bits in table B.1) into its only symbol of height 1 and width 1.
#[test]
fn aggregated_instances_are_bounded_by_the_dictionary_data() {
    let dictionary = [
        0x10, 0x03, 0, 0, 0, 1, 0, 0, 0, 1, 0x5C, 0x58, 0x32, 0xFD, 0xC0,
    ];
    let mut data = segment(0, 48, &[], &PAGE_INFORMATION);
    data.extend(segment(1, 0, &[], &dictionary));

    let page = Page::new_embedded(&data, None).unwrap();
    assert_eq!(page.decode().err(), Some(TOO_MANY_INSTANCES));
}

// The largest page has 2^32 pixels, a quarter of the memory limit as a bitmap, but four
// times the limit as 8-bit samples, and more than a 32-bit target can address.
#[test]
fn u8_samples_are_bounded_by_the_memory_limit() {
    assert_eq!(u8_samples(1 << 15, 1 << 15), Ok(MEMORY_LIMIT));
    let exceeded = Err(DecodeError::MemoryLimitExceeded);
    assert_eq!(u8_samples(1 << 15, (1 << 15) + 1), exceeded);
    assert_eq!(u8_samples(u16::MAX.into(), u16::MAX.into()), exceeded);
}

// The page decode charges the memory the dictionaries of the globals hold, so a page and
// its globals share one limit.
#[test]
fn pages_pay_for_their_globals() {
    let mut globals_data = segment(1, 0, &[], &DOT_DICTIONARY);
    globals_data.extend(segment(2, 0, &[], &DOT_DICTIONARY));
    let globals = Globals::new(&globals_data).unwrap();
    let dictionary = size_of::<Arc<Bitmap>>() + size_of::<Bitmap>() + size_of::<u32>();
    assert_eq!(globals.memory, 2 * dictionary);

    let data = text_page(0x0010, 0, &[]);
    let page = Page::new_embedded(&data, Some(&globals)).unwrap();
    assert!(page.decode().is_ok());

    let globals = Globals {
        dictionaries: Dictionaries::default(),
        memory: MEMORY_LIMIT,
    };
    let page = Page::new_embedded(&data, Some(&globals)).unwrap();
    assert_eq!(page.decode().err(), Some(DecodeError::MemoryLimitExceeded));
}

#[test]
fn halftone_grids_that_tile_the_region_are_drawn() {
    let results = segment_results(&halftone_page(32, 32));
    assert!(results.iter().all(Result::is_ok));
}

// A one-pattern dictionary codes no gray-scale data, so only the region pays for the
// grid: without the limit, its 2^32 cells are visited one by one.
#[test]
fn halftone_grids_are_bounded_by_the_region_area() {
    let results = segment_results(&halftone_page(u16::MAX.into(), u16::MAX.into()));
    let error = DecodeError::Region(RegionError::TooManyPatternPixels);
    assert_eq!(results[2], Err(error));
}

#[test]
fn halftone_grids_are_bounded_like_bitmaps() {
    let results = segment_results(&halftone_page(1 << 22, 1 << 22));
    let error = DecodeError::Overflow(OverflowError::GridDimension);
    assert_eq!(results[2], Err(error));
}
