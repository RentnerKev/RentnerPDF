//! The S6 typography corpus (06 – Performance, Phase 6 exit): every
//! `fixtures/documents/s6-*.json` document is rendered with the corpus
//! engine and its text extracted from the PDF again (`common::extract`,
//! hayro) must be the logical input: right-to-left lines, Arabic joining,
//! Devanagari conjuncts, Thai and Chinese line breaks, emoji sequences and
//! variable font instances all copy and search as the text that was
//! written. The visual suite checks the same documents against baselines.

mod common;

use common::extract::lines;
use common::{CorpusDocument, corpus_documents, documents_engine};

/// The text of every text node in document order, from the IR JSON.
fn texts(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(object) => {
            if object.get("t").and_then(serde_json::Value::as_str) == Some("text") {
                match object.get("text") {
                    Some(serde_json::Value::String(text)) => out.push(text.clone()),
                    Some(serde_json::Value::Array(parts)) => {
                        out.push(parts.iter().filter_map(serde_json::Value::as_str).collect())
                    }
                    _ => {}
                }
            }
            for (key, child) in object {
                if key != "text" {
                    texts(child, out);
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                texts(item, out);
            }
        }
        _ => {}
    }
}

fn without_white_space(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn collapse_white_space(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn s6_documents() -> Vec<CorpusDocument> {
    let documents: Vec<CorpusDocument> = corpus_documents()
        .into_iter()
        .filter(|document| document.name.starts_with("s6-"))
        .collect();
    assert!(
        documents.len() >= 3,
        "the S6 corpus has bidi, script and font documents"
    );
    documents
}

#[test]
fn s6_documents_round_trip_their_logical_text() {
    let engine = documents_engine();
    for document in s6_documents() {
        let name = &document.name;
        let output = engine
            .render_detailed(document.input())
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(output.warnings.is_empty(), "{name}: {:?}", output.warnings);
        let ir: serde_json::Value = serde_json::from_slice(&document.ir).expect("IR JSON");
        let mut expected = Vec::new();
        texts(&ir, &mut expected);
        let extracted = lines(&output.pdf);

        // Every character in logical order: line breaks and the spaces at
        // them aside, the PDF holds exactly the written text.
        assert_eq!(
            without_white_space(&extracted.concat()),
            without_white_space(&expected.concat()),
            "{name}: extracted text differs from the input"
        );
        // Each line reads in logical order, spaces included; a line may
        // hold several text nodes on one baseline (a flex row).
        let joined = collapse_white_space(&expected.join(""));
        let spaced = collapse_white_space(&expected.join(" "));
        for line in &extracted {
            let line = collapse_white_space(line);
            assert!(
                spaced.contains(&line) || joined.contains(&line),
                "{name}: the line {line:?} is not in the input"
            );
        }
    }
}

#[test]
fn right_to_left_lines_are_written_as_reversed_words() {
    let engine = documents_engine();
    let document = s6_documents()
        .into_iter()
        .find(|document| document.name == "s6-bidi")
        .expect("s6-bidi");
    let pdf = engine.render(document.input()).expect("render");
    let contents = common::page_contents(&pdf).concat();
    // krilla marks right-to-left words (glyphs in paint order) as
    // `/ReversedChars` and multi-glyph clusters with `/ActualText`.
    assert!(contents.contains("/ReversedChars BMC"));
}

#[test]
fn lines_of_a_right_to_left_paragraph_extract_in_reading_order() {
    let engine = documents_engine();
    let document = s6_documents()
        .into_iter()
        .find(|document| document.name == "s6-bidi")
        .expect("s6-bidi");
    let pdf = engine.render(document.input()).expect("render");
    let extracted = lines(&pdf);
    let hebrew = extracted
        .iter()
        .find(|line| line.contains("שלום עולם!"))
        .expect("Hebrew line");
    assert!(hebrew.starts_with("שלום עולם! הגרסה 2.5 של RentnerPDF"));
    assert!(extracted.iter().any(|line| line.ends_with("[בסוגריים].")));
    // Arabic lines too, with numbers and Latin words in place.
    assert!(extracted.iter().any(|line| {
        line.starts_with("النص العربي يتصل حروفه") && line.contains("2026 والكلمات English.")
    }));
    assert!(extracted.iter().any(|line| line == "مرحبا بكم في المكتبة"));
}

#[test]
fn complex_scripts_and_emoji_sequences_extract_as_written() {
    let engine = documents_engine();
    let extracted: Vec<String> = s6_documents()
        .iter()
        .flat_map(|document| lines(&engine.render(document.input()).expect("render")))
        .collect();
    let has = |needle: &str| extracted.iter().any(|line| line.contains(needle));
    // Devanagari conjuncts and the i-matra drawn before its consonant.
    assert!(has("क्ष, त्र, ज्ञ और श्र"));
    assert!(has("कि और लि"));
    // Thai broke between dictionary words: no line ends inside a word of
    // the sample, and the words are complete.
    assert!(extracted.iter().any(|line| line == "ภาษาไทยไม่มีการเว้น"));
    // Chinese lines never start with closing punctuation.
    let chinese: Vec<&String> = extracted
        .iter()
        .filter(|line| line.contains('字') || line.contains('号') || line.contains('档'))
        .collect();
    assert!(chinese.len() > 2, "the Chinese sample wraps");
    for line in chinese {
        assert!(!line.starts_with(['，', '。', '：']), "{line}");
    }
    // Emoji sequences stay whole.
    assert!(has("👨\u{200d}👩\u{200d}👧\u{200d}👦"));
    assert!(has("1\u{fe0f}\u{20e3}"));
    assert!(has("🇩🇪"));
}
