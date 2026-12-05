//! Visual regression (D-15): every corpus document in `fixtures/documents` is
//! rendered with the corpus fonts (`fixtures/fonts/corpus.json`: Noto Sans,
//! then the S6 script, emoji and variable fonts), rasterized with the
//! pure-Rust renderer hayro and compared with the approved baselines in
//! `tests/visual/<document>/page-<n>.png`.
//!
//! - Pages are rasterized at 1 px per point (72 dpi) on white and compared as
//!   RGB. hayro runs on the scalar SIMD level, so a PDF rasterizes to the same
//!   pixels on x86-64 and ARM64.
//! - A pixel differs when one channel differs by more than
//!   [`CHANNEL_TOLERANCE`]; a page fails when more than
//!   [`MAX_DIFFERENT_PIXELS`] pixels differ. Moved text, changed colors or a
//!   missing box exceed this by orders of magnitude.
//! - On failure, `actual.png`, `expected.png` and `diff.png` (differing
//!   pixels in red over the faded baseline) per failing page land in
//!   `core/target/tmp/visual/<document>/`.
//! - `RENTNERPDF_UPDATE_BASELINES=1` (`bun run test:visual:update`) writes new
//!   or changed baselines and removes stale ones instead of failing.
//! - Documents with more than [`FULL_PAGES`] pages (the 10,000-row data
//!   table) have baselines for the first two, the middle and the last two
//!   pages only; the snapshot suite hashes all of their pages.

mod common;

use std::io::Cursor;
use std::path::{Path, PathBuf};

use common::{CorpusDocument, corpus_documents, documents_engine};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{
    Level, Pixmap, RasterizerSettings, RenderContext, RenderSettings as RasterSettings, Resources,
    TargetInit,
};
use hayro::{RenderCache, RenderSettings, render_into};
use rentnerpdf::Engine;

/// Pixels per PDF point.
const SCALE: f32 = 1.0;
/// Largest per-channel difference (0–255) that still counts as equal.
const CHANNEL_TOLERANCE: u8 = 2;
/// Differing pixels a page may have before it fails.
const MAX_DIFFERENT_PIXELS: usize = 16;
const UPDATE_VARIABLE: &str = "RENTNERPDF_UPDATE_BASELINES";
/// Documents with more pages get baselines for selected pages only.
const FULL_PAGES: usize = 24;

/// The pages of a `count`-page document that have baselines (from 0).
fn selected_pages(count: usize) -> Vec<usize> {
    if count <= FULL_PAGES {
        return (0..count).collect();
    }
    let mut pages = vec![0, 1, count / 2, count - 2, count - 1];
    pages.dedup();
    pages
}

/// An RGB raster, 3 bytes per pixel, rows top to bottom.
#[derive(Debug, PartialEq, Eq)]
struct Raster {
    width: u32,
    height: u32,
    rgb: Vec<u8>,
}

impl Raster {
    fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        self.rgb.as_chunks::<3>().0[(y * self.width + x) as usize]
    }
}

#[test]
fn synthetic_faces_thicken_the_ink_and_slant_it_about_the_baseline() {
    let engine = common::engine();
    let paint = |synthesis, color| {
        let ir = format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":96,"height":96}},"style":{{"padding":16}},
                "children":[{{"t":"text","className":"font-bold italic","text":"H",
                "style":{{"fontSize":48,"fontSynthesis":"{synthesis}","color":"{color}"}}}}]}}]}}"#
        );
        let output = engine.render_detailed(ir.as_bytes()).expect("render");
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        rasterize(output.pdf).pop().expect("one page").1
    };
    let pixels = |page: &Raster, y| {
        (0..page.width)
            .filter(|&x| page.pixel(x, y)[0] < 128)
            .collect::<Vec<_>>()
    };
    let regular = paint("none", "#000");
    let bold = paint("weight", "#000");
    let italic = paint("style", "#000");
    let both = paint("weight style", "#000");
    let ink_count = |page: &Raster| {
        (0..page.height)
            .map(|y| pixels(page, y).len())
            .sum::<usize>()
    };
    assert!(ink_count(&bold) > ink_count(&regular));
    assert!(ink_count(&both) > ink_count(&italic));

    let ink_rows: Vec<_> = (0..regular.height)
        .filter(|&y| !pixels(&regular, y).is_empty())
        .collect();
    let top = ink_rows[2];
    let near_baseline = ink_rows[ink_rows.len() - 3];
    assert!(pixels(&italic, top)[0] >= pixels(&regular, top)[0] + 5);
    assert!(pixels(&italic, near_baseline)[0].abs_diff(pixels(&regular, near_baseline)[0]) <= 1);

    let translucent = paint("weight style", "#0008");
    let darkest = translucent.rgb.iter().min().copied().expect("pixels");
    assert!(
        (116..=122).contains(&darkest),
        "text opacity is applied once: {darkest}"
    );
}

#[test]
fn han_justification_moves_only_the_wrapped_lines_ink() {
    let engine = documents_engine();
    let paint = |alignment| {
        let ir = format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":120,"height":96}},"className":"p-[8pt]",
                "children":[{{"t":"text","lang":"zh-Hans","text":"中文没有空格每个",
                "className":"text-[24pt] leading-[32pt] {alignment}"}}]}}]}}"#
        );
        let output = engine.render_detailed(ir.as_bytes()).expect("render");
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        rasterize(output.pdf).pop().expect("one page").1
    };
    let natural = paint("text-start");
    let justified = paint("text-justify");
    let first_line_end = 40;
    let extent = |page: &Raster| {
        let mut ink =
            (0..page.width).filter(|&x| (0..first_line_end).any(|y| page.pixel(x, y)[0] < 128));
        let left = ink.next().expect("first line's ink");
        (left, ink.next_back().expect("first line's right edge"))
    };
    let (natural_left, natural_right) = extent(&natural);
    let (justified_left, justified_right) = extent(&justified);
    assert_eq!(natural_left, justified_left);
    assert!(justified_right >= natural_right + 7);
    let second_line = (first_line_end * natural.width * 3) as usize;
    assert_eq!(natural.rgb[second_line..], justified.rgb[second_line..]);
}

#[cfg(feature = "line-break-dictionaries")]
#[test]
fn thai_justification_moves_wrapped_ink_without_changing_the_last_line() {
    use rentnerpdf::text::ParagraphStyle;

    let engine = documents_engine();
    let style = ParagraphStyle {
        font_size: 24.0,
        language: Some("th".to_owned()),
        ..ParagraphStyle::default()
    };
    let first = "ภาษาไทยไม่มี";
    let natural = engine.layout_paragraph(first, &style).expect("layout");
    let width = natural.width().ceil() + 26.0;
    let paint = |alignment| {
        let ir = format!(
            r#"{{"v":1,"pages":[{{"size":{{"width":{width},"height":96}},"className":"p-[8pt]",
                "children":[{{"t":"text","lang":"th","text":"ภาษาไทยไม่มีการ",
                "className":"text-[24pt] leading-[32pt] {alignment}"}}]}}]}}"#
        );
        let output = engine.render_detailed(ir.as_bytes()).expect("render");
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        rasterize(output.pdf).pop().expect("one page").1
    };
    let natural = paint("text-start");
    let justified = paint("text-justify");
    let first_line_end = 40;
    let extent = |page: &Raster| {
        let mut ink =
            (0..page.width).filter(|&x| (0..first_line_end).any(|y| page.pixel(x, y)[0] < 128));
        let left = ink.next().expect("first line's ink");
        (left, ink.next_back().expect("first line's right edge"))
    };
    let (natural_left, natural_right) = extent(&natural);
    let (justified_left, justified_right) = extent(&justified);
    assert_eq!(natural_left, justified_left);
    assert!(justified_right >= natural_right + 8);
    let second_line = (first_line_end * natural.width * 3) as usize;
    assert_eq!(natural.rgb[second_line..], justified.rgb[second_line..]);
}

#[test]
fn mixed_direction_bands_paint_in_the_mirrored_content_area() {
    let engine = documents_engine();
    let pdf = engine
        .render(&common::fixture("text/bidi-bands.json"))
        .expect("render");
    let pages = rasterize(pdf);
    assert_eq!(pages.len(), 2);
    let first = &pages[0].1;
    let second = &pages[1].1;
    assert_eq!(first.pixel(151, 34), [0xdb, 0xea, 0xfe]);
    assert_eq!(first.pixel(29, 66), [255, 255, 255]);
    assert_eq!(second.pixel(13, 9), [0xfe, 0xf3, 0xc7]);
    assert_eq!(second.pixel(90, 31), [0xdc, 0xfc, 0xe7]);
    assert_eq!(second.pixel(193, 31), [255, 255, 255]);

    // Each script has visible ink inside its expected part of the RTL line.
    for mut columns in [96..133, 138..161, 166..191] {
        assert!(columns.any(|x| {
            (32..47).any(|y| second.pixel(x, y).into_iter().all(|channel| channel < 64))
        }));
    }
}

#[test]
fn cjk_language_and_variation_selectors_paint_distinct_forms() {
    let pdf = common::cjk_engine()
        .render(&common::fixture("text/cjk-variants.json"))
        .expect("render");
    let pages = rasterize(pdf);
    assert_eq!(pages.len(), 1);
    let page = &pages[0].1;
    let row = |index: u32| {
        let top = 8 + 28 * index;
        let pixels: Vec<_> = (top..top + 28)
            .flat_map(|y| (8..80).map(move |x| page.pixel(x, y)))
            .collect();
        assert!(pixels.contains(&[0, 0, 0]), "row {index} has glyph ink");
        pixels
    };
    assert_ne!(row(0), row(1), "language selects local glyphs");
    assert_ne!(row(2), row(3), "an ideograph with two variant forms");
    assert_ne!(row(3), row(4), "fallback differs from the base font");
}

#[test]
fn vertical_svg_paints_and_extracts_japanese_columns() {
    let output = common::cjk_engine()
        .render_detailed(
            rentnerpdf::RenderInput::new(
                br#"{"v":1,"pages":[{"size":{"width":100,"height":64},"style":{"padding":0},
                    "children":[{"t":"svg","asset":0,"style":{"width":100,"height":64}}]}]}"#,
            )
            .with_assets(vec![common::fixture("text/vertical-cjk.svg")]),
        )
        .expect("vertical SVG");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    let text = common::extract::lines(&output.pdf).join("");
    assert_eq!(text.split_whitespace().collect::<String>(), "漢字骨字");

    let pages = rasterize(output.pdf);
    assert_eq!(pages.len(), 1);
    let page = &pages[0].1;
    let ink = |x: std::ops::Range<u32>, y: std::ops::Range<u32>, color: usize| {
        y.flat_map(|row| x.clone().map(move |column| page.pixel(column, row)))
            .filter(|pixel| pixel[color] < 224 && pixel[1] < 128 && pixel[color] > pixel[2 - color])
            .count()
    };
    for rows in [9..28, 29..48] {
        assert!(ink(64..84, rows.clone(), 0) > 20, "right column {rows:?}");
        assert!(ink(22..42, rows.clone(), 2) > 20, "left column {rows:?}");
    }
}

#[test]
fn script_fallback_paints_localized_han_and_the_configured_latin_family() {
    let document = common::fixture("text/script-font-fallback.json");
    let options = common::script_fallback_options();
    let render = |options| {
        let engine = Engine::new(options).expect("engine");
        rasterize(engine.render(document.as_slice()).expect("render"))
    };
    let configured = render(options.clone());
    let defaults = render(rentnerpdf::EngineOptions {
        font_fallback: Vec::new(),
        ..options
    });
    assert_eq!(configured.len(), 1);
    let pixels = |page: &Raster, row: u32, x: std::ops::Range<u32>| {
        let top = 8 + row * 36;
        let ink: Vec<_> = (top..top + 36)
            .flat_map(|y| x.clone().map(move |x| page.pixel(x, y)))
            .collect();
        assert!(ink.contains(&[0, 0, 0]), "row {row} has ink");
        ink
    };
    let page = &configured[0].1;
    let japanese = pixels(page, 0, 65..144);
    assert!(
        japanese != pixels(page, 1, 65..144),
        "Chinese inherits the view language"
    );
    assert!(
        japanese == pixels(page, 2, 65..144),
        "a text language overrides its view"
    );
    assert!(
        pixels(page, 0, 8..49) != pixels(&defaults[0].1, 0, 8..49),
        "different Latin glyphs"
    );
}

#[test]
fn sbix_fallback_paints_both_emoji_in_color() {
    check_emoji_color(&common::color_fallback_engine());
}

#[test]
fn opentype_svg_paints_both_emoji_in_color() {
    check_emoji_color(&common::svg_glyph_engine());
}

fn check_emoji_color(engine: &Engine) {
    let pdf = engine
        .render(&common::fixture("text/emoji-color-fallback.json"))
        .expect("render");
    let pages = rasterize(pdf);
    assert_eq!(pages.len(), 1);
    let page = &pages[0].1;
    for mut rows in [8..40, 40..72] {
        assert!(rows.any(|y| (8..152).any(|x| {
            let [r, g, b] = page.pixel(x, y);
            r.abs_diff(g).max(g.abs_diff(b)) > 32
        })));
    }
}

/// Rasterizes the [`selected_pages`] of `pdf`, with their indices.
fn rasterize(pdf: Vec<u8>) -> Vec<(usize, Raster)> {
    let pdf = Pdf::new(pdf).expect("hayro parses the PDF");
    let cache = RenderCache::new();
    let interpreter = InterpreterSettings::default();
    let settings = RenderSettings::default();
    let pages = pdf.pages();
    selected_pages(pages.len())
        .into_iter()
        .filter_map(|index| Some((index, pages.get(index)?)))
        .map(|(index, page)| {
            let (width, height) = page.render_dimensions();
            let width = (width * SCALE).round() as u16;
            let height = (height * SCALE).round() as u16;
            let mut context = RenderContext::new_with(
                width,
                height,
                RasterSettings {
                    level: Level::fallback(),
                    num_threads: 0,
                },
            );
            let transform =
                Affine::scale(f64::from(SCALE)) * page.initial_transform(true).to_kurbo();
            render_into(
                page,
                &cache,
                &interpreter,
                &settings,
                &mut context,
                transform,
            );
            context.flush();
            let mut pixmap = Pixmap::new(width, height);
            context.render_with(
                &mut pixmap,
                &mut Resources::default(),
                RasterizerSettings {
                    target_init: TargetInit::Clear(WHITE),
                    ..RasterizerSettings::default()
                },
            );
            // Opaque white background: premultiplied equals straight RGB.
            let (pixels, _) = pixmap.data_as_u8_slice().as_chunks::<4>();
            let rgb = pixels.iter().flat_map(|&[r, g, b, _]| [r, g, b]).collect();
            let raster = Raster {
                width: u32::from(width),
                height: u32::from(height),
                rgb,
            };
            (index, raster)
        })
        .collect()
}

fn encode_png(raster: &Raster) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, raster.width, raster.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().expect("PNG header");
    writer.write_image_data(&raster.rgb).expect("PNG data");
    writer.finish().expect("PNG end");
    bytes
}

fn decode_png(bytes: Vec<u8>) -> Result<Raster, String> {
    let mut reader = png::Decoder::new(Cursor::new(bytes))
        .read_info()
        .map_err(|error| error.to_string())?;
    if reader.output_color_type() != (png::ColorType::Rgb, png::BitDepth::Eight) {
        return Err(format!(
            "baseline is {:?}, expected 8-bit RGB",
            reader.output_color_type()
        ));
    }
    let size = reader
        .output_buffer_size()
        .ok_or("baseline too large to decode")?;
    let mut rgb = vec![0; size];
    let info = reader
        .next_frame(&mut rgb)
        .map_err(|error| error.to_string())?;
    rgb.truncate(info.buffer_size());
    Ok(Raster {
        width: info.width,
        height: info.height,
        rgb,
    })
}

/// Indices of pixels that differ beyond the tolerance; `None` when the sizes differ.
fn different_pixels(expected: &Raster, actual: &Raster) -> Option<Vec<usize>> {
    if (expected.width, expected.height) != (actual.width, actual.height) {
        return None;
    }
    let (expected, _) = expected.rgb.as_chunks::<3>();
    let (actual, _) = actual.rgb.as_chunks::<3>();
    Some(
        expected
            .iter()
            .zip(actual)
            .enumerate()
            .filter(|(_, (a, b))| {
                a.iter()
                    .zip(b.iter())
                    .any(|(a, b)| a.abs_diff(*b) > CHANNEL_TOLERANCE)
            })
            .map(|(index, _)| index)
            .collect(),
    )
}

/// The baseline faded to a quarter of its contrast, differing pixels in red.
fn diff_image(expected: &Raster, pixels: &[usize]) -> Raster {
    let mut rgb: Vec<u8> = expected
        .rgb
        .iter()
        .map(|value| 255 - (255 - value) / 4)
        .collect();
    for &index in pixels {
        rgb[index * 3..index * 3 + 3].copy_from_slice(&[255, 0, 0]);
    }
    Raster {
        width: expected.width,
        height: expected.height,
        rgb,
    }
}

fn baselines() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/visual")
}

fn page_file(page: usize) -> String {
    format!("page-{}.png", page + 1)
}

fn write(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .unwrap_or_else(|error| panic!("create {}: {error}", parent.display()));
    }
    std::fs::write(path, bytes).unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
}

/// Baseline files of a document that do not belong to one of its `pages`.
fn stale_pages(directory: &Path, pages: &[usize]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let expected: Vec<String> = pages.iter().copied().map(page_file).collect();
    let mut stale: Vec<PathBuf> = entries
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_none_or(|name| !expected.iter().any(|file| file == name))
        })
        .collect();
    stale.sort();
    stale
}

/// Compares (or, in update mode, writes) the baselines of one document; returns the failures.
fn check_document(engine: &Engine, document: &CorpusDocument, update: bool) -> Vec<String> {
    let pdf = engine
        .render(document.input())
        .unwrap_or_else(|error| panic!("{} does not render: {error}", document.name));
    let pages = rasterize(pdf);
    let directory = baselines().join(&document.name);
    let output = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("visual")
        .join(&document.name);
    let mut failures = Vec::new();
    for (index, actual) in &pages {
        let index = *index;
        let baseline = directory.join(page_file(index));
        let expected = std::fs::read(&baseline)
            .map_err(|error| error.to_string())
            .and_then(decode_png);
        let pixels = match &expected {
            Ok(expected) => different_pixels(expected, actual),
            Err(_) => None,
        };
        if pixels
            .as_ref()
            .is_some_and(|pixels| pixels.len() <= MAX_DIFFERENT_PIXELS)
        {
            continue;
        }
        if update {
            write(&baseline, &encode_png(actual));
            continue;
        }
        let label = format!("{} page {}", document.name, index + 1);
        let stem = format!("page-{}", index + 1);
        write(
            &output.join(format!("{stem}.actual.png")),
            &encode_png(actual),
        );
        match (&expected, pixels) {
            (Err(error), _) => failures.push(format!(
                "{label}: no usable baseline at {} ({error})",
                baseline.display()
            )),
            (Ok(expected), None) => failures.push(format!(
                "{label}: size {}×{} px, baseline {}×{} px",
                actual.width, actual.height, expected.width, expected.height
            )),
            (Ok(expected), Some(pixels)) => {
                write(
                    &output.join(format!("{stem}.expected.png")),
                    &encode_png(expected),
                );
                write(
                    &output.join(format!("{stem}.diff.png")),
                    &encode_png(&diff_image(expected, &pixels)),
                );
                failures.push(format!(
                    "{label}: {} pixels differ (allowed {MAX_DIFFERENT_PIXELS}); see {}",
                    pixels.len(),
                    output.display()
                ));
            }
        }
    }
    let indices: Vec<usize> = pages.iter().map(|(index, _)| *index).collect();
    for stale in stale_pages(&directory, &indices) {
        if update {
            std::fs::remove_file(&stale)
                .unwrap_or_else(|error| panic!("remove {}: {error}", stale.display()));
        } else {
            failures.push(format!(
                "{}: stale baseline {}",
                document.name,
                stale.display()
            ));
        }
    }
    failures
}

#[test]
fn corpus_pages_match_the_baselines() {
    let update = std::env::var_os(UPDATE_VARIABLE).is_some_and(|value| value == "1");
    let documents = corpus_documents();
    let engine = documents_engine();
    let mut failures: Vec<String> = std::thread::scope(|scope| {
        let handles: Vec<_> = documents
            .iter()
            .map(|document| scope.spawn(|| check_document(&engine, document, update)))
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("visual check thread"))
            .collect()
    });

    let names: Vec<&str> = documents
        .iter()
        .map(|document| document.name.as_str())
        .collect();
    let entries = std::fs::read_dir(baselines()).map_or_else(
        |_| Vec::new(),
        |entries| {
            entries
                .map(|entry| entry.expect("directory entry").path())
                .collect()
        },
    );
    for path in entries {
        let known = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| names.contains(&name));
        if known {
            continue;
        }
        if update {
            std::fs::remove_dir_all(&path)
                .unwrap_or_else(|error| panic!("remove {}: {error}", path.display()));
        } else {
            failures.push(format!("stale baselines at {}", path.display()));
        }
    }

    assert!(
        failures.is_empty(),
        "visual regression:\n  {}\nIf the change is intended, run `bun run test:visual:update` \
         (or set {UPDATE_VARIABLE}=1) and commit the new baselines.",
        failures.join("\n  ")
    );
}

#[test]
fn rasterizing_is_repeatable() {
    let documents = corpus_documents();
    let document = documents
        .iter()
        .find(|document| document.name == "din5008-letter")
        .expect("the letter is part of the corpus");
    let pdf = documents_engine()
        .render(document.input())
        .expect("renders");
    assert_eq!(rasterize(pdf.clone()), rasterize(pdf));
}
