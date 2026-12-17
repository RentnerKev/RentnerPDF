//! A decoder for JBIG2 pages embedded in PDF streams (`JBIG2Decode`).
//!
//! JBIG2 (ITU-T T.88, ISO/IEC 14492) codes a bi-level page as a sequence of segments: page
//! information, regions that draw onto the page, and dictionaries of symbols, patterns and
//! Huffman tables that regions refer to. PDF embeds one page per stream, without the file
//! header, and may put shared dictionaries into a separate `JBIG2Globals` stream.
//!
//! [`Globals::new`] decodes the global segments once, [`Page::new_embedded`] parses the
//! segments of a page and [`Page::decode`] composes the page bitmap.
//!
//! Adapted from `hayro-jbig2` 0.5.0 (Apache-2.0 OR MIT, Copyright (c) The Hayro Authors).
//! The port keeps its algorithms, its 1 GiB memory limit and its output and drops what the
//! PDF filter does not use: `no_std` support, the SIMD paths (the scalar code computes the
//! same values), standalone JBIG2 files, the `image` crate integration, cancellation and the
//! strict mode, so damaged data is always decoded leniently. MMR-coded data is decoded with
//! the in-tree [`ccitt`](super::ccitt) decoder.
//!
//! In place of cancellation, the port bounds the work and memory of malformed data with
//! limits of its own, where it deliberately departs from `hayro-jbig2`:
//!
//! - Text regions and the aggregated symbols of dictionaries place at most 32 instances per
//!   byte of their data, and their instances and halftone grids pay for their pixels with
//!   16 times the region area (`work`).
//! - The MQ decoder is exhausted after 2^26 decisions past the end of its data.
//! - Halftone grids pass the bitmap size check.
//! - Exported symbol lists, arithmetic contexts, custom Huffman tables and pattern lists are
//!   charged to the memory budget, and a page decode shares the limit with its globals.
//! - 8-bit page samples stay within the memory limit; the PDF filter falls back to 1-bit
//!   samples above it.
//! - A stream holds at most 65,536 segments, and only immediate generic regions may have
//!   an unknown length, as T.88 7.2.7 requires; other segments with one end the list.
//!
//! The modules:
//!
//! - `segment` and `page_info`: the segment headers and the page information segment.
//! - `decode`: the region and dictionary segments (generic, refinement, text, symbol,
//!   pattern and halftone).
//! - `integer_decoder`, `symbol_id_decoder` and `huffman_table`: the arithmetic-coded
//!   integers and symbol IDs of Annex A over the shared [MQ decoder](super::mq), and the
//!   standard Huffman tables of Annex B.
//! - `bitmap` and `gray_scale`: bi-level bitmaps and their combination, and the gray-scale
//!   images of halftone regions.
//! - `memory` and `work`: the memory budget of a page decode and the work limits of its
//!   text and halftone regions.
//! - `reader`: the byte and bit reader over segment data.

mod bitmap;
mod decode;
mod error;
mod gray_scale;
mod huffman_table;
mod integer_decoder;
mod memory;
mod page_info;
mod reader;
mod segment;
mod symbol_id_decoder;
mod work;

use std::ops::ControlFlow;
use std::sync::Arc;

use crate::interpreter::codec::mq::ArithmeticDecoderContext;
use bitmap::Bitmap;
use decode::pattern::PatternDictionary;
use decode::symbol::{MAX_SYMBOLS, SymbolDictionary};
use decode::{CombinationOperator, RegionSegmentInfo};
use decode::{generic, generic_refinement, halftone, pattern, symbol, text};
use error::{DecodeError, FormatError, OverflowError, Result, SegmentError, bail};
use huffman_table::HuffmanTable;
use memory::MemoryBudget;
use page_info::parse_page_information;
use reader::Reader;
use segment::{Segment, SegmentType, parse_segments_sequential};

/// The maximum number of bytes a page decode may hold at once.
const MEMORY_LIMIT: usize = 1 << 30;

/// The scratch state shared by the segments of one decode.
pub(crate) struct DecodeState {
    pub(crate) contexts: Vec<ArithmeticDecoderContext>,
    pub(crate) budget: MemoryBudget,
}

impl DecodeState {
    fn new() -> Self {
        Self {
            contexts: Vec::new(),
            budget: MemoryBudget::new(MEMORY_LIMIT),
        }
    }
}

/// Decoded global segments shared by embedded pages.
pub(crate) struct Globals {
    dictionaries: Dictionaries,
    /// The bytes the dictionaries hold, which count against the limit of every page decode.
    memory: usize,
}

impl Globals {
    /// Parse and decode embedded global segments.
    pub(crate) fn new(data: &[u8]) -> Result<Self> {
        let mut segments = Vec::new();
        let mut reader = Reader::new(data);
        parse_segments_sequential(&mut reader, &mut segments)?;
        segments.sort_by_key(|seg| seg.header.segment_number);

        let mut dictionaries = Dictionaries::default();
        let mut state = DecodeState::new();

        for seg in &segments {
            decode_dictionary_segment(seg, &mut dictionaries, None, &mut state)?;
            state.budget.end_segment();
        }

        Ok(Self {
            dictionaries,
            memory: state.budget.retained(),
        })
    }
}

/// A JBIG2 page embedded in a PDF stream.
pub(crate) struct Page<'a> {
    segments: Vec<Segment<'a>>,
    globals: Option<&'a Globals>,
    size: PageSize,
}

impl<'a> Page<'a> {
    /// Parse an embedded page, with optional globals.
    pub(crate) fn new_embedded(data: &'a [u8], globals: Option<&'a Globals>) -> Result<Self> {
        let mut segments = Vec::new();
        let mut reader = Reader::new(data);
        parse_segments_sequential(&mut reader, &mut segments)?;

        // Lookups binary-search the segments by number.
        segments.sort_by_key(|seg| seg.header.segment_number);

        let size = PageSize::new(&segments)?;

        Ok(Self {
            segments,
            globals,
            size,
        })
    }

    /// Decode the page.
    pub(crate) fn decode(&self) -> Result<PageBitmap> {
        let bitmap = decode_segments(&self.segments, self.globals, self.size)?;

        Ok(PageBitmap { bitmap })
    }
}

/// Decoded page pixels as rows of `u32` words, first pixel in the MSB, black as 1.
pub(crate) struct PageBitmap {
    bitmap: Bitmap,
}

impl PageBitmap {
    /// The width of the bitmap in pixels.
    pub(crate) fn width(&self) -> u32 {
        self.bitmap.width
    }

    /// The height of the bitmap in pixels.
    pub(crate) fn height(&self) -> u32 {
        self.bitmap.height
    }

    /// The rows of the bitmap. Bits past the width of the bitmap are unspecified.
    pub(crate) fn rows(&self) -> std::slice::ChunksExact<'_, u32> {
        self.bitmap.data.chunks_exact(self.bitmap.stride as usize)
    }

    /// Return the pixels as 8-bit samples, with black as 0 and white as 255, unless they
    /// need more memory than a page decode may hold: eight times the page bitmap.
    pub(crate) fn data_u8(&self) -> Result<Vec<u8>> {
        let width = self.width() as usize;
        let len = u8_samples(self.width(), self.height())?;

        let mut buf = Vec::new();
        buf.try_reserve_exact(len)
            .map_err(|_| DecodeError::MemoryLimitExceeded)?;
        buf.resize(len, 0xFF);

        for (row, out) in self.rows().zip(buf.chunks_exact_mut(width)) {
            for (word, out) in row.iter().zip(out.chunks_mut(32)) {
                if *word == 0 {
                    continue;
                }

                for (byte, out) in word.to_be_bytes().into_iter().zip(out.chunks_mut(8)) {
                    if byte != 0 {
                        out.copy_from_slice(&U8_PIXELS[byte as usize][..out.len()]);
                    }
                }
            }
        }

        Ok(buf)
    }
}

// The number of 8-bit samples of a page, within the memory limit, which is below
// `isize::MAX` on every target.
fn u8_samples(width: u32, height: u32) -> Result<usize> {
    (width as usize)
        .checked_mul(height as usize)
        .filter(|&len| len <= MEMORY_LIMIT)
        .ok_or(DecodeError::MemoryLimitExceeded)
}

// The 8-bit samples of the eight pixels in a byte of a bitmap row.
static U8_PIXELS: [[u8; 8]; 256] = {
    let mut table = [[0xFF; 8]; 256];
    let mut byte = 0;

    while byte < 256 {
        let mut bit = 0;

        while bit < 8 {
            if byte & (0x80 >> bit) != 0 {
                table[byte][bit] = 0x00;
            }

            bit += 1;
        }

        byte += 1;
    }

    table
};

#[derive(Debug, Clone, Copy, Default)]
struct PageSize {
    width: u32,
    height: u32,
    default_pixel: bool,
}

impl PageSize {
    fn new(segments: &[Segment<'_>]) -> Result<Self> {
        let height_from_stripes = segments
            .iter()
            .filter(|seg| seg.header.segment_type == SegmentType::EndOfStripe)
            .filter_map(|seg| u32::from_be_bytes(seg.data.try_into().ok()?).checked_add(1))
            .max();

        let page_info_seg = segments
            .iter()
            .find(|s| s.header.segment_type == SegmentType::PageInformation)
            .ok_or(FormatError::MissingPageInfo)?;

        let mut reader = Reader::new(page_info_seg.data);
        let page_info = parse_page_information(&mut reader)?;

        let height = if page_info.height == 0xFFFF_FFFF {
            height_from_stripes.ok_or(FormatError::UnknownPageHeight)?
        } else {
            page_info.height
        };

        if page_info.width == 0 || height == 0 {
            bail!(FormatError::EmptyPage);
        }

        bitmap::check_size(page_info.width, height)?;

        Ok(Self {
            width: page_info.width,
            height,
            default_pixel: page_info.default_pixel,
        })
    }
}

fn decode_segments(
    segments: &[Segment<'_>],
    globals: Option<&Globals>,
    size: PageSize,
) -> Result<Bitmap> {
    let mut state = DecodeState::new();
    let globals_memory = globals.map_or(0, |globals| globals.memory);
    state.budget.charge(globals_memory)?;
    state.budget.retain(globals_memory);

    let mut page_bitmap = Bitmap::new_with(
        size.width,
        size.height,
        0,
        0,
        size.default_pixel,
        &mut state.budget,
    )?;
    state.budget.retain(page_bitmap.memory_size());
    let mut page_state = PageState::new(size.default_pixel);

    for seg in segments {
        let result = decode_segment(seg, &mut page_bitmap, &mut page_state, globals, &mut state);
        state.budget.end_segment();

        match result {
            Ok(ControlFlow::Continue(())) => {}
            Ok(ControlFlow::Break(())) => break,
            // Nothing refers to immediate regions, so the page doesn't depend on a failed one.
            Err(e)
                if e != DecodeError::MemoryLimitExceeded
                    && seg.header.segment_type.is_immediate_region() =>
            {
                // It might have been decoded directly into the page.
                page_state.page_pristine = false;
            }
            Err(e) => return Err(e),
        }
    }

    Ok(page_bitmap)
}

fn decode_segment(
    seg: &Segment<'_>,
    page_bitmap: &mut Bitmap,
    page_state: &mut PageState,
    globals: Option<&Globals>,
    state: &mut DecodeState,
) -> Result<ControlFlow<()>> {
    let mut reader = Reader::new(seg.data);

    match seg.header.segment_type {
        SegmentType::PageInformation => {}
        SegmentType::ImmediateGenericRegion | SegmentType::ImmediateLosslessGenericRegion => {
            let had_unknown_length = seg.header.data_length.is_none();
            let header = generic::parse(&mut reader, had_unknown_length)?;

            if page_state.can_decode_directly(page_bitmap, &header.region_info, false) {
                generic::decode_into(&header, page_bitmap, state)?;
            } else {
                let region = generic::decode(&header, state)?;
                page_bitmap.combine(
                    &region.bitmap,
                    location(region.bitmap.x_location),
                    location(region.bitmap.y_location),
                    region.combination_operator,
                );
            }
            page_state.page_pristine = false;
        }
        SegmentType::IntermediateGenericRegion => {
            let header = generic::parse(&mut reader, false)?;
            let region = generic::decode(&header, state)?;
            page_state.store_region(seg.header.segment_number, region.bitmap, &mut state.budget);
        }
        SegmentType::PatternDictionary
        | SegmentType::SymbolDictionary
        | SegmentType::Tables
        | SegmentType::Extension => {
            decode_dictionary_segment(seg, &mut page_state.dictionaries, globals, state)?;
        }
        SegmentType::ImmediateTextRegion | SegmentType::ImmediateLosslessTextRegion => {
            let (symbols, referred_tables) = page_state.dictionaries.get_symbols_and_tables(
                &seg.header.referred_to_segments,
                globals,
                &mut state.budget,
            )?;

            let header = text::parse(&mut reader, symbols.len() as u32)?;

            if page_state.can_decode_directly(
                page_bitmap,
                &header.region_info,
                header.flags.default_pixel,
            ) {
                text::decode_into(&header, &symbols, &referred_tables, page_bitmap, state)?;
            } else {
                let region = text::decode(&header, &symbols, &referred_tables, state)?;
                page_bitmap.combine(
                    &region.bitmap,
                    location(region.bitmap.x_location),
                    location(region.bitmap.y_location),
                    region.combination_operator,
                );
            }
            page_state.page_pristine = false;
        }
        SegmentType::IntermediateTextRegion => {
            let (symbols, referred_tables) = page_state.dictionaries.get_symbols_and_tables(
                &seg.header.referred_to_segments,
                globals,
                &mut state.budget,
            )?;

            let header = text::parse(&mut reader, symbols.len() as u32)?;
            let region = text::decode(&header, &symbols, &referred_tables, state)?;
            page_state.store_region(seg.header.segment_number, region.bitmap, &mut state.budget);
        }
        SegmentType::ImmediateHalftoneRegion | SegmentType::ImmediateLosslessHalftoneRegion => {
            let pattern_dict = seg
                .header
                .referred_to_segments
                .first()
                .and_then(|&num| page_state.dictionaries.get_pattern_dictionary(num, globals))
                .ok_or(SegmentError::MissingPatternDictionary)?;

            let header = halftone::parse(&mut reader)?;

            if page_state.can_decode_directly(
                page_bitmap,
                &header.region_info,
                header.flags.initial_pixel_color,
            ) {
                halftone::decode_into(&header, pattern_dict, page_bitmap, state)?;
            } else {
                let region = halftone::decode(&header, pattern_dict, state)?;
                page_bitmap.combine(
                    &region.bitmap,
                    location(region.bitmap.x_location),
                    location(region.bitmap.y_location),
                    region.combination_operator,
                );
            }
            page_state.page_pristine = false;
        }
        SegmentType::IntermediateHalftoneRegion => {
            let pattern_dict = seg
                .header
                .referred_to_segments
                .first()
                .and_then(|&num| page_state.dictionaries.get_pattern_dictionary(num, globals))
                .ok_or(SegmentError::MissingPatternDictionary)?;

            let header = halftone::parse(&mut reader)?;
            let region = halftone::decode(&header, pattern_dict, state)?;
            page_state.store_region(seg.header.segment_number, region.bitmap, &mut state.budget);
        }
        SegmentType::IntermediateGenericRefinementRegion => {
            let referred_segment = page_state.get_refined_region(&seg.header.referred_to_segments);
            let header = generic_refinement::parse(&mut reader)?;

            let page_area;
            let reference = match referred_segment {
                Some(referred_segment) => referred_segment,
                None => {
                    page_area =
                        page_bitmap_area(page_bitmap, &header.region_info, &mut state.budget)?;
                    &page_area
                }
            };
            let region = generic_refinement::decode(&header, reference, state)?;

            page_state.store_region(seg.header.segment_number, region.bitmap, &mut state.budget);
        }
        SegmentType::ImmediateGenericRefinementRegion
        | SegmentType::ImmediateLosslessGenericRefinementRegion => {
            let referred_segment = page_state.get_refined_region(&seg.header.referred_to_segments);
            let header = generic_refinement::parse(&mut reader)?;

            if let Some(referred_segment) = referred_segment
                && page_state.can_decode_directly(page_bitmap, &header.region_info, false)
            {
                generic_refinement::decode_into(&header, referred_segment, page_bitmap, state)?;
            } else {
                let page_area;
                let reference = match referred_segment {
                    Some(referred_segment) => referred_segment,
                    None => {
                        page_area =
                            page_bitmap_area(page_bitmap, &header.region_info, &mut state.budget)?;
                        &page_area
                    }
                };
                let region = generic_refinement::decode(&header, reference, state)?;
                page_bitmap.combine(
                    &region.bitmap,
                    location(region.bitmap.x_location),
                    location(region.bitmap.y_location),
                    region.combination_operator,
                );
            }

            page_state.page_pristine = false;
        }
        SegmentType::EndOfPage | SegmentType::EndOfFile => {
            return Ok(ControlFlow::Break(()));
        }
        _ => {}
    }

    Ok(ControlFlow::Continue(()))
}

fn decode_dictionary_segment(
    seg: &Segment<'_>,
    dictionaries: &mut Dictionaries,
    globals: Option<&Globals>,
    state: &mut DecodeState,
) -> Result<()> {
    let mut reader = Reader::new(seg.data);

    match seg.header.segment_type {
        SegmentType::PatternDictionary => {
            let header = pattern::parse(&mut reader)?;
            let dictionary = pattern::decode(&header, state)?;
            state
                .budget
                .retain(dictionary.patterns.iter().map(Bitmap::memory_size).sum());
            dictionaries.store_pattern_dictionary(seg.header.segment_number, dictionary);
        }
        SegmentType::SymbolDictionary => {
            let (input_symbols, referred_tables) = dictionaries.get_symbols_and_tables(
                &seg.header.referred_to_segments,
                globals,
                &mut state.budget,
            )?;

            let retained_contexts = seg
                .header
                .referred_to_segments
                .iter()
                .rev()
                .find_map(|&num| dictionaries.get_symbol_dictionary(num, globals))
                .and_then(|dict| dict.retained_contexts.as_ref());

            let header = symbol::parse(&mut reader)?;
            let dictionary = symbol::decode(
                &header,
                &input_symbols,
                &referred_tables,
                retained_contexts,
                &mut state.budget,
            )?;
            dictionaries.store_symbol_dictionary(seg.header.segment_number, dictionary);
        }
        SegmentType::Tables => {
            let table = HuffmanTable::read_custom(&mut reader, &mut state.budget)?;
            state.budget.retain(table.memory_size());
            dictionaries.store_huffman_table(seg.header.segment_number, table);
        }
        _ => {}
    }

    Ok(())
}

pub(crate) struct PageState {
    pub(crate) default_pixel: bool,
    pub(crate) page_pristine: bool,
    pub(crate) referred_segments: Vec<(u32, Bitmap)>,
    pub(crate) dictionaries: Dictionaries,
}

impl PageState {
    fn new(default_pixel: bool) -> Self {
        Self {
            default_pixel,
            page_pristine: true,
            referred_segments: Vec::new(),
            dictionaries: Dictionaries::default(),
        }
    }

    // A region that covers the untouched page and combines with it like a replacement can be
    // decoded into the page bitmap without an intermediate bitmap.
    fn can_decode_directly(
        &self,
        page_bitmap: &Bitmap,
        region_info: &RegionSegmentInfo,
        region_default_pixel: bool,
    ) -> bool {
        if !self.page_pristine {
            return false;
        }

        let covers_page = region_info.x_location == 0
            && region_info.y_location == 0
            && region_info.width == page_bitmap.width
            && region_info.height == page_bitmap.height;

        if !covers_page {
            return false;
        }

        let page_default_is_zero = !self.default_pixel;

        if region_default_pixel == page_default_is_zero {
            return false;
        }

        let op = region_info.combination_operator;
        match op {
            CombinationOperator::Replace => true,
            CombinationOperator::Or | CombinationOperator::Xor => page_default_is_zero,
            CombinationOperator::And | CombinationOperator::Xnor => !page_default_is_zero,
        }
    }

    fn store_region(&mut self, segment_number: u32, region: Bitmap, budget: &mut MemoryBudget) {
        budget.retain(region.memory_size());
        self.referred_segments.push((segment_number, region));
    }

    fn get_referred_segment(&self, segment_number: u32) -> Option<&Bitmap> {
        self.referred_segments
            .binary_search_by_key(&segment_number, |(num, _)| *num)
            .ok()
            .map(|idx| &self.referred_segments[idx].1)
    }

    fn get_refined_region(&self, referred_segments: &[u32]) -> Option<&Bitmap> {
        let &num = referred_segments.first()?;

        self.get_referred_segment(num)
    }
}

/// The dictionaries of a page or of the globals, by segment number.
#[derive(Default)]
pub(crate) struct Dictionaries {
    pattern_dictionaries: Vec<(u32, PatternDictionary)>,
    symbol_dictionaries: Vec<(u32, SymbolDictionary)>,
    huffman_tables: Vec<(u32, HuffmanTable)>,
}

impl Dictionaries {
    fn store_pattern_dictionary(&mut self, segment_number: u32, dictionary: PatternDictionary) {
        self.pattern_dictionaries.push((segment_number, dictionary));
    }

    fn store_symbol_dictionary(&mut self, segment_number: u32, dictionary: SymbolDictionary) {
        self.symbol_dictionaries.push((segment_number, dictionary));
    }

    fn store_huffman_table(&mut self, segment_number: u32, table: HuffmanTable) {
        self.huffman_tables.push((segment_number, table));
    }

    fn get_pattern_dictionary<'a>(
        &'a self,
        segment_number: u32,
        globals: Option<&'a Globals>,
    ) -> Option<&'a PatternDictionary> {
        find(&self.pattern_dictionaries, segment_number)
            .or_else(|| find(&globals?.dictionaries.pattern_dictionaries, segment_number))
    }

    fn get_symbol_dictionary<'a>(
        &'a self,
        segment_number: u32,
        globals: Option<&'a Globals>,
    ) -> Option<&'a SymbolDictionary> {
        find(&self.symbol_dictionaries, segment_number)
            .or_else(|| find(&globals?.dictionaries.symbol_dictionaries, segment_number))
    }

    fn get_huffman_table<'a>(
        &'a self,
        segment_number: u32,
        globals: Option<&'a Globals>,
    ) -> Option<&'a HuffmanTable> {
        find(&self.huffman_tables, segment_number)
            .or_else(|| find(&globals?.dictionaries.huffman_tables, segment_number))
    }

    // The symbols of the referred symbol dictionaries and the referred Huffman tables, in
    // reference order; other references are ignored. A segment may refer to a dictionary
    // more than once, which repeats its symbols up to `MAX_SYMBOLS`; the tables share
    // their nodes.
    fn get_symbols_and_tables<'a>(
        &'a self,
        referred_segments: &[u32],
        globals: Option<&'a Globals>,
        budget: &mut MemoryBudget,
    ) -> Result<(Vec<&'a Arc<Bitmap>>, Vec<HuffmanTable>)> {
        let mut symbols = Vec::new();
        let mut tables = Vec::new();

        for &num in referred_segments {
            if let Some(dictionary) = self.get_symbol_dictionary(num, globals) {
                let exported = &dictionary.exported_symbols;
                if symbols.len() + exported.len() > MAX_SYMBOLS as usize {
                    bail!(OverflowError::SymbolCount);
                }

                budget.charge_array::<&Arc<Bitmap>>(exported.len())?;
                symbols.extend(exported.iter());
            } else if let Some(table) = self.get_huffman_table(num, globals) {
                budget.charge_array::<HuffmanTable>(1)?;
                tables.push(table.clone());
            }
        }

        Ok((symbols, tables))
    }
}

fn find<T>(entries: &[(u32, T)], segment_number: u32) -> Option<&T> {
    entries
        .binary_search_by_key(&segment_number, |(num, _)| *num)
        .ok()
        .map(|idx| &entries[idx].1)
}

// The page coordinate of a region location; locations past `i32::MAX` lie off every page.
fn location(value: u32) -> i32 {
    i32::try_from(value).unwrap_or(i32::MAX)
}

// A copy of the page area that a refinement region without a referred region refines.
fn page_bitmap_area(
    page: &Bitmap,
    region_info: &RegionSegmentInfo,
    budget: &mut MemoryBudget,
) -> Result<Bitmap> {
    let mut area = Bitmap::new_with(
        region_info.width,
        region_info.height,
        region_info.x_location,
        region_info.y_location,
        false,
        budget,
    )?;
    area.combine(
        page,
        -location(region_info.x_location),
        -location(region_info.y_location),
        CombinationOperator::Replace,
    );

    Ok(area)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::panic, clippy::unwrap_used)]
mod reference_tests;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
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
    pub(super) fn segment(
        number: u8,
        segment_type: u8,
        referred_to: &[u8],
        data: &[u8],
    ) -> Vec<u8> {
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
}
