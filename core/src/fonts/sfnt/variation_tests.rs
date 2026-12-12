//! Differential tests: TrueType outlines, variation locations and metrics
//! come out bit for bit as with `skrifa` 0.44 (the patched fontations
//! revision in Cargo.toml), which they replace (#269), malformed fonts
//! included.
//!
//! `skrifa` and `read-fonts` panic on some malformed fonts (overflow checks
//! of debug builds, and an `unwrap` on cut-off tuple variation headers); there
//! only the first-party reader is required not to panic.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::error::ToPathError;
use skrifa::outline::{DrawSettings, OutlineGlyphFormat};
use skrifa::raw::FontRef as RawFont;
use skrifa::{MetadataProvider, Tag as RawTag};

use super::tests::{Random, table_ranges};
use super::{DrawError, FontRef, GlyfOutlines, GlyphId, Location, Metrics, Tag};

macro_rules! fonts {
    ($($path:literal),+ $(,)?) => {
        [$(($path, include_bytes!(concat!("../../../../", $path)).as_slice())),+]
    };
}

/// The fonts with variations: their outlines are drawn at many locations.
const VARIABLE_FONTS: [(&str, &[u8]); 5] = fonts![
    "fixtures/fonts/OpenSans-Variable-Subset.ttf",
    "fixtures/fonts/fontations/Amstelvar-avar2.A.ttf",
    "fixtures/fonts/fontations/avar2checker.ttf",
    "fixtures/fonts/fontations/hvar_with_truncated_adv_index_map.ttf",
    "fixtures/fonts/fontations/cvar.ttf",
];

/// The fonts without variations, with `glyf` outlines or without.
const STATIC_FONTS: [(&str, &[u8]); 20] = fonts![
    "web/src/fonts/NotoSans-Regular.ttf",
    "web/src/fonts/NotoSans-Bold.ttf",
    "web/src/fonts/NotoSans-Italic.ttf",
    "web/src/fonts/NotoSans-BoldItalic.ttf",
    "fixtures/fonts/NotoColorEmoji-CBDT-Subset.ttf",
    "fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf",
    "fixtures/fonts/NotoEmoji-SVG-Subset.ttf",
    "fixtures/fonts/NotoEmoji-sbix-Subset.ttf",
    "fixtures/fonts/NotoNaskhArabic-Regular.ttf",
    "fixtures/fonts/NotoSansCJKjp-Subset.otf",
    "fixtures/fonts/NotoSansDevanagari-Subset.ttf",
    "fixtures/fonts/NotoSansHebrew-Regular.ttf",
    "fixtures/fonts/NotoSansThai-Regular.ttf",
    "fixtures/fonts/fontations/glyf_components.ttf",
    "fixtures/fonts/fontations/gvar_use_my_metrics.ttf",
    "fixtures/fonts/fontations/interpolate_this.ttf",
    "fixtures/fonts/fontations/mostly_off_curve.ttf",
    "fixtures/fonts/fontations/starts_off_curve.ttf",
    "fixtures/fonts/fontations/cubic_glyf.ttf",
    "fixtures/fonts/fontations/simple_glyf.ttf",
];

/// The fonts with variations that are mutated: every glyph of the small
/// ones is compared, a sample of the larger Open Sans subset.
const MUTATED_VARIABLE_FONTS: [(&str, &[u8]); 4] = fonts![
    "fixtures/fonts/fontations/Amstelvar-avar2.A.ttf",
    "fixtures/fonts/fontations/avar2checker.ttf",
    "fixtures/fonts/fontations/hvar_with_truncated_adv_index_map.ttf",
    "fixtures/fonts/fontations/cvar.ttf",
];

/// The fonts with composite glyphs and off-curve contours that are mutated.
const MUTATED_STATIC_FONTS: [(&str, &[u8]); 4] = fonts![
    "fixtures/fonts/fontations/glyf_components.ttf",
    "fixtures/fonts/fontations/gvar_use_my_metrics.ttf",
    "fixtures/fonts/fontations/interpolate_this.ttf",
    "fixtures/fonts/fontations/starts_off_curve.ttf",
];

/// The tables that the outlines, locations and metrics are read from.
const TABLES: [&[u8; 4]; 12] = [
    b"glyf", b"loca", b"gvar", b"fvar", b"avar", b"HVAR", b"MVAR", b"hmtx", b"hhea", b"head",
    b"OS/2", b"maxp",
];

/// User coordinates: axis tags with values.
type Settings = Vec<([u8; 4], f32)>;

/// A path command with the bits of its coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Command {
    Move([u32; 2]),
    Line([u32; 2]),
    Quad([u32; 4]),
    Curve([u32; 6]),
    Close,
}

/// A pen that records the commands, for both readers.
#[derive(Debug, Default)]
struct Recorder(Vec<Command>);

impl crate::fonts::pen::OutlinePen for Recorder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::Move([x, y].map(f32::to_bits)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::Line([x, y].map(f32::to_bits)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0
            .push(Command::Quad([cx0, cy0, x, y].map(f32::to_bits)));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0
            .push(Command::Curve([cx0, cy0, cx1, cy1, x, y].map(f32::to_bits)));
    }

    fn close(&mut self) {
        self.0.push(Command::Close);
    }
}

impl skrifa::outline::OutlinePen for Recorder {
    fn move_to(&mut self, x: f32, y: f32) {
        crate::fonts::pen::OutlinePen::move_to(self, x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        crate::fonts::pen::OutlinePen::line_to(self, x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        crate::fonts::pen::OutlinePen::quad_to(self, cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        crate::fonts::pen::OutlinePen::curve_to(self, cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        crate::fonts::pen::OutlinePen::close(self);
    }
}

/// A drawing failure, as both readers report it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    Read,
    RecursionLimit(u32),
    TooManyPoints(u32),
    InvalidAnchorPoint(u32, u16),
    InsufficientMemory,
    ContourOrder(usize),
    Other,
}

fn our_failure(error: DrawError) -> Failure {
    match error {
        // `skrifa` reports decreasing end points as malformed data.
        DrawError::Read(_) | DrawError::UnorderedContours(_) | DrawError::Hinting(_) => {
            Failure::Read
        }
        DrawError::RecursionLimitExceeded(glyph) => Failure::RecursionLimit(glyph.to_u32()),
        DrawError::TooManyPoints(glyph) => Failure::TooManyPoints(glyph.to_u32()),
        DrawError::InvalidAnchorPoint(glyph, point) => {
            Failure::InvalidAnchorPoint(glyph.to_u32(), point)
        }
        DrawError::InsufficientMemory => Failure::InsufficientMemory,
        DrawError::ContourOrder(contour) => Failure::ContourOrder(contour),
    }
}

fn skrifa_failure(error: skrifa::outline::DrawError) -> Failure {
    use skrifa::outline::DrawError as Error;
    match error {
        Error::Read(_) => Failure::Read,
        Error::RecursionLimitExceeded(glyph) => Failure::RecursionLimit(glyph.to_u32()),
        Error::TooManyPoints(glyph) => Failure::TooManyPoints(glyph.to_u32()),
        Error::InvalidAnchorPoint(glyph, point) => {
            Failure::InvalidAnchorPoint(glyph.to_u32(), point)
        }
        Error::InsufficientMemory => Failure::InsufficientMemory,
        Error::ToPath(ToPathError::ContourOrder(contour)) => Failure::ContourOrder(contour),
        _ => Failure::Other,
    }
}

/// What `skrifa` returns, or `None` if it panics.
fn skrifa<T>(read: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(read)).ok()
}

/// The global metrics as bits, comparable whatever the reader.
type MetricBits = (u16, u16, bool, Vec<Option<u32>>);

fn our_metric_bits(metrics: &Metrics) -> MetricBits {
    let decoration = |line: Option<super::Decoration>| {
        [
            line.map(|line| line.offset),
            line.map(|line| line.thickness),
        ]
    };
    let [underline_offset, underline_thickness] = decoration(metrics.underline);
    let [strikeout_offset, strikeout_thickness] = decoration(metrics.strikeout);
    let bounds = metrics.bounds;
    let values = [
        Some(metrics.italic_angle),
        Some(metrics.ascent),
        Some(metrics.descent),
        Some(metrics.leading),
        metrics.cap_height,
        metrics.x_height,
        metrics.average_width,
        metrics.max_width,
        underline_offset,
        underline_thickness,
        strikeout_offset,
        strikeout_thickness,
        bounds.map(|bounds| bounds.x_min),
        bounds.map(|bounds| bounds.y_min),
        bounds.map(|bounds| bounds.x_max),
        bounds.map(|bounds| bounds.y_max),
    ];
    (
        metrics.units_per_em,
        metrics.glyph_count,
        metrics.is_monospace,
        values.map(|value| value.map(f32::to_bits)).to_vec(),
    )
}

fn skrifa_metric_bits(metrics: &skrifa::metrics::Metrics) -> MetricBits {
    let decoration = |line: Option<skrifa::metrics::Decoration>| {
        [
            line.map(|line| line.offset),
            line.map(|line| line.thickness),
        ]
    };
    let [underline_offset, underline_thickness] = decoration(metrics.underline);
    let [strikeout_offset, strikeout_thickness] = decoration(metrics.strikeout);
    let bounds = metrics.bounds;
    let values = [
        Some(metrics.italic_angle),
        Some(metrics.ascent),
        Some(metrics.descent),
        Some(metrics.leading),
        metrics.cap_height,
        metrics.x_height,
        metrics.average_width,
        metrics.max_width,
        underline_offset,
        underline_thickness,
        strikeout_offset,
        strikeout_thickness,
        bounds.map(|bounds| bounds.x_min),
        bounds.map(|bounds| bounds.y_min),
        bounds.map(|bounds| bounds.x_max),
        bounds.map(|bounds| bounds.y_max),
    ];
    (
        metrics.units_per_em,
        metrics.glyph_count,
        metrics.is_monospace,
        values.map(|value| value.map(f32::to_bits)).to_vec(),
    )
}

/// The axes of a font as `skrifa` reads them: tag, minimum, default and
/// maximum.
fn axes(raw: &RawFont<'_>) -> Vec<([u8; 4], f32, f32, f32)> {
    skrifa(|| {
        raw.axes()
            .iter()
            .take(16)
            .map(|axis| {
                (
                    axis.tag().to_be_bytes(),
                    axis.min_value(),
                    axis.default_value(),
                    axis.max_value(),
                )
            })
            .collect()
    })
    .unwrap_or_default()
}

/// A value between `low` and `high`.
fn between(random: &mut Random, low: f32, high: f32) -> f32 {
    let t = random.below(1_000_001) as f32 / 1_000_000.0;
    low + (high - low) * t
}

/// The default location, the ends of each axis and between them and the
/// default, and `random` locations of all axes, a little beyond their ends.
fn locations(raw: &RawFont<'_>, random: &mut Random, random_count: usize) -> Vec<Settings> {
    let axes = axes(raw);
    let mut locations = vec![Vec::new()];
    for &(tag, min, default, max) in &axes {
        for value in [min, max, (min + default) / 2.0, (default + max) / 2.0] {
            locations.push(vec![(tag, value)]);
        }
    }
    if !axes.is_empty() {
        for _ in 0..random_count {
            locations.push(
                axes.iter()
                    .map(|&(tag, min, _, max)| {
                        let margin = (max - min) / 10.0;
                        (tag, between(random, min - margin, max + margin))
                    })
                    .collect(),
            );
        }
    }
    locations
}

/// The glyphs that are compared: all up to `limit`, then a sample, and ids
/// past the end.
fn glyphs(count: u32, limit: u32, random: &mut Random) -> Vec<u32> {
    let mut glyphs: Vec<u32> = (0..count.min(limit)).collect();
    if count > limit {
        glyphs.extend((0..limit / 4).map(|_| random.below(count as usize) as u32));
    }
    glyphs.extend([count, count + 1, 0xFFFF, 0x1_0000, u32::MAX]);
    glyphs
}

/// The location of `settings` with both readers; the normalized coordinates
/// must be equal.
fn location(raw: &RawFont<'_>, ours: &FontRef<'_>, settings: &Settings) -> Location {
    let location = ours.location(settings.iter().map(|(tag, value)| (Tag::new(tag), *value)));
    let expected = skrifa(|| {
        raw.axes().location(
            settings
                .iter()
                .map(|(tag, value)| (RawTag::new(tag), *value)),
        )
    });
    if let Some(expected) = expected {
        let expected: Vec<i16> = expected
            .coords()
            .iter()
            .map(|coord| coord.to_bits())
            .collect();
        let coords: Vec<i16> = location
            .coords()
            .iter()
            .map(|coord| coord.to_bits())
            .collect();
        assert_eq!(expected, coords, "location of {settings:?}");
    }
    location
}

/// Compares the global and glyph metrics at `location`.
fn compare_metrics(
    raw: &RawFont<'_>,
    ours: &FontRef<'_>,
    location: &Location,
    coords: &[NormalizedCoord],
    glyphs: &[u32],
) {
    let metrics = our_metric_bits(&ours.metrics(location));
    if let Some(expected) = skrifa(|| raw.metrics(Size::unscaled(), LocationRef::new(coords))) {
        assert_eq!(skrifa_metric_bits(&expected), metrics, "metrics");
    }

    let glyph_metrics = ours.glyph_metrics(location);
    let expected = skrifa(|| raw.glyph_metrics(Size::unscaled(), LocationRef::new(coords)));
    if let Some(expected) = &expected {
        assert_eq!(expected.glyph_count(), glyph_metrics.glyph_count());
    }
    for &glyph in glyphs {
        let id = GlyphId::new(glyph);
        let advance = glyph_metrics.advance_width(id).map(f32::to_bits);
        let side_bearing = glyph_metrics.left_side_bearing(id).map(f32::to_bits);
        let Some(expected) = &expected else {
            continue;
        };
        let raw_id = skrifa::GlyphId::new(glyph);
        if let Some(expected) = skrifa(|| expected.advance_width(raw_id)) {
            assert_eq!(
                expected.map(f32::to_bits),
                advance,
                "advance of glyph {glyph}"
            );
        }
        if let Some(expected) = skrifa(|| expected.left_side_bearing(raw_id)) {
            assert_eq!(
                expected.map(f32::to_bits),
                side_bearing,
                "side bearing of glyph {glyph}"
            );
        }
    }
}

/// Compares the outlines of `glyphs` at `location`.
fn compare_outlines(
    raw: &RawFont<'_>,
    outlines: Option<&GlyfOutlines<'_>>,
    location: &Location,
    coords: &[NormalizedCoord],
    glyphs: &[u32],
    ppem: Option<f32>,
) {
    let Some(collection) = skrifa(|| raw.outline_glyphs()) else {
        return;
    };
    match collection.format() {
        Some(OutlineGlyphFormat::Glyf) => assert!(outlines.is_some(), "glyf outlines"),
        // A `VARC` font is drawn from `glyf`, where `skrifa` prefers `VARC`.
        Some(OutlineGlyphFormat::Varc) => return,
        _ => {
            assert!(outlines.is_none(), "outlines that are not glyf");
            return;
        }
    }
    let Some(outlines) = outlines else {
        return;
    };
    for &glyph in glyphs {
        let id = GlyphId::new(glyph);
        let drawn = outlines.get(id).map(|outline| {
            let mut pen = Recorder::default();
            let result = match ppem {
                Some(ppem) => outline.draw_scaled(location, ppem, &mut pen),
                None => outline.draw(location, &mut pen),
            }
            .map_err(our_failure);
            (pen.0, result)
        });
        if drawn.is_none() && outlines.exceeds_visit_limit(id) {
            // `skrifa` would visit all of the exponentially large tree.
            continue;
        }
        let expected = skrifa(|| {
            collection.get(skrifa::GlyphId::new(glyph)).map(|outline| {
                let mut pen = Recorder::default();
                let result = outline
                    .draw(
                        DrawSettings::unhinted(
                            ppem.map_or_else(Size::unscaled, Size::new),
                            LocationRef::new(coords),
                        ),
                        &mut pen,
                    )
                    .map(|_| ())
                    .map_err(skrifa_failure);
                (pen.0, result)
            })
        });
        if let Some(expected) = expected {
            assert_eq!(
                expected, drawn,
                "outline of glyph {glyph} at {coords:?}, size {ppem:?}"
            );
        }
    }
}

/// Compares the locations, metrics and outlines of the first font in
/// `data` at the locations of `settings`.
fn compare(data: &[u8], settings: &[Settings], glyph_limit: u32, random: &mut Random) {
    let raw = RawFont::from_index(data, 0);
    let ours = FontRef::from_index(data, 0);
    assert_eq!(raw.is_ok(), ours.is_ok(), "{:?}", ours.err());
    let (Ok(raw), Ok(ours)) = (raw, ours) else {
        return;
    };
    let glyphs = glyphs(ours.num_glyphs(), glyph_limit, random);
    let outlines = ours.glyf_outlines();
    for settings in settings {
        let location = location(&raw, &ours, settings);
        let coords: Vec<NormalizedCoord> = location
            .coords()
            .iter()
            .map(|coord| NormalizedCoord::from_bits(coord.to_bits()))
            .collect();
        compare_metrics(&raw, &ours, &location, &coords, &glyphs);
        compare_outlines(&raw, outlines.as_ref(), &location, &coords, &glyphs, None);
    }
}

/// `data` with the table `tag` renamed, so that it is not found.
fn hide_table(data: &[u8], tag: &[u8; 4]) -> Vec<u8> {
    let mut data = data.to_vec();
    let count = table_ranges(&data).len();
    for index in 0..count {
        let at = 12 + 16 * index;
        if &data[at..at + 4] == tag {
            // One less in the last letter keeps the directory sorted.
            data[at + 3] -= 1;
        }
    }
    data
}

#[test]
fn variable_fonts_draw_and_measure_as_with_skrifa() {
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for (path, font) in VARIABLE_FONTS {
        let raw = RawFont::new(font).unwrap();
        let settings = locations(&raw, &mut random, 16);
        println!("{path}: {} locations", settings.len());
        compare(font, &settings, u32::MAX, &mut random);
        if table_ranges(font).iter().any(|(tag, ..)| tag == b"HVAR") {
            // Without `HVAR` the advances vary with the phantom points of
            // `gvar`.
            compare(&hide_table(font, b"HVAR"), &settings, u32::MAX, &mut random);
        }
    }
}

#[test]
fn static_fonts_draw_and_measure_as_with_skrifa() {
    let mut random = Random(0xBF58_476D_1CE4_E5B9);
    for (path, font) in STATIC_FONTS {
        println!("{path}");
        // A location for a font without axes is the default one.
        let settings = [Vec::new(), vec![(*b"wght", 700.0)]];
        compare(font, &settings, u32::MAX, &mut random);
    }
}

#[test]
fn scaled_outlines_draw_as_with_skrifa() {
    let mut random = Random(0x7B57_62A1_448E_FB21);
    for (name, font) in VARIABLE_FONTS.into_iter().chain(STATIC_FONTS) {
        println!("{name}");
        let without_hvar = hide_table(font, b"HVAR");
        for data in [font, without_hvar.as_slice()] {
            let raw = RawFont::new(data).unwrap();
            let font = FontRef::new(data).unwrap();
            let glyphs = glyphs(font.num_glyphs(), 144, &mut random);
            let outlines = font.glyf_outlines();
            for settings in locations(&raw, &mut random, 4) {
                let location = location(&raw, &font, &settings);
                let coords: Vec<_> = location
                    .coords()
                    .iter()
                    .map(|coord| NormalizedCoord::from_bits(coord.to_bits()))
                    .collect();
                for ppem in [1.0, 12.35, 18.0, 1000.0] {
                    compare_outlines(
                        &raw,
                        outlines.as_ref(),
                        &location,
                        &coords,
                        &glyphs,
                        Some(ppem),
                    );
                }
            }
        }
    }
}

/// A value for an axis: its ends and default, beyond them, at the limits of
/// 16.16 and of `f32`, or anywhere.
fn user_value(random: &mut Random, axis: Option<(f32, f32, f32)>) -> f32 {
    let (min, default, max) = axis.unwrap_or((-1000.0, 0.0, 1000.0));
    match random.below(16) {
        0 => min,
        1 => default,
        2 => max,
        3 => min - 1.0,
        4 => max + 1.0,
        5 => 32767.998,
        6 => -32768.0,
        7 => [
            f32::MAX,
            f32::MIN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ][random.below(5)],
        8 => [1.0e-6, -1.0e-6, 0.5 / 65536.0, -0.5 / 65536.0, 0.0][random.below(5)],
        9 => between(random, -100_000.0, 100_000.0),
        _ => {
            let margin = (max - min).abs().max(1.0);
            between(random, min - margin, max + margin)
        }
    }
}

/// Random user coordinates for the axes of a font: known and unknown tags,
/// some given more than once.
fn random_settings(random: &mut Random, axes: &[([u8; 4], f32, f32, f32)]) -> Settings {
    (0..random.below(axes.len() + 4))
        .map(|_| {
            if !axes.is_empty() && random.below(5) != 0 {
                let (tag, min, default, max) = axes[random.below(axes.len())];
                (tag, user_value(random, Some((min, default, max))))
            } else {
                let tag = [*b"none", *b"wght", *b"\0\0\0\0", *b"\xFF\xFF\xFF\xFF"][random.below(4)];
                (tag, user_value(random, None))
            }
        })
        .collect()
}

#[test]
fn locations_normalize_as_with_skrifa() {
    let mut random = Random(0x94D0_49BB_1331_11EB);
    for (path, font) in VARIABLE_FONTS {
        println!("{path}");
        let raw = RawFont::new(font).unwrap();
        let ours = FontRef::new(font).unwrap();
        let axes = axes(&raw);
        for _ in 0..20_000 {
            let settings = random_settings(&mut random, &axes);
            location(&raw, &ours, &settings);
        }
    }
}

/// `font` with random bytes changed in the table directory and in the
/// tables of [`TABLES`], or cut short.
fn mutate(font: &[u8], random: &mut Random) -> Vec<u8> {
    let mut data = font.to_vec();
    if random.below(10) == 0 {
        data.truncate(random.below(data.len()));
        return data;
    }
    let ranges = table_ranges(font);
    let directory = 12 + 16 * ranges.len();
    let tables: Vec<_> = ranges
        .into_iter()
        .filter(|(tag, offset, length)| {
            TABLES.contains(&tag) && offset + length <= font.len() && *length > 0
        })
        .collect();
    for _ in 0..1 + random.below(4) {
        let position = match random.below(8) {
            0 => random.below(directory.min(data.len())),
            // The header of a table.
            1..=3 if !tables.is_empty() => {
                let (_, offset, length) = tables[random.below(tables.len())];
                offset + random.below(length.min(64))
            }
            _ if !tables.is_empty() => {
                let (_, offset, length) = tables[random.below(tables.len())];
                offset + random.below(length)
            }
            _ => random.below(data.len()),
        };
        if let Some(byte) = data.get_mut(position) {
            *byte = random.byte();
        }
    }
    data
}

/// Compares `rounds` mutations of each of `fonts`.
fn compare_mutated(fonts: &[(&str, &[u8])], rounds: usize, random: &mut Random) {
    for (path, font) in fonts {
        let raw = RawFont::new(font).unwrap();
        let axes = axes(&raw);
        for round in 0..rounds {
            let data = mutate(font, random);
            let mut settings = vec![Vec::new(), random_settings(random, &axes)];
            if let Some(&(tag, min, _, max)) = axes.get(random.below(axes.len())) {
                settings.push(vec![(tag, if random.below(2) == 0 { min } else { max })]);
            }
            println!("{path} round {round}");
            compare(&data, &settings, 64, random);
        }
    }
}

#[test]
fn mutated_variable_fonts_draw_and_measure_as_with_skrifa() {
    let mut random = Random(0x2545_F491_4F6C_DD1D);
    compare_mutated(&MUTATED_VARIABLE_FONTS, 1200, &mut random);
    let open_sans = fonts!["fixtures/fonts/OpenSans-Variable-Subset.ttf"];
    compare_mutated(&open_sans, 300, &mut random);
}

#[test]
fn mutated_static_fonts_draw_and_measure_as_with_skrifa() {
    compare_mutated(
        &MUTATED_STATIC_FONTS,
        3000,
        &mut Random(0xD6E8_FEB8_6659_FD93),
    );
}
