use rentnerpdf::ir::{OverflowWrap, WordBreak};
use rentnerpdf::text::{LineHeight, Paragraph, ParagraphStyle, TextAlign};

use crate::common::{engine, line_text, page_contents};
use crate::support::{layout, width};

fn texts(paragraph: &Paragraph) -> Vec<&str> {
    paragraph
        .lines()
        .iter()
        .map(|line| line_text(paragraph, line))
        .collect()
}

const LOREM: &str = "Sehr geehrte Damen und Herren, anbei erhalten Sie die Rechnung für unsere \
    Lieferungen im November. Bitte überweisen Sie den Betrag innerhalb von 14 Tagen auf das \
    unten genannte Konto. Bei Fragen stehen wir Ihnen jederzeit gerne zur Verfügung.";

/// Width of the clusters `start..end` including spaces.
fn advance(paragraph: &Paragraph, clusters: std::ops::Range<usize>) -> f32 {
    paragraph.clusters()[clusters]
        .iter()
        .map(|cluster| cluster.advance())
        .sum()
}

#[test]
fn lines_wrap_at_spaces_within_the_width() {
    let paragraph = layout(LOREM, &width(180.0));
    let lines = paragraph.lines();
    assert!(lines.len() > 3, "{} lines", lines.len());
    for line in lines {
        assert!(
            line.width() <= 180.0 + 1e-3,
            "line too wide: {}",
            line.width()
        );
    }
    // Lines tile the text and every line but the last ends at a space.
    let mut end = 0;
    for line in lines {
        assert_eq!(line.text().start, end);
        end = line.text().end;
    }
    assert_eq!(end, paragraph.text().len());
    for line in &lines[..lines.len() - 1] {
        assert!(paragraph.text()[line.text()].ends_with(' '));
    }
}

#[test]
fn greedy_lines_take_every_word_that_fits() {
    let paragraph = layout(LOREM, &width(180.0));
    let lines = paragraph.lines();
    for pair in lines.windows(2) {
        let (line, next) = (&pair[0], &pair[1]);
        // The next line's first word, without its trailing space.
        let word_end = next
            .clusters()
            .find(|&index| paragraph.clusters()[index].is_hanging())
            .unwrap_or(next.clusters().end);
        let with_word = advance(&paragraph, line.clusters())
            + advance(&paragraph, next.clusters().start..word_end);
        assert!(
            with_word > 180.0,
            "{:?} fits on {:?}",
            line_text(&paragraph, next),
            line_text(&paragraph, line)
        );
    }
}

#[test]
fn an_overlong_word_overflows_its_own_line() {
    let paragraph = layout("Die Donaudampfschifffahrtsgesellschaft fährt", &width(60.0));
    let texts: Vec<&str> = paragraph
        .lines()
        .iter()
        .map(|line| line_text(&paragraph, line))
        .collect();
    assert_eq!(
        texts,
        ["Die", "Donaudampfschifffahrtsgesellschaft", "fährt"]
    );
    assert!(paragraph.lines()[1].width() > 60.0);
    assert_eq!(paragraph.width(), paragraph.lines()[1].width());
}

#[test]
fn emergency_wrapping_preserves_words_that_fit_on_the_next_line() {
    let text = "aa bbbb";
    let max_width = layout("bbbb", &ParagraphStyle::default()).width() + 0.1;
    for overflow_wrap in [OverflowWrap::BreakWord, OverflowWrap::Anywhere] {
        let paragraph = layout(
            text,
            &ParagraphStyle {
                overflow_wrap,
                ..width(max_width)
            },
        );
        assert_eq!(texts(&paragraph), ["aa", "bbbb"], "{overflow_wrap:?}");
    }
    let break_all = layout(
        text,
        &ParagraphStyle {
            word_break: WordBreak::BreakAll,
            ..width(max_width)
        },
    );
    let first = line_text(&break_all, &break_all.lines()[0]);
    assert!(first.starts_with("aa b"), "{first:?}");
}

#[test]
fn emergency_wrapping_checks_fitting_words_with_negative_tracking() {
    let style = ParagraphStyle {
        overflow_wrap: OverflowWrap::Anywhere,
        letter_spacing: -4.0,
        ..width(6.0)
    };
    let paragraph = layout("Wiiii", &style);
    assert_eq!(texts(&paragraph), ["Wiiii"]);
    assert!(paragraph.width() <= 6.001);
}

#[test]
fn word_breaking_keeps_combining_marks_with_their_base_letter() {
    let grapheme = "q\u{301}";
    let text = grapheme.repeat(4);
    let narrow = width(layout(grapheme, &ParagraphStyle::default()).width() + 0.1);
    for style in [
        ParagraphStyle {
            word_break: WordBreak::BreakAll,
            ..narrow.clone()
        },
        ParagraphStyle {
            overflow_wrap: OverflowWrap::Anywhere,
            ..narrow.clone()
        },
        ParagraphStyle {
            overflow_wrap: OverflowWrap::BreakWord,
            ..narrow
        },
    ] {
        let paragraph = layout(&text, &style);
        assert_eq!(texts(&paragraph), [grapheme; 4], "{style:?}");
    }
}

#[test]
fn overwide_graphemes_do_not_leave_a_line_of_hanging_space() {
    let narrow = width(layout("W", &ParagraphStyle::default()).width() - 0.1);
    for (word_break, overflow_wrap) in [
        (WordBreak::Normal, OverflowWrap::BreakWord),
        (WordBreak::Normal, OverflowWrap::Anywhere),
        (WordBreak::BreakAll, OverflowWrap::Normal),
    ] {
        let style = ParagraphStyle {
            word_break,
            overflow_wrap,
            ..narrow.clone()
        };
        let paragraph = layout("W W", &style);
        assert_eq!(texts(&paragraph), ["W", "W"], "{style:?}");
    }
}

#[test]
fn emergency_wrapping_retains_a_ligature_until_it_needs_to_break() {
    let natural = layout("ffi", &ParagraphStyle::default());
    let narrow_width = layout("f", &ParagraphStyle::default())
        .width()
        .max(layout("i", &ParagraphStyle::default()).width())
        + 0.1;
    assert!(natural.glyphs().len() < 3);
    assert!(narrow_width < natural.width());
    for overflow_wrap in [OverflowWrap::BreakWord, OverflowWrap::Anywhere] {
        let style = ParagraphStyle {
            overflow_wrap,
            ..width(natural.width() + 0.1)
        };
        let unwrapped = layout("ffi", &style);
        assert_eq!(texts(&unwrapped), ["ffi"]);
        assert_eq!(unwrapped.glyphs(), natural.glyphs(), "{overflow_wrap:?}");

        let wrapped = layout(
            "ffi",
            &ParagraphStyle {
                max_width: narrow_width,
                ..style
            },
        );
        assert_eq!(texts(&wrapped), ["f", "f", "i"], "{overflow_wrap:?}");
        assert!(wrapped.width() <= narrow_width + 1e-3);

        let short_ligature = layout("ff", &ParagraphStyle::default());
        let mixed = layout(
            "ff\nffi",
            &ParagraphStyle {
                overflow_wrap,
                ..width(short_ligature.width() + 0.1)
            },
        );
        assert!(mixed.lines().len() > 2);
        assert_eq!(texts(&mixed)[0], "ff");
        assert_eq!(
            &mixed.glyphs()[..short_ligature.glyphs().len()],
            short_ligature.glyphs()
        );
    }
}

#[test]
fn word_breaking_fits_long_tokens_in_the_available_width() {
    for (word_break, overflow_wrap) in [
        (WordBreak::BreakAll, OverflowWrap::Normal),
        (WordBreak::Normal, OverflowWrap::BreakWord),
        (WordBreak::Normal, OverflowWrap::Anywhere),
    ] {
        let style = ParagraphStyle {
            word_break,
            overflow_wrap,
            ..width(48.0)
        };
        let paragraph = layout(
            "https://example.com/averylongpathwithoutanyseparators",
            &style,
        );
        assert!(paragraph.lines().len() > 1);
        assert!(
            paragraph.width() <= 48.001,
            "{word_break:?} {overflow_wrap:?}: {paragraph:?}"
        );
    }
}

#[test]
fn without_a_width_only_forced_breaks_wrap() {
    let paragraph = layout(LOREM, &ParagraphStyle::default());
    assert_eq!(paragraph.lines().len(), 1);
    assert!(paragraph.width() > 500.0);
}

#[test]
fn line_boxes_use_css_half_leading() {
    let paragraph = layout(LOREM, &width(180.0));
    // Noto Sans: hhea ascender 1069, descender −293 per 1000 units.
    let (ascent, descent) = (1.069 * 12.0, 0.293 * 12.0);
    let half_leading = (18.0 - (ascent + descent)) / 2.0;
    let mut top = 0.0;
    for line in paragraph.lines() {
        assert!((line.height() - 18.0).abs() < 1e-4);
        assert!((line.baseline() - (half_leading + ascent)).abs() < 1e-4);
        assert!((line.top() - top).abs() < 1e-3);
        top += line.height();
    }
    assert!((paragraph.height() - top).abs() < 1e-3);
}

#[test]
fn line_height_accepts_factors_and_points() {
    let points = ParagraphStyle {
        line_height: LineHeight::Points(20.0),
        ..width(180.0)
    };
    let factor = ParagraphStyle {
        line_height: LineHeight::Factor(1.0),
        font_size: 10.0,
        ..width(180.0)
    };
    assert!(
        layout(LOREM, &points)
            .lines()
            .iter()
            .all(|line| line.height() == 20.0)
    );
    assert!(
        layout(LOREM, &factor)
            .lines()
            .iter()
            .all(|line| (line.height() - 10.0).abs() < 1e-4)
    );
}

#[test]
fn alignment_places_each_line_in_the_width() {
    let text = "Kurz\nEine etwas längere Zeile";
    let start = layout(text, &width(300.0));
    for (align, expected) in [
        (TextAlign::Start, 0.0),
        (TextAlign::Left, 0.0),
        (TextAlign::End, 1.0),
        (TextAlign::Right, 1.0),
        (TextAlign::Center, 0.5),
    ] {
        let style = ParagraphStyle {
            text_align: align,
            ..width(300.0)
        };
        let paragraph = layout(text, &style);
        for (line, reference) in paragraph.lines().iter().zip(start.lines()) {
            let free = 300.0 - reference.width();
            assert!(
                (line.x() - free * expected).abs() < 1e-3,
                "{align:?}: x = {}",
                line.x()
            );
        }
    }
}

#[test]
fn kerning_and_ligatures_shape_clusters() {
    let style = ParagraphStyle::default();
    let pair = layout("AV", &style).width();
    let single = layout("A", &style).width() + layout("V", &style).width();
    assert!(pair < single, "AV is kerned: {pair} < {single}");

    let paragraph = layout("affair", &style);
    let ff = paragraph
        .clusters()
        .iter()
        .find(|cluster| &paragraph.text()[cluster.text()] == "ff")
        .expect("the ff ligature is one cluster");
    assert_eq!(paragraph.cluster_glyphs(ff).len(), 1);
}

#[test]
fn layout_is_deterministic() {
    let style = width(180.0);
    assert_eq!(layout(LOREM, &style), layout(LOREM, &style));
}

#[test]
fn letter_spacing_widens_every_cluster_and_turns_off_ligatures() {
    let plain = layout("office", &ParagraphStyle::default());
    let spaced = layout(
        "office",
        &ParagraphStyle {
            letter_spacing: 2.0,
            ..ParagraphStyle::default()
        },
    );
    // Without ligatures every letter is its own cluster.
    assert_eq!(spaced.clusters().len(), 6);
    assert!(plain.clusters().len() <= 6);
    let widths = |paragraph: &Paragraph| paragraph.lines()[0].width();
    let glyphs: f32 = spaced
        .clusters()
        .iter()
        .map(|cluster| {
            spaced
                .cluster_glyphs(cluster)
                .iter()
                .map(|glyph| glyph.advance() * 12.0)
                .sum::<f32>()
        })
        .sum();
    // Cluster advances and glyph advances agree, spacing included.
    assert!((advance(&spaced, 0..6) - glyphs).abs() < 1e-3);
    assert!((widths(&spaced) - advance(&spaced, 0..6)).abs() < 1e-3);
    // Six times 2 pt, plus whatever the dropped ligatures were narrower by.
    assert!(widths(&spaced) > widths(&plain) + 11.9);
}

#[test]
fn inline_word_break_keeps_ligatures_like_the_paragraph_breaks() {
    // The paragraph's `word-break` decides the breaks within words, so an
    // inline run's own value does not drop its ligatures either.
    let render = |paragraph: &str, span: &str| {
        let document = serde_json::json!({
            "v": 1,
            "pages": [{ "children": [{
                "t": "text",
                "className": paragraph,
                "text": [{ "t": "span", "className": span, "text": "official affair" }],
            }] }],
        });
        let pdf = engine()
            .render(document.to_string().as_bytes())
            .expect("render");
        page_contents(&pdf)
    };
    let ligatures = render("break-normal", "break-normal");
    assert_eq!(render("break-normal", "break-all"), ligatures);
    // A breaking paragraph turns them off in every inline run.
    let breaking = render("break-all", "break-normal");
    assert_ne!(breaking, ligatures);
    assert_eq!(render("break-all", "break-all"), breaking);
}
