//! Shaping correctness on the typography corpus, for both variants.

use std::sync::OnceLock;

use text_stack::corpus::{SAMPLES, Sample};
use text_stack::fonts::{EMOJI, FontLibrary, SANS};
use text_stack::model::{FontId, ParagraphShaper, ParagraphStyle, ShapedParagraph};
use text_stack::own_variant::OwnShaper;
use text_stack::parley_variant::ParleyShaper;
use text_stack::{Breaker, LaidOut, lay_out};

fn library() -> &'static FontLibrary {
    static LIBRARY: OnceLock<FontLibrary> = OnceLock::new();
    LIBRARY.get_or_init(|| FontLibrary::load_default().unwrap_or_else(|error| panic!("{error}")))
}

fn shapers() -> [Box<dyn ParagraphShaper>; 2] {
    [
        Box::new(ParleyShaper::new(library())),
        Box::new(OwnShaper::new(library())),
    ]
}

fn sample(name: &str) -> &'static Sample {
    SAMPLES
        .iter()
        .find(|sample| sample.name == name)
        .unwrap_or_else(|| panic!("unknown sample {name}"))
}

/// Lays out a corpus sample with both variants.
fn lay_out_sample(name: &str) -> Vec<(&'static str, LaidOut)> {
    let sample = sample(name);
    let stack = sample.font_stack();
    let style = sample.style(&stack);
    shapers()
        .into_iter()
        .map(|mut shaper| {
            let laid_out = lay_out(
                shaper.as_mut(),
                sample.text,
                &style,
                sample.width,
                Breaker::Greedy,
            );
            (shaper.name(), laid_out)
        })
        .collect()
}

/// Shapes free text with a given font stack, with both variants.
fn shape_text(
    text: &str,
    stack: &[FontId],
    language: &str,
) -> Vec<(&'static str, ShapedParagraph)> {
    let style = ParagraphStyle {
        font_size: 12.0,
        fonts: stack,
        emoji_font: Some(EMOJI),
        language,
        rtl: None,
    };
    shapers()
        .into_iter()
        .map(|mut shaper| (shaper.name(), shaper.shape(text, &style)))
        .collect()
}

fn cluster_with_text<'a>(
    paragraph: &'a ShapedParagraph,
    text: &str,
) -> Vec<&'a text_stack::model::Cluster> {
    paragraph
        .clusters
        .iter()
        .filter(|cluster| &paragraph.text[cluster.text.clone()] == text)
        .collect()
}

fn glyph_ids(paragraph: &ShapedParagraph) -> Vec<u32> {
    paragraph
        .clusters
        .iter()
        .flat_map(|cluster| {
            paragraph
                .cluster_glyphs(cluster)
                .iter()
                .map(|glyph| glyph.id)
        })
        .collect()
}

fn line_starts(laid_out: &LaidOut) -> Vec<usize> {
    laid_out
        .lines
        .iter()
        .map(|line| laid_out.paragraph.clusters[line.line.start].text.start)
        .collect()
}

#[test]
fn clusters_tile_the_text_for_every_sample_and_variant() {
    for sample in &SAMPLES {
        for (variant, laid_out) in lay_out_sample(sample.name) {
            laid_out
                .paragraph
                .validate()
                .unwrap_or_else(|error| panic!("{} / {variant}: {error}", sample.name));
        }
    }
}

#[test]
fn variants_agree_on_glyphs_widths_and_line_breaks() {
    for sample in &SAMPLES {
        let results = lay_out_sample(sample.name);
        let (c, b) = (&results[0].1, &results[1].1);
        assert_eq!(
            glyph_ids(&c.paragraph),
            glyph_ids(&b.paragraph),
            "{}",
            sample.name
        );
        let width = |p: &ShapedParagraph| p.width(0..p.clusters.len());
        assert!(
            (width(&c.paragraph) - width(&b.paragraph)).abs() < 0.01,
            "{}: widths differ",
            sample.name
        );
        assert_eq!(line_starts(c), line_starts(b), "{}", sample.name);
    }
}

#[test]
fn latin_ligatures_form_single_glyph_clusters() {
    for (variant, laid_out) in lay_out_sample("latin-ligatures-kerning") {
        let paragraph = &laid_out.paragraph;
        for ligature in ["ffi", "ffl", "ff", "fi"] {
            let clusters = cluster_with_text(paragraph, ligature);
            assert!(!clusters.is_empty(), "{variant}: no {ligature} cluster");
            assert!(
                clusters.iter().all(|cluster| cluster.glyphs.len() == 1),
                "{variant}: {ligature} is not one glyph"
            );
        }
    }
}

#[test]
fn latin_kerning_tightens_pairs() {
    let alone = shape_text("A", &[text_stack::fonts::SERIF], "en");
    let pair = shape_text("AV", &[text_stack::fonts::SERIF], "en");
    for ((variant, alone), (_, pair)) in alone.iter().zip(&pair) {
        let a_alone = alone.clusters[0].advance;
        let a_kerned = pair.clusters[0].advance;
        assert!(a_kerned < a_alone - 0.1, "{variant}: AV is not kerned");
    }
}

#[test]
fn arabic_is_rtl_and_joins_contextually() {
    for (variant, paragraph) in shape_text("بببب", &[text_stack::fonts::ARABIC], "ar") {
        assert_eq!(paragraph.base_level, 1, "{variant}");
        let ids = glyph_ids(&paragraph);
        // Initial, medial and final forms are different glyphs.
        assert!(
            ids[0] != ids[1] && ids[1] != ids[3],
            "{variant}: no joining forms {ids:?}"
        );
    }
    for (variant, laid_out) in lay_out_sample("arabic") {
        let paragraph = &laid_out.paragraph;
        assert_eq!(paragraph.base_level, 1, "{variant}");
        for run in &paragraph.runs {
            let text = &paragraph.text[paragraph.clusters[run.clusters.start].text.start
                ..paragraph.clusters[run.clusters.end - 1].text.end];
            if text.chars().any(|c| c.is_ascii_alphanumeric()) {
                assert_eq!(run.level % 2, 0, "{variant}: {text:?} must be LTR");
            }
        }
    }
}

#[test]
fn hebrew_paragraph_starts_at_the_right_edge() {
    for (variant, laid_out) in lay_out_sample("hebrew-mixed") {
        let paragraph = &laid_out.paragraph;
        assert_eq!(paragraph.base_level, 1, "{variant}");
        let first_line = &laid_out.lines[0];
        let visual = first_line.visual_clusters(paragraph);
        let (rightmost, _) = visual.last().copied().unwrap_or_default();
        assert_eq!(
            rightmost, 0,
            "{variant}: first logical cluster is not rightmost"
        );
    }
}

#[test]
fn rtl_phrase_inside_ltr_text_is_reversed() {
    for (variant, laid_out) in lay_out_sample("bidi-in-ltr") {
        let paragraph = &laid_out.paragraph;
        assert_eq!(paragraph.base_level, 0, "{variant}");
        let first_word = paragraph.text.find("مرحبا").unwrap_or_default();
        let second_word = paragraph.text.find("بالعالم").unwrap_or_default();
        let x_of = |byte: usize| {
            laid_out.lines.iter().find_map(|line| {
                line.visual_clusters(paragraph)
                    .into_iter()
                    .find(|&(index, _)| paragraph.clusters[index].text.contains(&byte))
                    .map(|(_, x)| x)
            })
        };
        let (first, second) = (x_of(first_word), x_of(second_word));
        assert!(
            first.is_some() && second.is_some() && second < first,
            "{variant}: second Arabic word must be left of the first"
        );
    }
}

#[test]
fn devanagari_forms_conjuncts_and_reorders_matras() {
    for (variant, paragraph) in shape_text("क्ष", &[text_stack::fonts::DEVANAGARI], "hi") {
        assert_eq!(
            paragraph.glyphs.len(),
            1,
            "{variant}: क्ष is not one conjunct glyph"
        );
    }
    let ka = shape_text("क", &[text_stack::fonts::DEVANAGARI], "hi");
    let ki = shape_text("कि", &[text_stack::fonts::DEVANAGARI], "hi");
    for ((variant, ka), (_, ki)) in ka.iter().zip(&ki) {
        let paint: Vec<u32> = ki.glyphs.iter().map(|glyph| glyph.id).collect();
        assert_eq!(paint.len(), 2, "{variant}");
        assert_eq!(
            paint[1], ka.glyphs[0].id,
            "{variant}: i-matra must be painted first"
        );
    }
}

#[test]
fn thai_breaks_between_words_without_spaces() {
    for (variant, laid_out) in lay_out_sample("thai") {
        let paragraph = &laid_out.paragraph;
        let opportunities = paragraph.clusters.iter().filter(|c| c.break_before).count();
        assert!(
            opportunities >= 10,
            "{variant}: only {opportunities} break opportunities"
        );
        assert!(laid_out.lines.len() > 1, "{variant}");
        for line in &laid_out.lines[1..] {
            let first = paragraph.text[paragraph.clusters[line.line.start].text.clone()]
                .chars()
                .next()
                .unwrap_or_default();
            assert!(
                !matches!(first, '\u{0E31}' | '\u{0E34}'..='\u{0E3A}' | '\u{0E47}'..='\u{0E4E}'),
                "{variant}: line starts with a combining mark"
            );
        }
    }
}

#[test]
fn cjk_lines_never_start_with_closing_punctuation() {
    for (variant, laid_out) in lay_out_sample("cjk") {
        let paragraph = &laid_out.paragraph;
        assert!(laid_out.lines.len() > 2, "{variant}");
        for line in &laid_out.lines {
            let first = &paragraph.text[paragraph.clusters[line.line.start].text.clone()];
            assert!(
                !["，", "。", "、"].contains(&first),
                "{variant}: line starts with {first}"
            );
        }
    }
}

#[test]
fn emoji_sequences_are_single_color_glyphs() {
    for (variant, laid_out) in lay_out_sample("emoji") {
        let paragraph = &laid_out.paragraph;
        for emoji in [
            "👨\u{200D}👩\u{200D}👧",
            "🇩🇪",
            "👍🏽",
            "❤\u{FE0F}",
            "1\u{FE0F}\u{20E3}",
        ] {
            let clusters = cluster_with_text(paragraph, emoji);
            assert_eq!(clusters.len(), 1, "{variant}: {emoji:?} is not one cluster");
            let cluster = clusters[0];
            assert_eq!(
                cluster.glyphs.len(),
                1,
                "{variant}: {emoji:?} is not one glyph"
            );
            assert_eq!(
                paragraph.runs[cluster.run].font, EMOJI,
                "{variant}: {emoji:?} is not in the emoji font"
            );
        }
        // Plain text stays in the primary font.
        let status = cluster_with_text(paragraph, "S");
        assert_eq!(paragraph.runs[status[0].run].font, SANS, "{variant}");
    }
}

#[test]
fn krilla_accepts_runs_from_both_variants() {
    use text_stack::pdf::{PdfFonts, draw_paragraph, render_pages};
    let fonts = PdfFonts::new(library()).unwrap_or_else(|error| panic!("{error}"));
    let laid_out: Vec<_> = SAMPLES
        .iter()
        .flat_map(|sample| {
            lay_out_sample(sample.name)
                .into_iter()
                .map(move |(_, l)| (sample, l))
        })
        .collect();
    let pdf = render_pages(1, |_, surface| {
        let mut y = 20.0;
        for (sample, result) in &laid_out {
            y += draw_paragraph(
                surface,
                &fonts,
                &result.paragraph,
                &result.lines,
                (20.0, y),
                sample.width,
            );
        }
    })
    .unwrap_or_else(|error| panic!("{error}"));
    assert!(pdf.starts_with(b"%PDF-"));
    assert!(pdf.len() > 10_000);
}
