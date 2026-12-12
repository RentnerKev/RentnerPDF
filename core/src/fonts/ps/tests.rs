//! Differential tests: the reader reads and draws CFF and Type 1 fonts as
//! read-fonts 0.41 (the patched fontations revision in Cargo.toml) and
//! the CFF outlines of skrifa 0.44 do, which it replaces (#269), malformed
//! fonts included. Every path command and advance width is compared bit
//! for bit.
//!
//! Debug builds of read-fonts panic on some arithmetic overflows that
//! release builds wrap, as the reader always does; comparisons of mutated
//! inputs skip what read-fonts panics on.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod synthetic;

use std::cell::Cell;
use std::ops::Range;
use std::panic::{self, AssertUnwindSafe};
use std::sync::Once;

use skrifa::FontRef as RawFont;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawError, DrawSettings, OutlineGlyphCollection, OutlineGlyphFormat};
use skrifa::raw::ps::cff::{CffFontRef, Subfont as RawSubfont};
use skrifa::raw::ps::error::Error as RawError;
use skrifa::raw::ps::string::Sid as RawSid;
use skrifa::raw::ps::type1::Type1Font as RawType1Font;
use skrifa::raw::types::GlyphId as RawGlyphId;
use skrifa::raw::{ReadError, TableProvider};

use super::fixed::Fixed;
use super::{CffFont, CffOutlines, Error, GlyphId, Sid, Subfont, Type1Font};
use crate::fonts::sfnt::FontRef;
use synthetic::Type1Parts;

macro_rules! fonts {
    ($($path:literal),+ $(,)?) => {
        [$(($path, include_bytes!(concat!("../../../../", $path)).as_slice())),+]
    };
}

/// The OpenType fonts with a `CFF ` table: CID-keyed CJK subsets, one of
/// them mutated by the `font` fuzz target, and the CFF test fonts of
/// fontations (a Latin subset, path operators, a 512 units per em font and
/// one with nested font matrices).
const CFF_FONTS: [(&str, &[u8]); 9] = fonts![
    "fixtures/fonts/NotoSansCJKjp-Subset.otf",
    "fixtures/fonts/NotoSansCJKsc-Subset.otf",
    "fixtures/fonts/NotoSansSC-Subset.otf",
    "fixtures/fonts/malformed/fuzz-name-record.otf",
    "fixtures/fonts/fontations/NotoSansJP-Regular.subset.otf",
    "fixtures/fonts/fontations/noto_serif_display_trimmed.ttf",
    "fixtures/fonts/fontations/charstring_path_ops.ttf",
    "fixtures/fonts/fontations/material_icons_subset.ttf",
    "fixtures/fonts/fontations/material_icons_subset_matrix.ttf",
];

/// A Noto Serif subset as PFA and as PFB.
const TYPE1_FONTS: [(&str, &[u8]); 2] = fonts![
    "fixtures/fonts/fontations/notoserif-regular.subset.pfa",
    "fixtures/fonts/fontations/notoserif-regular.subset.pfb",
];

/// The sizes outlines are compared at: unscaled, the 1000 units per em the
/// PDF interpreter draws at, a common TrueType em and one pixel per em.
const SIZES: [Option<f32>; 4] = [None, Some(1000.0), Some(2048.0), Some(1.0)];

/// A xorshift generator, seeded so that failures reproduce.
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound.max(1) as u64) as usize
    }

    fn byte(&mut self) -> u8 {
        // Bias towards the values that bound checks trip over.
        match self.below(4) {
            0 => 0,
            1 => 0xFF,
            _ => self.below(256) as u8,
        }
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

thread_local! {
    /// Whether a panic on this thread is expected and not reported.
    static QUIET: Cell<bool> = const { Cell::new(false) };
}

/// Runs read-fonts or skrifa. For a mutated input, a panic (an overflow
/// that release builds wrap) gives `None`; otherwise it fails the test.
fn reference<T>(mutated: bool, f: impl FnOnce() -> T) -> Option<T> {
    if !mutated {
        return Some(f());
    }
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let report = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if !QUIET.get() {
                report(info);
            }
        }));
    });
    QUIET.set(true);
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    QUIET.set(false);
    result.ok()
}

/// A path command with the bits of its coordinates, so that comparisons are
/// exact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Move([u32; 2]),
    Line([u32; 2]),
    Quad([u32; 4]),
    Curve([u32; 6]),
    Close,
}

/// Records what is drawn with the reader's pen trait and with skrifa's.
#[derive(Debug, Default)]
struct Recorder(Vec<Command>);

fn bits<const N: usize>(values: [f32; N]) -> [u32; N] {
    values.map(f32::to_bits)
}

macro_rules! record {
    ($($pen:path),+) => {$(
        impl $pen for Recorder {
            fn move_to(&mut self, x: f32, y: f32) {
                self.0.push(Command::Move(bits([x, y])));
            }

            fn line_to(&mut self, x: f32, y: f32) {
                self.0.push(Command::Line(bits([x, y])));
            }

            fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
                self.0.push(Command::Quad(bits([cx0, cy0, x, y])));
            }

            fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
                self.0.push(Command::Curve(bits([cx0, cy0, cx1, cy1, x, y])));
            }

            fn close(&mut self) {
                self.0.push(Command::Close);
            }
        }
    )+};
}

record!(crate::fonts::pen::OutlinePen, skrifa::outline::OutlinePen);

/// The reader's error for a read-fonts error.
fn raw_error(error: RawError) -> Error {
    match error {
        RawError::InvalidFontFormat => Error::InvalidFontFormat,
        RawError::InvalidIndexOffsetSize(size) => Error::InvalidIndexOffsetSize(size),
        RawError::ZeroOffsetInIndex => Error::ZeroOffsetInIndex,
        RawError::StackOverflow => Error::StackOverflow,
        RawError::StackUnderflow => Error::StackUnderflow,
        RawError::ExpectedI32StackEntry(index) => Error::ExpectedI32StackEntry(index),
        RawError::InvalidNumber => Error::InvalidNumber,
        RawError::CharstringNestingDepthLimitExceeded => Error::CharstringNestingDepthLimitExceeded,
        RawError::MissingSubroutines => Error::MissingSubroutines,
        RawError::MissingBlendState => Error::MissingBlendState,
        RawError::MissingFdArray => Error::MissingFdArray,
        RawError::MissingPrivateDict => Error::MissingPrivateDict,
        RawError::MissingCharstrings => Error::MissingCharstrings,
        RawError::MissingCharset => Error::MissingCharset,
        RawError::InvalidSeacCode(code) => Error::InvalidSeacCode(code),
        RawError::Read(error) => read_error(error),
        error => panic!("read-fonts error that the reader does not know: {error:?}"),
    }
}

fn read_error(error: ReadError) -> Error {
    match error {
        ReadError::OutOfBounds => Error::OutOfBounds,
        ReadError::InvalidFormat(format) => Error::InvalidFormat(u8::try_from(format).unwrap()),
        ReadError::MalformedData("incorrect number of multiple masters arguments") => {
            Error::InvalidBlendArguments
        }
        error => panic!("read-fonts error that the reader does not know: {error:?}"),
    }
}

fn draw_error(error: DrawError) -> Error {
    match error {
        DrawError::PostScript(error) => raw_error(error),
        DrawError::Read(error) => read_error(error),
        error => panic!("skrifa error that the reader does not know: {error:?}"),
    }
}

/// Draws with read-fonts or skrifa (`expected`) and with the reader and
/// compares the results and every command; `what` names the drawing.
fn compare_drawing<E>(
    mutated: bool,
    what: &dyn Fn() -> String,
    expected: impl FnOnce(&mut Recorder) -> Result<Option<f32>, E>,
    map_error: fn(E) -> Error,
    actual: impl FnOnce(&mut Recorder) -> Result<Option<f32>, Error>,
) {
    let mut expected_pen = Recorder::default();
    let Some(expected) = reference(mutated, || expected(&mut expected_pen)) else {
        return;
    };
    let mut pen = Recorder::default();
    let result = actual(&mut pen);
    assert_eq!(
        expected
            .map(|width| width.map(f32::to_bits))
            .map_err(map_error),
        result.map(|width| width.map(f32::to_bits)),
        "{}",
        what()
    );
    assert_eq!(expected_pen.0, pen.0, "{}", what());
}

/// The glyphs compared: all and two past the end; of mutated fonts, whose
/// glyph counts can be huge, the first ones and a sample.
fn glyphs(count: u32, mutated: bool) -> Vec<u32> {
    let mut glyphs: Vec<u32> = if mutated && count > 48 {
        (0..32)
            .chain((32..count).step_by((count as usize / 16).max(1)))
            .collect()
    } else {
        (0..count).collect()
    };
    glyphs.extend([count, count.saturating_add(1)]);
    glyphs
}

/// The SIDs compared: the standard strings and the first custom ones in
/// full, then a sample; fewer for mutated fonts, whose charsets can map
/// thousands of glyphs, each SID looked up by a linear search.
fn sids(mutated: bool) -> impl Iterator<Item = u16> {
    let (step, sample) = if mutated { (7, 2003) } else { (1, 61) };
    (0..1200)
        .step_by(step)
        .chain((1200..=u16::MAX).step_by(sample))
        .chain([u16::MAX])
}

/// The byte range of the table `tag` in the SFNT `font`.
fn table_range(font: &[u8], tag: &[u8; 4]) -> Option<Range<usize>> {
    let count = usize::from(u16::from_be_bytes(font.get(4..6)?.try_into().ok()?));
    (0..count).find_map(|table| {
        let record = font.get(12 + 16 * table..28 + 16 * table)?;
        let offset = u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize;
        let length = u32::from_be_bytes(record[12..16].try_into().unwrap()) as usize;
        (&record[..4] == tag).then_some(offset..offset + length)
    })
}

fn cff_table(font: &[u8]) -> &[u8] {
    &font[table_range(font, b"CFF ").unwrap()]
}

/// Compares everything the reader reads of the fonts of the CFF `data`;
/// returns how many fonts were read.
fn compare_cff(data: &[u8], sizes: &[Option<f32>], mutated: bool) -> usize {
    let mut read = 0;
    for index in 0..2 {
        let Some(expected) = reference(mutated, || CffFontRef::new_cff(data, index, None)) else {
            continue;
        };
        match (expected, CffFont::new(data, index)) {
            (Ok(expected), Ok(font)) => {
                compare_cff_font(&expected, &font, sizes, mutated);
                read += 1;
            }
            (expected, font) => {
                assert_eq!(expected.err().map(raw_error), font.err(), "font {index}");
            }
        }
    }
    read
}

fn compare_cff_font(
    expected: &CffFontRef<'_>,
    font: &CffFont<'_>,
    sizes: &[Option<f32>],
    mutated: bool,
) {
    assert_eq!(expected.is_cid(), font.is_cid());
    assert_eq!(expected.num_glyphs(), font.num_glyphs());
    for sid in sids(mutated) {
        assert_eq!(
            expected.string(RawSid::new(sid)),
            font.string(Sid::new(sid)),
            "string {sid}"
        );
    }
    compare_charset(expected, font, mutated);
    let encoding = |font: &CffFont<'_>| {
        let encoding = font.encoding()?;
        Some(
            (0..=u8::MAX)
                .map(|code| encoding.map(code).map(GlyphId::to_u32))
                .collect(),
        )
    };
    let expected_encoding = reference(mutated, || {
        let encoding = expected.encoding()?;
        Some(
            (0..=u8::MAX)
                .map(|code| encoding.map(code).map(|glyph| glyph.to_u32()))
                .collect::<Vec<_>>(),
        )
    });
    if let Some(expected_encoding) = expected_encoding {
        assert_eq!(expected_encoding, encoding(font), "encoding");
    }

    let subfont = |index: u16| {
        let expected = reference(mutated, || expected.subfont(index, &[]))?;
        let subfont = font.subfont(index);
        match (expected, subfont) {
            (Ok(expected), Ok(subfont)) => {
                compare_subfont(&expected, &subfont);
                Some((expected, subfont))
            }
            (expected, subfont) => {
                assert_eq!(
                    expected.err().map(raw_error),
                    subfont.err(),
                    "subfont {index}"
                );
                None
            }
        }
    };
    let num_subfonts = expected.num_subfonts();
    for index in (0..=num_subfonts.saturating_add(1)).take(40) {
        subfont(index);
    }
    for glyph in glyphs(font.num_glyphs(), mutated) {
        let expected_index = reference(mutated, || expected.subfont_index(RawGlyphId::new(glyph)));
        let index = font.subfont_index(GlyphId::new(glyph));
        if let Some(expected_index) = expected_index {
            assert_eq!(expected_index, index, "subfont of glyph {glyph}");
        }
        let Some((expected_subfont, subfont)) = index.and_then(subfont) else {
            continue;
        };
        for &size in sizes {
            compare_drawing(
                mutated,
                &|| format!("glyph {glyph} at {size:?}"),
                |pen| expected.draw(&expected_subfont, RawGlyphId::new(glyph), &[], size, pen),
                raw_error,
                |pen| font.draw(&subfont, GlyphId::new(glyph), size, pen),
            );
        }
    }
}

fn compare_subfont(expected: &RawSubfont, subfont: &Subfont) {
    assert_eq!(expected.subrs_offset(), subfont.subrs_offset);
    assert_eq!(
        expected.default_width().map(|width| width.to_bits()),
        subfont.default_width.map(Fixed::to_bits)
    );
    assert_eq!(
        expected.nominal_width().to_bits(),
        subfont.nominal_width.to_bits()
    );
    assert_eq!(
        expected.matrix().map(|matrix| (
            matrix.matrix.elements().map(|value| value.to_bits()),
            matrix.scale
        )),
        subfont
            .matrix
            .map(|matrix| (matrix.matrix.elements.map(Fixed::to_bits), matrix.scale))
    );
}

fn compare_charset(expected: &CffFontRef<'_>, font: &CffFont<'_>, mutated: bool) {
    let Some(expected) = reference(mutated, || expected.charset()) else {
        return;
    };
    let charset = font.charset();
    assert_eq!(expected.is_some(), charset.is_some(), "charset");
    let (Some(expected), Some(charset)) = (expected, charset) else {
        return;
    };
    assert_eq!(expected.num_glyphs(), charset.num_glyphs());
    let limit = if mutated { 3000 } else { usize::MAX };
    let expected_entries = reference(mutated, || {
        expected
            .iter()
            .take(limit)
            .map(|(glyph, sid)| (glyph.to_u32(), sid.to_u16()))
            .collect::<Vec<_>>()
    });
    let entries: Vec<_> = charset
        .iter()
        .take(limit)
        .map(|(glyph, sid)| (glyph.to_u32(), sid.to_u16()))
        .collect();
    if let Some(expected_entries) = expected_entries {
        assert_eq!(expected_entries, entries, "charset entries");
    }
    for glyph in glyphs(charset.num_glyphs(), mutated) {
        let Some(expected_sid) = reference(mutated, || expected.string_id(RawGlyphId::new(glyph)))
        else {
            continue;
        };
        assert_eq!(
            expected_sid.map(RawSid::to_u16).map_err(read_error),
            charset.string_id(GlyphId::new(glyph)).map(Sid::to_u16),
            "SID of glyph {glyph}"
        );
    }
    for sid in sids(mutated) {
        let Some(expected_glyph) = reference(mutated, || expected.glyph_id(RawSid::new(sid)))
        else {
            continue;
        };
        assert_eq!(
            expected_glyph
                .map(|glyph| glyph.to_u32())
                .map_err(read_error),
            charset.glyph_id(Sid::new(sid)).map(GlyphId::to_u32),
            "glyph of SID {sid}"
        );
    }
}

/// Compares the CFF outlines of the OpenType font `data` with skrifa's;
/// returns whether there are any.
fn compare_outlines(data: &[u8], sizes: &[Option<f32>], mutated: bool) -> bool {
    // The table directory and `head` are compared by the SFNT tests.
    let (Ok(expected_font), Ok(font)) = (RawFont::new(data), FontRef::new(data)) else {
        return false;
    };
    let Some(expected) = reference(mutated, || {
        OutlineGlyphCollection::with_format(&expected_font, OutlineGlyphFormat::Cff)
    }) else {
        return false;
    };
    let outlines = CffOutlines::new(&font);
    assert_eq!(expected.is_some(), outlines.is_some(), "CFF outlines");
    let (Some(expected), Some(outlines)) = (expected, outlines) else {
        return false;
    };
    for glyph in glyphs(outlines.glyph_count(), mutated) {
        for &size in sizes {
            compare_drawing(
                mutated,
                &|| format!("glyph {glyph} at {size:?}"),
                |pen| {
                    let settings = DrawSettings::unhinted(
                        size.map_or_else(Size::unscaled, Size::new),
                        LocationRef::default(),
                    );
                    let outline = expected
                        .get(RawGlyphId::new(glyph))
                        .ok_or(DrawError::GlyphNotFound(RawGlyphId::new(glyph)))?;
                    outline
                        .draw(settings, pen)
                        .map(|metrics| metrics.advance_width)
                },
                draw_error,
                |pen| outlines.draw(GlyphId::new(glyph), size, pen),
            );
        }
    }
    true
}

/// Compares everything the reader reads of the Type 1 font `data`;
/// returns whether it was read.
fn compare_type1(data: &[u8], sizes: &[Option<f32>], mutated: bool) -> bool {
    let Some(expected) = reference(mutated, || RawType1Font::new(data)) else {
        return false;
    };
    let (expected, font) = match (expected, Type1Font::new(data)) {
        (Ok(expected), Ok(font)) => (expected, font),
        (expected, font) => {
            assert_eq!(expected.err().map(raw_error), font.err());
            return false;
        }
    };
    assert_eq!(expected.num_glyphs(), font.num_glyphs());
    for glyph in glyphs(font.num_glyphs(), mutated) {
        assert_eq!(
            expected.glyph_name(RawGlyphId::new(glyph)),
            font.glyph_name(GlyphId::new(glyph)),
            "name of glyph {glyph}"
        );
    }
    let expected_encoding = expected.encoding().map(|encoding| {
        (0..=u8::MAX)
            .map(|code| {
                (
                    encoding.map(code).map(|glyph| glyph.to_u32()),
                    encoding.glyph_name(code),
                )
            })
            .collect::<Vec<_>>()
    });
    let encoding = font.encoding().map(|encoding| {
        (0..=u8::MAX)
            .map(|code| {
                (
                    encoding.map(code).map(GlyphId::to_u32),
                    encoding.glyph_name(code),
                )
            })
            .collect::<Vec<_>>()
    });
    assert_eq!(expected_encoding, encoding, "encoding");
    for glyph in glyphs(font.num_glyphs(), mutated) {
        for &size in sizes {
            compare_drawing(
                mutated,
                &|| format!("glyph {glyph} at {size:?}"),
                |pen| expected.draw(RawGlyphId::new(glyph), size, pen),
                raw_error,
                |pen| font.draw(GlyphId::new(glyph), size, pen),
            );
        }
    }
    true
}

#[test]
fn cff_fonts_read_as_with_read_fonts() {
    for (path, font) in CFF_FONTS {
        println!("{path}");
        assert_eq!(compare_cff(cff_table(font), &SIZES, false), 1);
    }

    // The comparison draws real outlines and reads CID-keyed fonts.
    let data = cff_table(CFF_FONTS[0].1);
    let font = CffFont::new(data, 0).unwrap();
    assert!(font.is_cid());
    let mut pen = Recorder::default();
    for glyph in (0..font.num_glyphs()).map(GlyphId::new) {
        let subfont = font.subfont(font.subfont_index(glyph).unwrap()).unwrap();
        font.draw(&subfont, glyph, Some(1000.0), &mut pen).unwrap();
    }
    assert!(pen.0.len() > 100);
    assert!(font.charset().unwrap().iter().count() > 1);
    let data = cff_table(CFF_FONTS[5].1);
    let font = CffFont::new(data, 0).unwrap();
    assert!(!font.is_cid());
    assert!(font.encoding().is_some());
    assert_eq!(font.string(Sid::new(34)), Some(&b"A"[..]));
}

#[test]
fn cff_outlines_draw_as_with_skrifa() {
    for (path, font) in CFF_FONTS {
        println!("{path}");
        assert!(compare_outlines(font, &SIZES, false));
    }

    // A TrueType font has no CFF outlines.
    let [(_, truetype)] = fonts!["web/src/fonts/NotoSans-Regular.ttf"];
    assert!(!compare_outlines(truetype, &SIZES, false));
    assert!(CffOutlines::new(&FontRef::new(truetype).unwrap()).is_none());
    let outlines = CffOutlines::new(&FontRef::new(CFF_FONTS[8].1).unwrap()).unwrap();
    let mut pen = Recorder::default();
    outlines
        .draw(GlyphId::new(1), Some(16.0), &mut pen)
        .unwrap();
    assert!(!pen.0.is_empty());
}

#[test]
fn cff_table_detection_matches_read_fonts() {
    let cff2 = include_bytes!("../../../../fixtures/fonts/fontations/cantarell_vf_trimmed.ttf");
    let mut random = Random(0x830F_54F5_69D2_A186);
    for (font, tag) in CFF_FONTS
        .iter()
        .map(|&(_, font)| (font, b"CFF "))
        .chain([(cff2.as_slice(), b"CFF2")])
    {
        let range = table_range(font, tag).unwrap();
        let compare = |data: &[u8], mutated| {
            let raw = RawFont::new(data).unwrap();
            let tables = FontRef::new(data).unwrap();
            if let Some(expected) = reference(mutated, || (raw.cff().is_ok(), raw.cff2().is_ok())) {
                assert_eq!(
                    expected,
                    (super::has_cff(&tables), super::has_cff2(&tables))
                );
            }
        };
        compare(font, false);
        for _ in 0..50 {
            let changed = mutate(&font[range.clone()], 32, &mut random);
            let mut data = font.to_vec();
            data[range.start..range.start + changed.len()].copy_from_slice(&changed);
            if changed.len() < range.len() {
                data.truncate(range.start + changed.len());
            }
            compare(&data, true);
        }
    }
}

#[test]
fn type1_fonts_read_as_with_read_fonts() {
    for (path, font) in TYPE1_FONTS {
        println!("{path}");
        assert!(compare_type1(font, &SIZES, false));
    }

    let pfa = Type1Font::new(TYPE1_FONTS[0].1).unwrap();
    let pfb = Type1Font::new(TYPE1_FONTS[1].1).unwrap();
    assert!(pfa.num_glyphs() > 2);
    assert_eq!(pfa.num_glyphs(), pfb.num_glyphs());
    assert_eq!(pfa.glyph_name(GlyphId::new(0)), Some(".notdef"));
    let encoding = pfa.encoding().unwrap();
    assert!((0..=u8::MAX).filter_map(|code| encoding.map(code)).count() > 2);
    let mut pen = Recorder::default();
    for glyph in (0..pfa.num_glyphs()).map(GlyphId::new) {
        pfa.draw(glyph, None, &mut pen).unwrap();
    }
    assert!(pen.0.len() > 20);
}

/// A copy of `data` with a few bytes changed, often in its first
/// `structure` bytes, or cut short.
fn mutate(data: &[u8], structure: usize, random: &mut Random) -> Vec<u8> {
    let mut data = data.to_vec();
    if random.below(8) == 0 {
        data.truncate(random.below(data.len()));
        return data;
    }
    for _ in 0..1 + random.below(3) {
        let position = match random.below(3) {
            0 => random.below(structure.min(data.len())),
            _ => random.below(data.len()),
        };
        data[position] = random.byte();
    }
    data
}

#[test]
fn mutated_cff_fonts_read_as_with_read_fonts() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut read = 0;
    for (path, font) in CFF_FONTS {
        let data = cff_table(font);
        for round in 0..60 {
            println!("{path} round {round}");
            // The header, the Name, Top DICT, String and Global Subr INDEXes
            // and the DICTs are at the start.
            let mutated = mutate(data, 400, &mut random);
            read += compare_cff(&mutated, &SIZES[..2], true);
        }
    }
    // Most mutated fonts are still read, so that their glyphs are compared.
    assert!(read > CFF_FONTS.len() * 60 / 2, "{read}");
}

#[test]
fn mutated_cff_outlines_draw_as_with_skrifa() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    let mut read = 0;
    for (path, font) in CFF_FONTS {
        let cff = table_range(font, b"CFF ").unwrap();
        let tables = [cff.clone(), cff, table_range(font, b"hmtx").unwrap()];
        for round in 0..150 {
            println!("{path} round {round}");
            let range = random.pick(&tables).clone();
            let mut data = font.to_vec();
            let table = mutate(&font[range.clone()], 400, &mut random);
            // A truncated table keeps its length in the directory.
            data[range.start..range.start + table.len()].copy_from_slice(&table);
            if table.len() < range.len() {
                data.truncate(range.start + table.len());
            }
            read += usize::from(compare_outlines(&data, &SIZES[..2], true));
        }
    }
    assert!(read > CFF_FONTS.len() * 150 / 2, "{read}");
}

#[test]
fn mutated_type1_fonts_read_as_with_read_fonts() {
    let mut random = Random(0xD1B5_4A32_D192_ED03);
    let parts = [
        Type1Parts::from_font(TYPE1_FONTS[0].1),
        Type1Parts::from_font(TYPE1_FONTS[1].1),
    ];
    let mut read = 0;
    for round in 0..3000 {
        let mut font = random.pick(&parts).clone();
        let data = font.mutate(&mut random);
        if round % 500 == 0 {
            println!("round {round}");
        }
        read += usize::from(compare_type1(&data, &SIZES[..2], true));
    }
    assert!(read > 3000 / 4, "{read}");
    // Raw bytes, the eexec section and the PFB segment headers included.
    let mut read = 0;
    for (path, data) in TYPE1_FONTS {
        for round in 0..600 {
            println!("{path} round {round}");
            let mutated = mutate(data, 64, &mut random);
            read += usize::from(compare_type1(&mutated, &SIZES[..2], true));
        }
    }
    assert!(read > 2 * 600 / 4, "{read}");
}
