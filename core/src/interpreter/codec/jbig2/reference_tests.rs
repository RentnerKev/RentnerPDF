//! Pages that this decoder and `hayro-jbig2` 0.5.0, the decoder it was adapted from, must
//! decode to the same pixels.
//!
//! The MQ decoder reads any bytes as some bitmap, so reproducible noise reaches every
//! template and coding option. Symbol dictionaries need valid counts; the tests code them
//! with an encoder and also compare the symbols with the bitmaps they coded.

use super::tests::{PAGE_INFORMATION, TOO_MANY_PIXELS, segment, segment_results};
use super::{Globals, Page};
use crate::interpreter::codec::mq::ArithmeticDecoderContext;
use crate::interpreter::codec::mq::encoder::ArithmeticEncoder;

/// The position of a context pixel relative to the coded one.
type Offset = (i32, i32);

const SYMBOL_DICTIONARY: u8 = 0;
const INTERMEDIATE_TEXT: u8 = 4;
const TEXT: u8 = 6;
const PATTERN_DICTIONARY: u8 = 16;
const INTERMEDIATE_HALFTONE: u8 = 20;
const HALFTONE: u8 = 22;
const INTERMEDIATE_GENERIC: u8 = 36;
const GENERIC: u8 = 38;
const INTERMEDIATE_REFINEMENT: u8 = 40;
const REFINEMENT: u8 = 42;
const PAGE: u8 = 48;
const END_OF_PAGE: u8 = 49;
const END_OF_STRIPE: u8 = 50;
const TABLES: u8 = 53;

/// The nominal adaptive pixels of the generic templates and of refinement template 0.
const NOMINAL_AT: [&[i8]; 4] = [
    &[3, -1, -3, -1, 2, -2, -2, -2],
    &[3, -1],
    &[2, -1],
    &[2, -1],
];
const NOMINAL_REFINEMENT_AT: [i8; 4] = [-1, -1, -1, -1];

/// Reproducible pseudo-random bytes (xorshift).
struct Noise(u64);

impl Noise {
    fn new(seed: u64) -> Self {
        Self((seed + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn byte(&mut self) -> u8 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as u8
    }

    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.byte()).collect()
    }

    fn bitmap(&mut self, width: usize, height: usize) -> Pixels {
        Pixels {
            width,
            height,
            black: (0..width * height).map(|_| self.byte() < 0x60).collect(),
        }
    }
}

fn page_information(width: u32, height: u32, flags: u8) -> Vec<u8> {
    let mut data = PAGE_INFORMATION;
    data[..4].copy_from_slice(&width.to_be_bytes());
    data[4..8].copy_from_slice(&height.to_be_bytes());
    data[16] = flags;
    segment(0, PAGE, &[], &data)
}

/// The region segment information: its size, location and combination operator.
fn region(width: u32, height: u32, x: u32, y: u32, operator: u8) -> Vec<u8> {
    let mut data: Vec<u8> = [width, height, x, y]
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect();
    data.push(operator);
    data
}

fn signed(values: &[i8]) -> impl Iterator<Item = u8> {
    values.iter().map(|value| *value as u8)
}

/// The page as rows of booleans, or `None` if it has no bitmap.
fn decode(data: &[u8], globals: Option<&[u8]>) -> Option<Vec<Vec<bool>>> {
    let globals = match globals {
        Some(globals) => Some(Globals::new(globals).ok()?),
        None => None,
    };
    let page = Page::new_embedded(data, globals.as_ref()).ok()?;
    let bitmap = page.decode().ok()?;
    Some(unpack(bitmap.rows(), bitmap.width()))
}

fn unpack<'a>(rows: impl Iterator<Item = &'a [u32]>, width: u32) -> Vec<Vec<bool>> {
    rows.map(|row| {
        (0..width as usize)
            .map(|x| row[x / 32] >> (31 - x % 32) & 1 != 0)
            .collect()
    })
    .collect()
}

fn decode_upstream(data: &[u8], globals: Option<&[u8]>) -> Option<Vec<Vec<bool>>> {
    let settings = hayro_jbig2::DecodeSettings::default();
    let globals = match globals {
        Some(globals) => Some(hayro_jbig2::Globals::new(globals, &settings).ok()?),
        None => None,
    };
    let page = hayro_jbig2::Page::new_embedded(data, globals.as_ref(), &settings).ok()?;
    let bitmap = page.decode().ok()?;
    Some(unpack(bitmap.rows(), bitmap.width()))
}

/// Compare both decoders and return the page they agree on.
#[track_caller]
fn assert_same(data: &[u8], what: &str) -> Option<Vec<Vec<bool>>> {
    let page = decode(data, None);
    assert!(page == decode_upstream(data, None), "{what}");
    page
}

/// Like [`assert_same`], for pages that must not be blank.
#[track_caller]
fn assert_drawn(data: &[u8], what: &str) -> Vec<Vec<bool>> {
    let page = assert_same(data, what).unwrap_or_else(|| panic!("no page: {what}"));
    let first = page[0][0];
    assert!(
        page.iter().flatten().any(|pixel| *pixel != first),
        "a blank page: {what}"
    );
    page
}

fn generic_region(
    (width, height): (u32, u32),
    operator: u8,
    flags: u8,
    at: &[i8],
    coded: &[u8],
) -> Vec<u8> {
    let mut data = region(width, height, 0, 0, operator);
    data.push(flags);
    data.extend(signed(at));
    data.extend_from_slice(coded);
    data
}

#[test]
fn generic_regions_of_every_template_match() {
    let other_at: [&[i8]; 4] = [
        &[-4, -3, 5, -1, -6, 0, 12, -7],
        &[-9, -2],
        &[-3, 0],
        &[7, -4],
    ];
    for width in [1, 8, 31, 32, 33, 70] {
        for template in 0..4 {
            for at in [NOMINAL_AT[template], other_at[template]] {
                for typical in [0, 0x08] {
                    let what = format!("{width} px, template {template}, {at:?}, {typical}");
                    let coded = Noise::new(u64::from(width)).bytes(400);
                    let flags = (template as u8) << 1 | typical;
                    let mut page = page_information(width, 40, 0);
                    let data = generic_region((width, 40), 0, flags, at, &coded);
                    page.extend(segment(1, GENERIC, &[], &data));
                    assert_drawn(&page, &what);
                }
            }
        }
    }
}

#[test]
fn generic_regions_with_the_extended_template_match() {
    let nominal: [i8; 24] = [
        -2, 0, 0, -2, -2, -1, -1, -2, 1, -2, 2, -1, -3, 0, -4, 0, 2, -2, 3, -1, -2, -2, -3, -1,
    ];
    let mut moved = nominal;
    moved[0] = -7;
    moved[21] = -5;
    for at in [nominal, moved] {
        for typical in [0, 0x08] {
            let coded = Noise::new(5).bytes(400);
            let mut page = page_information(45, 40, 0);
            let data = generic_region((45, 40), 0, 0x10 | typical, &at, &coded);
            page.extend(segment(1, GENERIC, &[], &data));
            assert_drawn(&page, &format!("{at:?}, {typical}"));
        }
    }
}

// Noise decodes as MMR codes until the first invalid one; the rows before it stay.
#[test]
fn generic_regions_in_mmr_match() {
    let mut drawn = 0;
    for seed in 0..60 {
        let mut page = page_information(50, 30, 0);
        let data = generic_region((50, 30), 0, 0x01, &[], &Noise::new(seed).bytes(120));
        page.extend(segment(1, GENERIC, &[], &data));
        let page = assert_same(&page, &format!("seed {seed}")).unwrap();
        drawn += usize::from(page.iter().flatten().any(|pixel| *pixel));
    }
    assert!(drawn > 30, "{drawn}");
}

// Regions at every alignment, partly off the page, over a white and over a black page.
#[test]
fn regions_combine_with_the_page_like_upstream() {
    for page_flags in [0, 0x04] {
        for operator in 0..5 {
            for (x, y) in [(0, 0), (3, 2), (32, 0), (45, 20), (200, 200)] {
                let mut noise = Noise::new(u64::from(operator));
                let mut page = page_information(64, 40, page_flags);
                let full = generic_region((64, 40), operator, 0, NOMINAL_AT[0], &noise.bytes(300));
                page.extend(segment(1, GENERIC, &[], &full));
                let mut part = region(37, 25, x, y, operator);
                part.push(0x02);
                part.extend(signed(NOMINAL_AT[1]));
                part.extend(noise.bytes(200));
                page.extend(segment(2, GENERIC + 1, &[], &part));
                let what = format!("page {page_flags}, {operator} at {x}, {y}");
                // White AND anything stays white, and black OR anything stays black.
                if (page_flags, operator) == (0, 1) || (page_flags, operator) == (4, 0) {
                    assert_same(&page, &what);
                } else {
                    assert_drawn(&page, &what);
                }
            }
        }
    }
}

#[test]
fn stripes_and_end_markers_give_unknown_heights() {
    let mut noise = Noise::new(3);
    // Noise without the end marker of arithmetic-coded data.
    let mut coded = noise.bytes(150);
    coded.iter_mut().for_each(|byte| *byte &= 0x7F);
    coded.extend_from_slice(&[0xFF, 0xAC]);
    coded.extend_from_slice(&20_u32.to_be_bytes());

    for (flags, at) in [(0, NOMINAL_AT[0]), (0x04, NOMINAL_AT[2])] {
        let mut page = page_information(40, u32::MAX, 0);
        let mut unknown = segment(
            1,
            GENERIC,
            &[],
            &generic_region((40, 64), 0, flags, at, &coded),
        );
        unknown[7..11].copy_from_slice(&u32::MAX.to_be_bytes());
        page.extend(unknown);
        page.extend(segment(2, END_OF_STRIPE, &[], &29_u32.to_be_bytes()));
        page.extend(segment(3, END_OF_PAGE, &[], &[]));
        // Nothing after the end of the page is drawn.
        let late = generic_region((40, 30), 0, 0, NOMINAL_AT[0], &noise.bytes(99));
        page.extend(segment(4, GENERIC, &[], &late));

        let rows = assert_drawn(&page, "an unknown length");
        assert_eq!(rows.len(), 30);
        assert!(rows[20..].iter().flatten().all(|pixel| !pixel));
    }

    // A region with more rows than it declares is skipped.
    let mut page = page_information(40, 30, 0);
    let mut unknown = segment(
        1,
        GENERIC,
        &[],
        &generic_region((40, 19), 0, 0, NOMINAL_AT[0], &coded),
    );
    unknown[7..11].copy_from_slice(&u32::MAX.to_be_bytes());
    page.extend(unknown);
    let rows = assert_same(&page, "too many rows").unwrap();
    assert!(rows.iter().flatten().all(|pixel| !pixel));
}

#[test]
fn refinements_of_regions_and_of_the_page_match() {
    for template in [0, 1] {
        for at in [NOMINAL_REFINEMENT_AT, [-3, -2, 4, 5]] {
            for typical in [0, 0x02] {
                for referred in [&[1][..], &[]] {
                    for last in [REFINEMENT, INTERMEDIATE_REFINEMENT] {
                        let mut noise = Noise::new(u64::from(template) + 40);
                        let mut page = page_information(50, 40, 0);
                        let kind = if referred.is_empty() {
                            GENERIC
                        } else {
                            INTERMEDIATE_GENERIC
                        };
                        let reference = generic_region(
                            (50, 40),
                            0,
                            0x08,
                            NOMINAL_AT[0],
                            &[&[0x10; 40][..], &noise.bytes(100)].concat(),
                        );
                        page.extend(segment(1, kind, &[], &reference));

                        let refinement = |noise: &mut Noise| {
                            let mut data = region(50, 40, 0, 0, 0);
                            data.push(template | typical);
                            if template == 0 {
                                data.extend(signed(&at));
                            }
                            data.extend(noise.bytes(300));
                            data
                        };
                        page.extend(segment(2, last, referred, &refinement(&mut noise)));
                        page.extend(segment(3, REFINEMENT, &[2], &refinement(&mut noise)));
                        let what = format!("{template}, {at:?}, {typical}, {referred:?}, {last}");
                        assert_drawn(&page, &what);
                    }
                }
            }
        }
    }
}

#[test]
fn refinements_larger_than_their_reference_are_skipped() {
    let mut page = page_information(50, 40, 0);
    let coded = Noise::new(1).bytes(90);
    let reference = generic_region((20, 20), 0, 0, NOMINAL_AT[0], &coded);
    page.extend(segment(1, INTERMEDIATE_GENERIC, &[], &reference));
    let mut refinement = region(50, 40, 0, 0, 0);
    refinement.push(1);
    refinement.extend_from_slice(&coded);
    page.extend(segment(2, REFINEMENT, &[1], &refinement));
    let rows = assert_same(&page, "a small reference").unwrap();
    assert!(rows.iter().flatten().all(|pixel| !pixel));
}

/// A bitmap to code.
#[derive(Clone, PartialEq, Debug)]
struct Pixels {
    width: usize,
    height: usize,
    black: Vec<bool>,
}

impl Pixels {
    fn get(&self, x: i32, y: i32) -> bool {
        let inside = (0..self.width as i32).contains(&x) && (0..self.height as i32).contains(&y);
        inside && self.black[y as usize * self.width + x as usize]
    }

    fn set(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            self.black[y * self.width + x] = true;
        }
    }

    fn draw(&mut self, other: &Self, left: usize, top: usize) {
        for y in 0..other.height {
            for x in 0..other.width {
                if other.get(x as i32, y as i32) {
                    self.set(left + x, top + y);
                }
            }
        }
    }

    fn blank(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            black: vec![false; width * height],
        }
    }

    fn rows(&self) -> Vec<Vec<bool>> {
        self.black
            .chunks(self.width)
            .map(<[bool]>::to_vec)
            .collect()
    }
}

/// Codes the integers of T.88 Annex A.
struct IntegerEncoder(Vec<ArithmeticDecoderContext>);

impl IntegerEncoder {
    fn new() -> Self {
        Self(vec![ArithmeticDecoderContext::default(); 512])
    }

    /// Code `value`, or the out-of-band value for `None`.
    fn encode(&mut self, encoder: &mut ArithmeticEncoder, value: Option<i32>) {
        let magnitude = value.unwrap_or(0).unsigned_abs();
        let mut bits = vec![value.is_none_or(|value| value < 0)];
        let (prefix, length, start) = match magnitude {
            0..=3 => (0, 2, 0),
            4..=19 => (1, 4, 4),
            20..=83 => (2, 6, 20),
            84..=339 => (3, 8, 84),
            _ => (4, 12, 340),
        };
        bits.extend((0..prefix).map(|_| true));
        bits.push(false);
        bits.extend(
            (0..length)
                .rev()
                .map(|bit| (magnitude - start) >> bit & 1 != 0),
        );

        let mut previous = 1_usize;
        for bit in bits {
            encoder.encode(&mut self.0[previous & 0x1FF], bit);
            previous = if previous < 256 {
                previous << 1 | usize::from(bit)
            } else {
                (previous << 1 | usize::from(bit)) & 511 | 256
            };
        }
    }
}

/// Codes a dictionary with the encoder of everything in it.
struct DictionaryEncoder {
    encoder: ArithmeticEncoder,
    height: IntegerEncoder,
    width: IntegerEncoder,
    export: IntegerEncoder,
    instances: IntegerEncoder,
    // The contexts of text regions, for symbols that refine or aggregate others.
    strip: IntegerEncoder,
    first_s: IntegerEncoder,
    delta_s: IntegerEncoder,
    refined: IntegerEncoder,
    refinement: [IntegerEncoder; 4],
    symbol_id: Vec<ArithmeticDecoderContext>,
    generic: Vec<ArithmeticDecoderContext>,
    refinement_pixels: Vec<ArithmeticDecoderContext>,
}

impl DictionaryEncoder {
    fn new() -> Self {
        Self {
            encoder: ArithmeticEncoder::new(),
            height: IntegerEncoder::new(),
            width: IntegerEncoder::new(),
            export: IntegerEncoder::new(),
            instances: IntegerEncoder::new(),
            strip: IntegerEncoder::new(),
            first_s: IntegerEncoder::new(),
            delta_s: IntegerEncoder::new(),
            refined: IntegerEncoder::new(),
            refinement: std::array::from_fn(|_| IntegerEncoder::new()),
            symbol_id: vec![ArithmeticDecoderContext::default(); 256],
            generic: vec![ArithmeticDecoderContext::default(); 1 << 16],
            refinement_pixels: vec![ArithmeticDecoderContext::default(); 1 << 13],
        }
    }

    /// Code a bitmap with a generic template. The contexts only need to tell the same
    /// pixels apart as the decoder does, not to number them alike.
    fn bitmap(&mut self, bitmap: &Pixels, template: usize, at: &[i8]) {
        let fixed: &[(i32, i32, i32)] = match template {
            0 => &[(-4, -1, 0), (-2, 2, -1), (-1, 1, -2)],
            1 => &[(-3, -1, 0), (-2, 2, -1), (-1, 2, -2)],
            2 => &[(-2, -1, 0), (-2, 1, -1), (-1, 1, -2)],
            _ => &[(-4, -1, 0), (-3, 1, -1)],
        };
        for y in 0..bitmap.height as i32 {
            for x in 0..bitmap.width as i32 {
                let neighbours = fixed
                    .iter()
                    .flat_map(|&(from, to, dy)| (from..=to).map(move |dx| (dx, dy)))
                    .chain(at.chunks(2).map(|at| (at[0].into(), at[1].into())));
                let context = neighbours.fold(0, |context, (dx, dy)| {
                    context << 1 | usize::from(bitmap.get(x + dx, y + dy))
                });
                self.encoder
                    .encode(&mut self.generic[context], bitmap.get(x, y));
            }
        }
    }

    /// Code a bitmap as the refinement of `reference`, which lies at `(dx, dy)`.
    fn refine(&mut self, bitmap: &Pixels, reference: &Pixels, (dx, dy): (i32, i32), template: u8) {
        let (coded, referred): (&[Offset], &[Offset]) = if template == 0 {
            (
                &[(-1, 0), (0, -1), (1, -1), (-1, -1)],
                &[
                    (0, -1),
                    (1, -1),
                    (-1, 0),
                    (0, 0),
                    (1, 0),
                    (-1, 1),
                    (0, 1),
                    (1, 1),
                    (-1, -1),
                ],
            )
        } else {
            (
                &[(-1, 0), (-1, -1), (0, -1), (1, -1)],
                &[(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1), (1, 1)],
            )
        };
        for y in 0..bitmap.height as i32 {
            for x in 0..bitmap.width as i32 {
                let own = coded.iter().map(|(ox, oy)| bitmap.get(x + ox, y + oy));
                let others = referred
                    .iter()
                    .map(|(ox, oy)| reference.get(x - dx + ox, y - dy + oy));
                let context = own
                    .chain(others)
                    .fold(0, |context, pixel| context << 1 | usize::from(pixel));
                self.encoder
                    .encode(&mut self.refinement_pixels[context], bitmap.get(x, y));
            }
        }
    }

    fn id(&mut self, id: usize, length: u32) {
        let mut previous = 1;
        for bit in (0..length).rev() {
            let bit = id >> bit & 1 != 0;
            self.encoder.encode(&mut self.symbol_id[previous], bit);
            previous = previous << 1 | usize::from(bit);
        }
    }
}

/// The flags, adaptive pixels and counts of an arithmetic-coded dictionary and its data.
fn dictionary(flags: u16, at: &[i8], exported: usize, new: usize, coded: &[u8]) -> Vec<u8> {
    let mut data = flags.to_be_bytes().to_vec();
    data.extend(signed(at));
    data.extend_from_slice(&(exported as u32).to_be_bytes());
    data.extend_from_slice(&(new as u32).to_be_bytes());
    data.extend_from_slice(coded);
    data
}

/// Code `symbols`, which are in the order of their heights, and the export of all of them
/// after `input` symbols that other dictionaries own.
fn encode_symbols(
    coder: &mut DictionaryEncoder,
    symbols: &[Pixels],
    input: i32,
    mut code: impl FnMut(&mut DictionaryEncoder, usize, &Pixels),
) {
    let mut height = 0;
    let mut index = 0;
    for class in symbols.chunk_by(|a, b| a.height == b.height) {
        coder
            .height
            .encode(&mut coder.encoder, Some((class[0].height - height) as i32));
        height = class[0].height;
        let mut width = 0;
        for symbol in class {
            let delta = symbol.width as i32 - width;
            coder.width.encode(&mut coder.encoder, Some(delta));
            width = symbol.width as i32;
            code(coder, index, symbol);
            index += 1;
        }
        coder.width.encode(&mut coder.encoder, None);
    }
    coder.export.encode(&mut coder.encoder, Some(input));
    coder
        .export
        .encode(&mut coder.encoder, Some(symbols.len() as i32));
}

/// The page and text region that place every symbol of segment `dictionary` in a row, and
/// the page they give. The region is arithmetic-coded with strips of one pixel.
fn text_of_all(symbols: &[Pixels], first: usize, dictionaries: &[u8]) -> (Vec<u8>, Pixels) {
    let width = symbols.iter().map(|symbol| symbol.width + 1).sum();
    let mut expected = Pixels::blank(width, 20);
    let total = first + symbols.len();
    let length = usize::BITS - (total - 1).leading_zeros();

    let mut coder = DictionaryEncoder::new();
    coder.strip.encode(&mut coder.encoder, Some(0));
    coder.strip.encode(&mut coder.encoder, Some(2));
    let mut x = 0;
    for (index, symbol) in symbols.iter().enumerate() {
        if index == 0 {
            coder.first_s.encode(&mut coder.encoder, Some(0));
        } else {
            // The distance from the last pixel of the symbol before.
            coder.delta_s.encode(&mut coder.encoder, Some(2));
        }
        coder.id(first + index, length);
        expected.draw(symbol, x, 2);
        x += symbol.width + 1;
    }
    coder.delta_s.encode(&mut coder.encoder, None);

    let mut data = region(width as u32, 20, 0, 0, 0);
    data.extend_from_slice(&0x0010_u16.to_be_bytes());
    data.extend_from_slice(&(symbols.len() as u32).to_be_bytes());
    data.extend(coder.encoder.finish());
    (segment(9, TEXT, dictionaries, &data), expected)
}

fn glyphs(seed: u64) -> Vec<Pixels> {
    let mut noise = Noise::new(seed);
    [(3, 4), (7, 4), (12, 9), (33, 9), (8, 14)]
        .into_iter()
        .map(|(width, height)| noise.bitmap(width, height))
        .collect()
}

#[test]
fn symbols_are_drawn_as_they_were_coded() {
    for template in 0..4_usize {
        let moved: [&[i8]; 4] = [
            &[-5, 0, 4, -2, 6, -1, -6, -3],
            &[4, -1],
            &[-3, 0],
            &[-5, -2],
        ];
        for at in [NOMINAL_AT[template], moved[template]] {
            let symbols = glyphs(template as u64);
            let mut coder = DictionaryEncoder::new();
            encode_symbols(&mut coder, &symbols, 0, |coder, _, symbol| {
                coder.bitmap(symbol, template, at);
            });
            let flags = (template as u16) << 10;
            let count = symbols.len();
            let data = dictionary(flags, at, count, count, &coder.encoder.finish());

            let (text, expected) = text_of_all(&symbols, 0, &[1]);
            let mut page = page_information(expected.width as u32, 20, 0);
            page.extend(segment(1, SYMBOL_DICTIONARY, &[], &data));
            page.extend(text);
            let what = format!("template {template}, {at:?}");
            assert_eq!(assert_drawn(&page, &what), expected.rows(), "{what}");
        }
    }
}

// The second dictionary goes on with the contexts of the first and exports only its own
// symbols. With other templates it is invalid.
#[test]
fn dictionaries_go_on_with_retained_contexts() {
    let (first, second) = (glyphs(20), glyphs(21));
    let at = NOMINAL_AT[1];
    let mut coder = DictionaryEncoder::new();
    encode_symbols(&mut coder, &first, 0, |coder, _, symbol| {
        coder.bitmap(symbol, 1, at);
    });
    let coded = coder.encoder.finish();
    let retained = dictionary(1 << 10 | 0x0200, at, 5, 5, &coded);

    let mut next = DictionaryEncoder::new();
    next.generic = coder.generic;
    encode_symbols(&mut next, &second, 5, |coder, _, symbol| {
        coder.bitmap(symbol, 1, at);
    });
    let coded = next.encoder.finish();

    let (text, expected) = text_of_all(&second, 0, &[2]);
    for (template, valid) in [(1, true), (2, false)] {
        let data = dictionary(template << 10 | 0x0100, at, 5, 5, &coded);
        let mut globals = segment(1, SYMBOL_DICTIONARY, &[], &retained);
        globals.extend(segment(2, SYMBOL_DICTIONARY, &[1], &data));
        let mut page = page_information(expected.width as u32, 20, 0);
        page.extend_from_slice(&text);

        let decoded = decode(&page, Some(&globals));
        assert!(decoded == decode_upstream(&page, Some(&globals)));
        assert_eq!(decoded, valid.then(|| expected.rows()));
    }
}

// The last two symbols of the dictionary refine its first one and join its first two.
#[test]
fn symbols_refine_and_aggregate_others() {
    for template in [0, 1] {
        let mut noise = Noise::new(77);
        let base = [noise.bitmap(9, 8), noise.bitmap(11, 8)];
        let mut refined = base[0].clone();
        refined.set(4, 4);
        refined.set(5, 2);
        let mut joined = Pixels::blank(21, 8);
        joined.draw(&base[0], 0, 0);
        joined.draw(&base[1], 10, 0);
        let new = [refined, joined];

        let mut coder = DictionaryEncoder::new();
        encode_symbols(&mut coder, &base, 0, |coder, _, symbol| {
            coder.bitmap(symbol, 0, NOMINAL_AT[0]);
        });
        let data = dictionary(0, NOMINAL_AT[0], 2, 2, &coder.encoder.finish());
        let mut page_data = segment(1, SYMBOL_DICTIONARY, &[], &data);

        let mut coder = DictionaryEncoder::new();
        encode_symbols(&mut coder, &new, 2, |coder, index, symbol| {
            let instances = index as i32 + 1;
            coder.instances.encode(&mut coder.encoder, Some(instances));
            if index == 0 {
                coder.id(0, 2);
                for offset in &mut coder.refinement[2..] {
                    offset.encode(&mut coder.encoder, Some(0));
                }
                coder.refine(symbol, &base[0], (0, 0), template);
                return;
            }
            coder.strip.encode(&mut coder.encoder, Some(0));
            coder.strip.encode(&mut coder.encoder, Some(0));
            coder.first_s.encode(&mut coder.encoder, Some(0));
            coder.id(0, 2);
            coder.refined.encode(&mut coder.encoder, Some(0));
            coder.delta_s.encode(&mut coder.encoder, Some(2));
            coder.id(1, 2);
            coder.refined.encode(&mut coder.encoder, Some(0));
            coder.delta_s.encode(&mut coder.encoder, None);
        });
        let mut at = NOMINAL_AT[0].to_vec();
        if template == 0 {
            at.extend(NOMINAL_REFINEMENT_AT);
        }
        let flags = 0x0002 | u16::from(template) << 12;
        let data = dictionary(flags, &at, 2, 2, &coder.encoder.finish());
        page_data.extend(segment(2, SYMBOL_DICTIONARY, &[1], &data));

        let (text, expected) = text_of_all(&new, 0, &[2]);
        let mut page = page_information(expected.width as u32, 20, 0);
        page.extend(page_data);
        page.extend(text);
        assert_eq!(assert_drawn(&page, "aggregated"), expected.rows());
    }
}

/// Writes Huffman codes given as strings of binary digits; spaces separate them.
fn bits(codes: &str) -> Vec<u8> {
    let digits: Vec<u8> = codes
        .bytes()
        .filter(|digit| *digit != b' ')
        .map(|digit| digit - b'0')
        .collect();
    digits
        .chunks(8)
        .map(|byte| {
            let value = byte.iter().fold(0, |value, digit| value << 1 | digit);
            value << (8 - byte.len())
        })
        .collect()
}

/// A Huffman-coded dictionary with two 10 × 3 symbols and a 5 × 4 one, whose collective
/// bitmaps are uncompressed, with the given tables for heights and widths.
fn huffman_dictionary(
    flags: u16,
    [height_3, width_10, same, end]: [&str; 4],
    rest: &str,
) -> Vec<u8> {
    // Each class ends with the size 0 in table B.1; the bitmap starts at the next byte.
    let mut coded = bits(&format!("{height_3} {width_10} {same} {end} 00000"));
    coded.extend([0b1010_1010, 0b1111_0000, 0b1111_0000]);
    coded.extend([0b0101_0111, 0b0011_0011, 0b0011_0000]);
    coded.extend([0b1111_1100, 0b0000_1111, 0b1111_0000]);
    coded.extend(bits(rest));
    coded.extend([0b1111_1000, 0b1000_1000, 0b1010_1000, 0b1111_1000]);
    // The export runs 0 and 3 in table B.1.
    coded.extend(bits("00000 00011"));
    dictionary(flags, &[], 3, 3, &coded)
}

/// A table segment: a flag byte, the range of its values and its lines.
fn table(flags: u8, low: i32, high: i32, lines: &str) -> Vec<u8> {
    let mut data = vec![flags];
    data.extend_from_slice(&low.to_be_bytes());
    data.extend_from_slice(&high.to_be_bytes());
    data.extend(bits(lines));
    data
}

// Custom tables with prefix lengths in 3 bits and range lengths in 4 bits. The first has
// the values 0 to 15 (prefix `0`), and then one prefix of two bits and two of three bits
// for the lower range, the upper range and the out-of-band value.
fn plain_table() -> Vec<u8> {
    table(0x35, 0, 16, "001 0100 010 011 011")
}

fn symbols_page(dictionary: &[u8], tables: &[Vec<u8>], text: &[u8]) -> Vec<u8> {
    let mut page = page_information(64, 48, 0);
    let mut referred = Vec::new();
    for (index, table) in tables.iter().enumerate() {
        page.extend(segment(index as u8 + 1, TABLES, &[], table));
        referred.push(index as u8 + 1);
    }
    page.extend(segment(8, SYMBOL_DICTIONARY, &referred, dictionary));
    page.extend_from_slice(text);
    page
}

#[test]
fn huffman_coded_symbols_match_with_standard_and_custom_tables() {
    let (text, _) = text_of_all(
        &[
            Pixels::blank(10, 3),
            Pixels::blank(10, 3),
            Pixels::blank(5, 4),
        ],
        0,
        &[8],
    );
    // Tables B.4 and B.2, then B.5 and B.3, then one custom table for both.
    let standard = huffman_dictionary(
        0x0001,
        ["110", "1110111", "0", "111111"],
        "0 1110010 111111 00000",
    );
    let wide = huffman_dictionary(
        0x0015,
        ["1110000", "110110111 ", "0", "111110"],
        "0 1110101 111110 00000",
    );
    let custom = huffman_dictionary(
        0x003D,
        ["0 0011", "0 1010", "0 0000", "111"],
        "0 0001 0 0101 111 00000",
    );

    let page = symbols_page(&standard, &[], &text);
    let expected = assert_drawn(&page, "tables B.4 and B.2");
    assert!(expected[2][0] && !expected[2][1] && expected[2][2]);
    let page = symbols_page(&custom, &[plain_table(), plain_table()], &text);
    assert_eq!(assert_drawn(&page, "custom tables"), expected);
    // Whatever B.5 and B.3 read here, both decoders read the same.
    assert_same(&symbols_page(&wide, &[], &text), "tables B.5 and B.3");
    // Without its tables, the dictionary is invalid.
    assert_eq!(
        assert_same(&symbols_page(&custom, &[], &text), "no tables"),
        None
    );
}

/// Text regions with every option over noise: the instances lie anywhere, and some regions
/// end early because their data does.
fn noisy_text(flags: u16, huffman_flags: Option<u16>, seed: u64, instances: u32) -> Vec<u8> {
    let mut noise = Noise::new(seed);
    let mut data = region(64, 48, 0, 0, 0);
    data.extend_from_slice(&flags.to_be_bytes());
    if let Some(flags) = huffman_flags {
        data.extend_from_slice(&flags.to_be_bytes());
    }
    if flags & 0x8002 == 0x0002 {
        data.extend(signed(&NOMINAL_REFINEMENT_AT));
    }
    data.extend_from_slice(&instances.to_be_bytes());
    if huffman_flags.is_some() {
        // Code lengths of the run codes: one bit for the length 2 and the only other used,
        // the length 1. The three symbols then have the codes `0`, `10` and `11`.
        let mut lengths = ["0000"; 35];
        lengths[1] = "0001";
        lengths[2] = "0001";
        data.extend(bits(&format!("{} 0 1 1", lengths.concat())));
    }
    data.extend(noise.bytes(160));
    data
}

fn dots() -> Vec<u8> {
    huffman_dictionary(
        0x0001,
        ["110", "1110111", "0", "111111"],
        "0 1110010 111111 00000",
    )
}

/// Compare text pages over different noise; at least one of them must show symbols. Pages
/// that exceed the work limits, which only this decoder has, are left out.
#[track_caller]
fn assert_some_text(what: &str, page: impl Fn(u64) -> Vec<u8>) {
    let (mut drawn, mut limited) = (0, 0);
    for seed in 0..100 {
        let page = page(seed);
        if segment_results(&page).contains(&Err(TOO_MANY_PIXELS)) {
            limited += 1;
            continue;
        }
        let rows = assert_same(&page, &format!("{what}, seed {seed}"));
        drawn += usize::from(rows.is_some_and(|rows| rows.concat().contains(&true)));
    }
    assert!(
        drawn > 0 && limited < 10,
        "{drawn} drawn, {limited} limited: {what}"
    );
}

#[test]
fn arithmetic_text_regions_match_in_every_layout() {
    for corner in 0..4 {
        for transposed in [0, 1] {
            for (operator, strips) in [(0, 0), (1, 1), (2, 2), (3, 3)] {
                for refine in [0, 0x0002, 0x8002] {
                    let default_pixel = u16::from(operator == 1) << 9;
                    let offset = if strips == 1 { 0x1E } else { 2 } << 10;
                    let flags = strips << 2
                        | corner << 4
                        | transposed << 6
                        | operator << 7
                        | default_pixel
                        | offset
                        | refine;
                    assert_some_text(&format!("flags {flags:#06x}"), |seed| {
                        // Refined instances take more of the noise and fail more often.
                        let instances = if refine == 0 { 12 } else { 3 };
                        let data = noisy_text(flags, None, seed, instances);
                        symbols_page(&dots(), &[], &segment(9, TEXT, &[8], &data))
                    });
                }
            }
        }
    }
    // An intermediate region shows once a refinement draws it.
    assert_some_text("an intermediate region", |seed| {
        let data = noisy_text(0x0010, None, seed, 12);
        let mut text = segment(9, INTERMEDIATE_TEXT, &[8], &data);
        let mut refinement = region(64, 48, 0, 0, 0);
        refinement.push(1);
        refinement.extend(Noise::new(seed).bytes(90));
        text.extend(segment(10, REFINEMENT, &[9], &refinement));
        symbols_page(&dots(), &[], &text)
    });
}

/// A segment header with the long form of the reference count, which more than four
/// references need.
fn long_segment(number: u8, kind: u8, referred_to: &[u8], data: &[u8]) -> Vec<u8> {
    let short = segment(number, kind, &[], data);
    let mut long = short[..5].to_vec();
    long.extend_from_slice(&(0xE000_0000 | referred_to.len() as u32).to_be_bytes());
    long.extend(vec![0; (referred_to.len() + 1).div_ceil(8)]);
    long.extend_from_slice(referred_to);
    long.extend_from_slice(&short[6..]);
    long
}

#[test]
fn huffman_text_regions_match_with_every_table() {
    // The tables for the first S, delta S, delta T and the four refinement values; the
    // value 3 takes a custom table, and the size of refinements has its own bit.
    let custom = (0..7).fold(0x4000, |flags, table| flags | 3 << (2 * table));
    let page = |tables: u16, refine: u16, seed: u64| {
        let flags = 0x0001 | refine | (seed as u16 % 4) << 2 | 1 << 4;
        let data = noisy_text(flags, Some(tables), seed, 6);
        let mut referred = vec![8];
        let mut page = symbols_page(&dots(), &[], &[]);
        for number in 10..18 {
            page.extend(segment(number, TABLES, &[], &plain_table()));
            referred.push(number);
        }
        page.extend(long_segment(20, TEXT, &referred, &data));
        page
    };
    for tables in [0, 0x1555, 0x0068, 0x003F, custom] {
        for refine in [0, 0x0002, 0x8002] {
            assert_some_text(
                &format!("tables {tables:#06x}, refine {refine:#06x}"),
                |seed| page(tables, refine, seed),
            );
        }
    }
    // The regions are skipped if they select tables that do not exist.
    for tables in [0x0002, 0x0080, 0x0200, 0x0800, 0x2000] {
        let rows = assert_same(&page(tables, 0, 1), "missing tables").unwrap();
        assert!(!rows.concat().contains(&true), "tables {tables:#06x}");
    }
}

// Symbol codes given by every run code: lengths from the table, a repeated length and runs
// of unused symbols. The region has the 159 symbols of 53 references to one dictionary.
#[test]
fn symbol_codes_expand_run_codes() {
    let mut lengths = ["0000"; 35];
    for (code, length) in [
        (0, "0011"),
        (3, "0011"),
        (32, "0010"),
        (33, "0010"),
        (34, "0010"),
    ] {
        lengths[code] = length;
    }
    // By length: 32 is `00`, 33 is `01`, 34 is `10`, 0 is `110` and 3 is `111`.
    // Symbol 0 has 3 bits, so have the next 3 + 3; then 3 + 2 unused, 11 + 127 unused, and
    // the rest is unused too.
    let runs = "111 00 11 01 010 10 1111111 01 000 01 000 110 110 110";
    assert_some_text("run codes", |seed| {
        let mut data = region(64, 48, 0, 0, 0);
        data.extend_from_slice(&0x0011_u16.to_be_bytes());
        data.extend_from_slice(&0_u16.to_be_bytes());
        data.extend_from_slice(&5_u32.to_be_bytes());
        data.extend(bits(&format!("{} {runs}", lengths.concat())));
        data.extend(Noise::new(seed).bytes(90));
        let text = long_segment(20, TEXT, &[8; 53], &data);
        symbols_page(&dots(), &[], &text)
    });

    // A repetition before any length is invalid, so the region is skipped.
    let mut data = region(64, 48, 0, 0, 0);
    data.extend_from_slice(&0x0011_u16.to_be_bytes());
    data.extend_from_slice(&[0, 0, 0, 0, 0, 5]);
    data.extend(bits(&format!("{} 00 11", lengths.concat())));
    data.extend([0x55; 40]);
    let page = symbols_page(&dots(), &[], &segment(9, TEXT, &[8], &data));
    assert!(
        !assert_same(&page, "no length")
            .unwrap()
            .concat()
            .contains(&true)
    );
}

fn pattern_dictionary(flags: u8, width: u8, height: u8, last: u32, coded: &[u8]) -> Vec<u8> {
    let mut data = vec![flags, width, height];
    data.extend_from_slice(&last.to_be_bytes());
    data.extend_from_slice(coded);
    data
}

#[test]
fn halftones_match_in_every_template_and_grid() {
    // Grid cells of 8 × 8, skewed cells, cells off the region and cells that overlap.
    let grids = [
        (8_u32, 6_u32, 0_i32, 0_i32, 0x0800_u16, 0_u16),
        (9, 8, -0x0300, 0x0200, 0x0700, 0x0300),
        (12, 4, 0x1000, -0x0900, 0x0380, 0x0580),
    ];
    for template in 0..4_u8 {
        for (grid, (width, height, x, y, along, across)) in grids.into_iter().enumerate() {
            for (operator, flags) in [(0, 0), (1, 0x80), (2, 0x08), (3, 0), (4, 0x08)] {
                for kind in [HALFTONE, INTERMEDIATE_HALFTONE] {
                    let mut noise = Noise::new(grid as u64);
                    let mut page = page_information(64, 48, 0);
                    let patterns = pattern_dictionary(template << 1, 9, 7, 12, &noise.bytes(200));
                    page.extend(segment(1, PATTERN_DICTIONARY, &[], &patterns));

                    let mut data = region(64, 48, 0, 0, 0);
                    data.push(template << 1 | operator << 4 | flags);
                    data.extend_from_slice(&width.to_be_bytes());
                    data.extend_from_slice(&height.to_be_bytes());
                    data.extend_from_slice(&x.to_be_bytes());
                    data.extend_from_slice(&y.to_be_bytes());
                    data.extend_from_slice(&along.to_be_bytes());
                    data.extend_from_slice(&across.to_be_bytes());
                    data.extend(noise.bytes(200));
                    page.extend(segment(2, kind, &[1], &data));
                    if kind == INTERMEDIATE_HALFTONE {
                        let mut refinement = region(64, 48, 0, 0, 0);
                        refinement.push(1);
                        refinement.extend(noise.bytes(90));
                        page.extend(segment(3, REFINEMENT, &[2], &refinement));
                    }
                    let what = format!("template {template}, grid {grid}, {operator}, {kind}");
                    assert_drawn(&page, &what);
                }
            }
        }
    }
}

// Rows of `V0` codes (`1`) repeat the white row above the bitmap; the first bitplane has
// other codes first. Without a pattern dictionary there is no halftone.
#[test]
fn halftones_in_mmr_match() {
    for seed in 0..20 {
        let mut noise = Noise::new(seed);
        for referred in [&[1][..], &[]] {
            let mut page = page_information(64, 48, 0);
            let patterns = pattern_dictionary(0x01, 8, 8, 3, &noise.bytes(60));
            page.extend(segment(1, PATTERN_DICTIONARY, &[], &patterns));
            let mut data = region(64, 48, 0, 0, 0);
            data.push(0x01);
            for value in [8_u32, 6, 0, 0] {
                data.extend_from_slice(&value.to_be_bytes());
            }
            data.extend_from_slice(&[0x08, 0, 0, 0]);
            data.extend(noise.bytes(60));
            page.extend(segment(2, HALFTONE, referred, &data));
            let rows = assert_same(&page, &format!("seed {seed}, {referred:?}")).unwrap();
            assert!(!referred.is_empty() || !rows.concat().contains(&true));
        }
    }
}

#[test]
fn damaged_pages_fail_like_upstream() {
    let symbols = [
        Pixels::blank(10, 3),
        Pixels::blank(10, 3),
        Pixels::blank(5, 4),
    ];
    let (text, _) = text_of_all(&symbols, 0, &[8]);
    let good = symbols_page(&dots(), &[], &text);
    assert_drawn(&good, "the undamaged page");
    // Cut anywhere, and with one byte changed at a time in the headers.
    for len in 0..good.len() {
        assert_same(&good[..len], &format!("cut at {len}"));
    }
    for position in 0..good.len().min(170) {
        let mut damaged = good.clone();
        damaged[position] ^= 0x11;
        // Pages over 4096 pixels wide or high only take time.
        if !(11..19).contains(&position) {
            assert_same(&damaged, &format!("byte {position}"));
        }
    }
    for empty in [page_information(0, 10, 0), page_information(10, 0, 0)] {
        assert_eq!(assert_same(&empty, "an empty page"), None);
    }
    assert_eq!(
        assert_same(&page_information(10, u32::MAX, 0), "no stripes"),
        None
    );
}
