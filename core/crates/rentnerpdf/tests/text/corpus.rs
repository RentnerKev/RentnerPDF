//! Invariants every corpus sample must satisfy. The Parley oracle
//! (core/oracles/text) compares the same samples against parley_engine.

use rentnerpdf::text::Paragraph;

use crate::common::{corpus, corpus_engine, line_text};

fn check_model(name: &str, paragraph: &Paragraph) {
    // Clusters tile the text and their glyph ranges tile the glyphs.
    let (mut text_end, mut glyph_end) = (0, 0);
    for (index, cluster) in paragraph.clusters().iter().enumerate() {
        assert_eq!(
            cluster.text().start,
            text_end,
            "{name}: cluster {index} text"
        );
        assert!(
            cluster.text().end > cluster.text().start,
            "{name}: empty cluster {index}"
        );
        assert_eq!(
            cluster.glyphs().start,
            glyph_end,
            "{name}: cluster {index} glyphs"
        );
        text_end = cluster.text().end;
        glyph_end = cluster.glyphs().end;
        let run = &paragraph.runs()[cluster.run()];
        assert!(
            run.clusters().contains(&index),
            "{name}: cluster {index} outside its run"
        );
    }
    assert_eq!(
        text_end,
        paragraph.text().len(),
        "{name}: clusters end early"
    );
    assert_eq!(
        glyph_end,
        paragraph.glyphs().len(),
        "{name}: glyphs left over"
    );
    assert!(
        paragraph.glyphs().iter().all(|glyph| glyph.id() != 0),
        "{name}: every character has a font"
    );
}

fn check_lines(name: &str, paragraph: &Paragraph, width: f32) {
    let mut cluster_end = 0;
    for (index, line) in paragraph.lines().iter().enumerate() {
        assert_eq!(
            line.clusters().start,
            cluster_end,
            "{name}: line {index} start"
        );
        cluster_end = line.clusters().end;
        let overflowing_word = !paragraph.clusters()[line.clusters()]
            .iter()
            .skip(1)
            .any(|cluster| cluster.break_before());
        assert!(
            line.width() <= width + 1e-3 || overflowing_word,
            "{name}: line {index} is {} pt wide",
            line.width()
        );
        let mut x = 0.0;
        for fragment in line.fragments() {
            assert!(
                (fragment.x() - x).abs() < 1e-3,
                "{name}: line {index} fragments overlap"
            );
            x += fragment.width();
        }
        assert!(
            (x - line.width()).abs() < 1e-3,
            "{name}: line {index} width"
        );
    }
    assert_eq!(
        cluster_end,
        paragraph.clusters().len(),
        "{name}: lines end early"
    );
}

#[test]
fn every_corpus_sample_satisfies_the_model_invariants() {
    let corpus = corpus();
    let engine = corpus_engine(&corpus);
    for sample in &corpus.samples {
        let style = sample.style(corpus.font_size);
        let paragraph = engine
            .layout_paragraph(&sample.text, &style)
            .expect("layout");
        assert!(!paragraph.lines().is_empty(), "{}: no lines", sample.name);
        check_model(&sample.name, &paragraph);
        check_lines(&sample.name, &paragraph, sample.width);
        assert_eq!(
            paragraph,
            engine
                .layout_paragraph(&sample.text, &style)
                .expect("layout"),
            "{}: deterministic",
            sample.name
        );
    }
}

#[test]
fn corpus_samples_wrap_as_expected() {
    let corpus = corpus();
    let engine = corpus_engine(&corpus);
    let lines = |name: &str| {
        let sample = corpus
            .samples
            .iter()
            .find(|sample| sample.name == name)
            .expect("sample");
        let paragraph = engine
            .layout_paragraph(&sample.text, &sample.style(corpus.font_size))
            .expect("layout");
        paragraph
            .lines()
            .iter()
            .map(|line| line_text(&paragraph, line).to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines("forced-breaks"),
        [
            "Rechnung Nr. 2026-0042",
            "Lieferdatum: 30.11.2026",
            "",
            "Position 1: Beratung und",
            "Einrichtung der neuen",
            "Arbeitsplätze",
        ]
    );
    assert_eq!(
        lines("rtl-paragraphs-per-line"),
        ["שלום עולם", "Hello world", "مرحبا بالعالم"]
    );
}
