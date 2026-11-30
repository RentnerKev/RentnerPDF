use rentnerpdf::text::{Paragraph, ParagraphStyle, TextDirection};

use crate::common::{corpus, corpus_engine};

fn layout(text: &str, style: &ParagraphStyle) -> Paragraph {
    corpus_engine(&corpus())
        .layout_paragraph(text, style)
        .expect("layout")
}

fn width(max_width: f32) -> ParagraphStyle {
    ParagraphStyle {
        max_width,
        ..ParagraphStyle::default()
    }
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
