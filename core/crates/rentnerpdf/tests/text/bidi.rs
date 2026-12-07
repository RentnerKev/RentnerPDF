use std::sync::LazyLock;

use rentnerpdf::text::{Hyphens, Paragraph, ParagraphStyle, TextDirection};

use crate::common::{corpus, engine_with};
use crate::support::width;

/// The corpus fonts (Noto Sans, Noto Naskh Arabic, Noto Sans Hebrew), read
/// once for every layout of this module.
static CORPUS_FONTS: LazyLock<Vec<Vec<u8>>> = LazyLock::new(|| corpus().font_data());

/// Lays out `text` on a new engine with the corpus fonts, like
/// `corpus_engine`.
fn layout(text: &str, style: &ParagraphStyle) -> Paragraph {
    engine_with(CORPUS_FONTS.clone(), Vec::new())
        .layout_paragraph(text, style)
        .expect("layout")
}

/// Left edge of the cluster that starts at byte `offset`, in points from the
/// line's left edge.
fn cluster_x(paragraph: &Paragraph, offset: usize) -> f32 {
    for line in paragraph.lines() {
        for fragment in line.fragments() {
            let rtl = paragraph.runs()[fragment.run()].is_rtl();
            let mut x = line.x() + fragment.x();
            let clusters: Vec<usize> = if rtl {
                fragment.clusters().rev().collect()
            } else {
                fragment.clusters().collect()
            };
            for index in clusters {
                let cluster = &paragraph.clusters()[index];
                if cluster.text().start == offset {
                    return x;
                }
                x += cluster.advance();
            }
        }
    }
    panic!("no visible cluster at byte {offset}");
}

#[test]
fn a_hebrew_paragraph_is_right_to_left_and_starts_at_the_right() {
    let paragraph = layout("שלום עולם", &width(300.0));
    let line = &paragraph.lines()[0];
    assert!(line.is_rtl());
    assert!((line.x() + line.width() - 300.0).abs() < 1e-3);
    // The first word is painted right of the second.
    let second = paragraph.text().find("עולם").expect("second word");
    assert!(cluster_x(&paragraph, 0) > cluster_x(&paragraph, second));
}

#[test]
fn right_to_left_words_reverse_inside_left_to_right_text() {
    let text = "The phrase «שלום עולם» means hello.";
    let paragraph = layout(text, &width(400.0));
    let line = &paragraph.lines()[0];
    assert!(!line.is_rtl());
    let first = text.find("שלום").expect("first word");
    let second = text.find("עולם").expect("second word");
    let after = text.find("means").expect("Latin after");
    assert!(cluster_x(&paragraph, first) > cluster_x(&paragraph, second));
    assert!(cluster_x(&paragraph, after) > cluster_x(&paragraph, first));
    // Fragments are in visual order and do not overlap.
    for pair in line.fragments().windows(2) {
        assert!((pair[0].x() + pair[0].width() - pair[1].x()).abs() < 1e-3);
    }
}

#[test]
fn numbers_stay_left_to_right_in_right_to_left_text() {
    let text = "גרסה 123";
    let paragraph = layout(text, &width(300.0));
    let digits = text.find("123").expect("digits");
    let run = paragraph
        .clusters()
        .iter()
        .find(|cluster| cluster.text().start == digits)
        .map(|cluster| &paragraph.runs()[cluster.run()])
        .expect("digit run");
    assert_eq!(run.level(), 2);
    assert!(cluster_x(&paragraph, digits) < cluster_x(&paragraph, digits + 1));
    // The digits are left of the Hebrew word in an RTL line.
    assert!(cluster_x(&paragraph, digits) < cluster_x(&paragraph, 0));
}

#[test]
fn every_line_of_input_detects_its_own_direction() {
    let paragraph = layout("שלום עולם\nHello world\nمرحبا بالعالم", &width(300.0));
    let directions: Vec<bool> = paragraph.lines().iter().map(|line| line.is_rtl()).collect();
    assert_eq!(directions, [true, false, true]);
}

#[test]
fn a_forced_direction_applies_to_every_line() {
    let style = ParagraphStyle {
        direction: TextDirection::Rtl,
        ..width(300.0)
    };
    let paragraph = layout("Hello world\nשלום", &style);
    assert!(paragraph.lines().iter().all(|line| line.is_rtl()));
    let line = &paragraph.lines()[0];
    assert!(
        (line.x() + line.width() - 300.0).abs() < 1e-3,
        "start is the right edge"
    );
    assert_eq!(paragraph.runs()[0].level(), 2);

    let ltr = ParagraphStyle {
        direction: TextDirection::Ltr,
        ..width(300.0)
    };
    assert!(!layout("שלום", &ltr).lines()[0].is_rtl());
}

#[test]
fn arabic_is_shaped_right_to_left_with_joining_forms() {
    let text = "مرحبا";
    let paragraph = layout(text, &width(300.0));
    let run = &paragraph.runs()[0];
    assert!(run.is_rtl());
    assert_eq!(run.script(), "Arab");
    // Joined letters use other glyphs than the same letters standing alone.
    let isolated = layout("م ر ح ب ا", &width(300.0));
    let joined: Vec<u32> = paragraph.glyphs().iter().map(|glyph| glyph.id()).collect();
    let alone: Vec<u32> = isolated
        .glyphs()
        .iter()
        .map(|glyph| glyph.id())
        .filter(|&id| !joined.contains(&id))
        .collect();
    assert!(!alone.is_empty(), "isolated forms differ from joined forms");
}

#[test]
fn a_hebrew_soft_hyphen_is_a_break_between_letters() {
    let text = "מח\u{AD}ברת";
    let style = width(26.0);
    let paragraph = layout(text, &style);
    let [first, second] = paragraph.lines() else {
        panic!("expected two lines for {text:?}");
    };
    assert_eq!(&text[first.text()], "מח\u{AD}");
    assert_eq!(&text[second.text()], "ברת");
    assert!(first.is_hyphenated());
    let letters = paragraph.clusters()[first.clusters()]
        .iter()
        .map(|cluster| cluster.advance())
        .sum::<f32>();
    // Noto Sans Hebrew's U+2010 is 321 units per 1000.
    assert!((first.width() - (letters + 0.321 * style.font_size)).abs() < 1e-3);

    let disabled = layout(
        text,
        &ParagraphStyle {
            hyphens: Hyphens::None,
            ..style
        },
    );
    assert_eq!(disabled.lines().len(), 1);
}

#[test]
fn an_arabic_soft_hyphen_preserves_joining_across_the_break() {
    let text = "نوش\u{AD}تن";
    let split = "نوش\u{AD}".len();
    let style = ParagraphStyle {
        language: Some("fa".to_owned()),
        ..width(f32::INFINITY)
    };
    let whole = layout("نوشتن", &style);
    let unbroken = layout(text, &style);
    assert!(!unbroken.lines()[0].is_hyphenated());
    assert!((whole.width() - unbroken.width()).abs() < 1e-3);

    let advance = |before: bool| {
        unbroken
            .clusters()
            .iter()
            .filter(|cluster| (cluster.text().start < split) == before)
            .map(|cluster| cluster.advance())
            .sum::<f32>()
    };
    // Noto Naskh Arabic's U+2010 is 322 units per 1000.
    let first_width = advance(true) + 0.322 * style.font_size;
    let second_width = advance(false);
    let max_width = first_width.max(second_width);
    assert!(max_width < unbroken.width());
    let wrapped = layout(
        text,
        &ParagraphStyle {
            max_width,
            ..style.clone()
        },
    );
    let [first, second] = wrapped.lines() else {
        panic!("expected two lines");
    };
    assert_eq!(first.text(), 0..split);
    assert_eq!(second.text(), split..text.len());
    assert!(first.is_rtl() && second.is_rtl());
    assert!(first.is_hyphenated());
    assert!(!second.is_hyphenated());
    assert!((first.width() - first_width).abs() < 1e-3);
    assert!((second.width() - second_width).abs() < 1e-3);

    // The sheen and teh on either side keep their forms from the complete
    // word, which differ from shaping the two parts independently.
    let sheen = "نو".len();
    assert_eq!(glyphs_at(&wrapped, sheen), glyphs_at(&whole, sheen));
    assert_eq!(glyphs_at(&wrapped, split), glyphs_at(&whole, "نوش".len()));
    assert_ne!(
        glyphs_at(&wrapped, sheen),
        glyphs_at(&layout("نوش", &style), sheen)
    );
    assert_ne!(
        glyphs_at(&wrapped, split),
        glyphs_at(&layout("تن", &style), 0)
    );

    let across_runs = layout("نوش\u{AD}Latin", &style);
    assert!(
        across_runs
            .clusters()
            .iter()
            .all(|cluster| !cluster.is_hyphenation_point())
    );

    let disabled = layout(
        text,
        &ParagraphStyle {
            hyphens: Hyphens::None,
            max_width,
            ..style
        },
    );
    assert_eq!(disabled.lines().len(), 1);
    assert_eq!(disabled.glyphs(), unbroken.glyphs());
}

/// Glyph ids of the cluster starting at byte `offset`.
fn glyphs_at(paragraph: &Paragraph, offset: usize) -> Vec<u32> {
    let cluster = paragraph
        .clusters()
        .iter()
        .find(|cluster| cluster.text().start == offset)
        .expect("cluster");
    paragraph
        .cluster_glyphs(cluster)
        .iter()
        .map(|glyph| glyph.id())
        .collect()
}

#[test]
fn brackets_mirror_in_right_to_left_runs() {
    let rtl = ParagraphStyle {
        direction: TextDirection::Rtl,
        ..width(300.0)
    };
    let text = "(שלום)";
    let paragraph = layout(text, &rtl);
    let latin = layout("(a)", &width(300.0));
    // The opening parenthesis of a right-to-left run draws the closing glyph.
    assert_eq!(glyphs_at(&paragraph, 0), glyphs_at(&latin, 2));
    assert_eq!(glyphs_at(&paragraph, text.len() - 1), glyphs_at(&latin, 0));
    // Painted from the right: the opening one is the rightmost cluster.
    assert!(cluster_x(&paragraph, 0) > cluster_x(&paragraph, text.len() - 1));
}

#[test]
fn closing_punctuation_ends_up_left_in_right_to_left_lines() {
    let rtl = ParagraphStyle {
        direction: TextDirection::Rtl,
        ..width(300.0)
    };
    let text = "כמו 1,234 [בסוגריים].";
    let paragraph = layout(text, &rtl);
    let period = text.len() - 1;
    let bracket = text.find('[').expect("bracket");
    let word = text.find("כמו").expect("word");
    assert!(cluster_x(&paragraph, period) < cluster_x(&paragraph, bracket));
    assert!(cluster_x(&paragraph, bracket) < cluster_x(&paragraph, word));
    // The number keeps its left-to-right order.
    let number = text.find("1,234").expect("number");
    assert!(cluster_x(&paragraph, number) < cluster_x(&paragraph, number + 2));
}

#[test]
fn lines_break_in_logical_order_and_reorder_per_line() {
    let rtl = ParagraphStyle {
        direction: TextDirection::Rtl,
        ..width(70.0)
    };
    let text = "אחת שתיים שלוש ארבע חמש";
    let paragraph = layout(text, &rtl);
    assert!(paragraph.lines().len() > 1);
    // The first line holds the first words of the text, read from the right.
    let first = &paragraph.lines()[0];
    assert_eq!(first.text().start, 0);
    let second_word = text.find("שתיים").expect("second word");
    assert!(first.text().contains(&second_word));
    assert!(cluster_x(&paragraph, 0) > cluster_x(&paragraph, second_word));
    for line in paragraph.lines() {
        assert!(line.is_rtl());
        assert!((line.x() + line.width() - 70.0).abs() < 1e-3);
    }
}
