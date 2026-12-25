use super::*;
use crate::interpreter::codec::jbig2::decode::{
    CombinationOperator, RefinementTemplate, RegionSegmentInfo,
};
use crate::interpreter::codec::jbig2::error::DecodeError;
use crate::interpreter::codec::jbig2::huffman_table::TableLine;

const TOO_MANY_INSTANCES: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstances);
const TOO_MANY_PIXELS: DecodeError = DecodeError::Symbol(SymbolError::TooManyInstancePixels);

// Bits written first bit first, as the reader reads them, coded with the standard tables
// of T.88 Annex B and the symbol code table of `region`.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    len: usize,
}

impl Bits {
    fn push(mut self, code: &str) -> Self {
        for bit in code.chars().filter(|c| !c.is_whitespace()) {
            if self.len.is_multiple_of(8) {
                self.bytes.push(0);
            }

            if bit == '1' {
                *self.bytes.last_mut().unwrap() |= 0x80 >> (self.len % 8);
            }

            self.len += 1;
        }

        self
    }

    fn align(mut self) -> Self {
        self.len = self.len.next_multiple_of(8);
        self
    }

    // The initial strip T and the delta T of the only strip, both 1 (`0` in table B.11),
    // so that the strip lies at T = 0.
    fn strip(self) -> Self {
        self.push("0").push("0")
    }

    // The first instance of the strip at S = 0 (`00` and 7 bits in table B.6).
    fn first_instance(self) -> Self {
        self.push("00 0000000").push("0")
    }

    // The next instance at the S where the previous one ended (`000` in table B.8).
    fn next_instance(self) -> Self {
        self.push("00 0").push("0")
    }

    // A refinement of the symbol into a bitmap two pixels wider and higher (`111` and `0`
    // in table B.14) without refinement data (`00000` in table B.1).
    fn refinement(self) -> Self {
        self.push("1")
            .push("111")
            .push("111")
            .push("0")
            .push("0")
            .push("0 0000")
            .align()
    }

    // A strip of `count` instances at the origin of the region.
    fn dots(count: u32) -> Vec<u8> {
        let mut bits = Self::default().strip().first_instance();

        for _ in 1..count {
            bits = bits.next_instance();
        }

        bits.bytes
    }
}

// A Huffman-coded `width` × `height` region with strips of one row and the standard tables,
// whose only symbol has the code `0`.
fn region(
    width: u32,
    height: u32,
    refine: bool,
    instances: u32,
    data: &[u8],
) -> TextRegionHeader<'_> {
    TextRegionHeader {
        region_info: RegionSegmentInfo {
            width,
            height,
            x_location: 0,
            y_location: 0,
            combination_operator: CombinationOperator::Or,
        },
        flags: TextRegionFlags {
            use_huffman: true,
            use_refinement: refine,
            log_strip_size: 0,
            reference_corner: ReferenceCorner::TopLeft,
            transposed: false,
            combination_operator: CombinationOperator::Or,
            default_pixel: false,
            delta_s_offset: 0,
            refinement_template: RefinementTemplate::Template1,
        },
        huffman_flags: Some(TextRegionHuffmanFlags {
            first_s_table: 0,
            delta_s_table: 0,
            delta_t_table: 0,
            refinement_width_table: 0,
            refinement_height_table: 0,
            refinement_x_table: 0,
            refinement_y_table: 0,
            refinement_size_table: 0,
        }),
        refinement_at_pixels: Vec::new(),
        num_instances: instances,
        symbol_id_table: Some(HuffmanTable::build(&[TableLine::new(0, 1, 0)]).unwrap()),
        data,
    }
}

// Decodes a region with a black 1 × 1 symbol.
fn decode_region(header: &TextRegionHeader<'_>) -> Result<Bitmap> {
    let mut state = DecodeState {
        contexts: Vec::new(),
        budget: MemoryBudget::new(usize::MAX),
    };
    let mut dot = Bitmap::new(1, 1, &mut state.budget)?;
    dot.set_pixel(0, 0, 1);
    let dot = Arc::new(dot);

    decode(header, &[&dot], &[], &mut state).map(|region| region.bitmap)
}

#[test]
fn instances_are_paid_by_the_coded_data() {
    // Two bytes pay for 64 instances: these are decoded until the data runs out, while 65
    // are rejected before the first one.
    let data = [0; 2];
    let paid = decode_region(&region(32, 32, false, 64, &data)).err();
    assert!(paid.is_some_and(|e| e != TOO_MANY_INSTANCES));
    let unpaid = decode_region(&region(32, 32, false, 65, &data)).err();
    assert_eq!(unpaid, Some(TOO_MANY_INSTANCES));
}

#[test]
fn instances_may_cover_their_region_sixteen_times() {
    let data = Bits::dots(16);
    let region_bitmap = decode_region(&region(1, 1, false, 16, &data)).unwrap();
    assert_eq!(region_bitmap.get_pixel(0, 0), 1);

    let data = Bits::dots(17);
    let error = decode_region(&region(1, 1, false, 17, &data)).err();
    assert_eq!(error, Some(TOO_MANY_PIXELS));
}

#[test]
fn refined_bitmaps_count_against_the_region() {
    // Every refinement decodes 3 × 3 pixels, and the first instance draws one of them into
    // a 1 × 1 region: 10 of the 16 pixels the region pays for. The second refinement needs
    // 9 more, which only a larger region pays for.
    let data = Bits::default()
        .strip()
        .first_instance()
        .refinement()
        .next_instance()
        .refinement()
        .bytes;
    assert!(decode_region(&region(1, 1, true, 1, &data)).is_ok());
    let error = decode_region(&region(1, 1, true, 2, &data)).err();
    assert_eq!(error, Some(TOO_MANY_PIXELS));
    assert!(decode_region(&region(2, 2, true, 2, &data)).is_ok());
}
