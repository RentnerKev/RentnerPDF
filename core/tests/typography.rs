//! The S6 typography corpus (06 – Performance, Phase 6 exit): every
//! `fixtures/documents/s6-*.json` document is rendered with the corpus
//! engine and its text extracted from the PDF again (`common::extract`,
//! hayro) must be the logical input: right-to-left lines, Arabic joining,
//! Devanagari conjuncts, Thai and Chinese line breaks, emoji sequences,
//! variable font instances, hyphenated and justified lines all copy and
//! search as the text that was written. The visual suite checks the same
//! documents against baselines.

mod common;

use common::extract::lines;
use common::{CorpusDocument, corpus_documents, documents_engine};
use rentnerpdf::{Warning, WarningCode};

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

/// Text as extraction may change it without changing its content: a
/// hyphen added at a line break and a soft hyphen both extract as U+00AD
/// (or not at all), and `uppercase` titles extract in capitals.
fn comparable(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\u{AD}')
        .collect::<String>()
        .to_uppercase()
}

fn without_white_space(text: &str) -> String {
    comparable(text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn collapse_white_space(text: &str) -> String {
    comparable(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn s6_documents() -> Vec<CorpusDocument> {
    let documents: Vec<CorpusDocument> = corpus_documents()
        .into_iter()
        .filter(|document| document.name.starts_with("s6-"))
        .collect();
    assert!(
        documents.len() >= 4,
        "the S6 corpus has bidi, script, font and line-breaking documents"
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
        // `s6-fonts` asks for an unknown family to show the default one.
        let warnings: Vec<_> = output.warnings.iter().map(Warning::code).collect();
        let unregistered: &[_] = match name.as_str() {
            "s6-fonts" => &[WarningCode::UnregisteredFont],
            _ => &[],
        };
        assert_eq!(warnings, unregistered, "{name}: {:?}", output.warnings);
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
    // The PDF writer marks right-to-left words (glyphs in paint order) as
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
fn right_to_left_soft_hyphens_extract_once_in_logical_order() {
    let engine = documents_engine();
    for (language, prefix, suffix, class_name) in [
        ("fa", "نوش\u{AD}", "تن", "w-[23pt] text-[12pt]"),
        ("he", "מח\u{AD}", "ברת", "w-[26pt] text-[12pt]"),
    ] {
        let document = serde_json::json!({
            "v": 1,
            "meta": { "lang": language, "dir": "rtl" },
            "pages": [{
                "size": "A4",
                "children": [{ "t": "text", "className": class_name, "text": format!("{prefix}{suffix}") }],
            }],
        });
        let output = engine
            .render_detailed(document.to_string().as_bytes())
            .expect("render");
        assert!(output.warnings.is_empty(), "{:?}", output.warnings);
        assert_eq!(lines(&output.pdf), [prefix, suffix], "{language}");
    }
}

#[test]
fn mixed_direction_bands_extract_in_document_order_on_each_page() {
    let engine = documents_engine();
    let output = engine
        .render_detailed(&common::fixture("text/bidi-bands.json"))
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(
        common::extract::page_lines(&output.pdf),
        [
            vec!["Occupied", "לפני Before 12"],
            vec!["שלום مرحبا PDF 27", "End بعد", "סוף Final 39"],
        ]
    );
}

#[test]
fn cjk_locale_and_variation_forms_extract_as_the_written_characters() {
    let output = common::cjk_engine()
        .render_detailed(&common::fixture("text/cjk-variants.json"))
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(
        lines(&output.pdf),
        ["骨漢字", "骨漢字", "邊\u{e0100}", "邊\u{e0101}", "邊"]
    );
}

#[test]
fn justified_han_gaps_extract_without_spaces_or_lost_variations() {
    let engine = common::engine_with(
        vec![
            common::fixture("fonts/NotoSansSC-Subset.otf"),
            common::fixture("fonts/NotoSansCJKjp-Subset.otf"),
        ],
        Vec::new(),
    );
    let ir = one_text(
        "中邊\u{e0101}文，中文中文",
        r#","lang":"zh-Hans","className":"w-[52pt] text-[12pt] text-justify""#,
    );
    let output = engine.render_detailed(ir.as_bytes()).expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(lines(&output.pdf), ["中邊\u{e0101}文，", "中文中文"]);
}

#[cfg(feature = "line-break-dictionaries")]
#[test]
fn thai_justification_extracts_each_cluster_without_inserting_spaces() {
    use rentnerpdf::text::ParagraphStyle;

    let engine = documents_engine();
    let first = "ภาษาไทยไม่มี";
    let rest = "การ";
    let style = ParagraphStyle {
        language: Some("th".to_owned()),
        ..ParagraphStyle::default()
    };
    let width = engine
        .layout_paragraph(first, &style)
        .expect("layout")
        .width()
        + 5.0;
    let ir = one_text(
        &format!("{first}{rest}"),
        &format!(r#","lang":"th","className":"w-[{width}pt] text-[12pt] text-justify""#),
    );
    let output = engine.render_detailed(ir.as_bytes()).expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(lines(&output.pdf), [first, rest]);
}

#[test]
fn script_fallback_inherits_document_and_view_language_in_the_pdf() {
    let engine = rentnerpdf::Engine::new(common::script_fallback_options()).expect("engine");
    let output = engine
        .render_detailed(&common::fixture("text/script-font-fallback.json"))
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    for face in [
        "+NotoSansCJKjp-Regular",
        "+NotoSansCJKsc-Regular",
        "+OpenSans-Regular",
    ] {
        assert!(common::contains(&output.pdf, face), "embedded face {face}");
    }
    assert_eq!(lines(&output.pdf), ["Bold 骨漢字"; 4]);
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

/// A one-page document with one text node.
fn one_text(text: &str, attributes: &str) -> String {
    format!(
        r#"{{"v":1,"pages":[{{"children":[{{"t":"text"{attributes},"text":{}}}]}}]}}"#,
        serde_json::to_string(text).expect("JSON string")
    )
}

#[test]
fn synthetic_rtl_fallback_stays_in_logical_order_in_tagged_text() {
    let mut fonts = common::noto_sans_family();
    fonts.push(common::fixture("fonts/NotoSansHebrew-Regular.ttf"));
    let engine = common::engine_with(fonts, Vec::new());
    let ir = r##"{
        "v":1, "tagged":true, "meta":{"lang":"en", "title":"Faces"},
        "pages":[{
            "className":"font-bold italic",
            "style":{"fontSynthesis":"weight style"},
            "children":[
                {"t":"text", "text":"Bold שלום"},
                {"t":"text", "text":"Plain שלום", "style":{"fontSynthesis":"none"}},
                {"t":"text", "text":"Alpha שלום", "style":{"color":"#0008"}}
            ]
        }]
    }"##;
    let output = engine.render_detailed(ir.as_bytes()).expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(
        lines(&output.pdf),
        ["Bold שלום", "Plain שלום", "Alpha שלום"]
    );
    assert!(common::contains(&output.pdf, "/StructTreeRoot"));
    assert!(common::contains(&output.pdf, "NotoSans-BoldItalic"));
    assert!(common::contains(&output.pdf, "NotoSansHebrew-Regular"));
    let page = common::streams(&output.pdf)
        .into_iter()
        .find(|stream| stream.contains("/MCID 0"))
        .expect("tagged page content");
    assert_eq!(page.matches("/ReversedChars BMC 2 Tr").count(), 1);
}

#[test]
fn synthetic_faces_preserve_each_available_static_or_variable_axis() {
    let render = |engine: &rentnerpdf::Engine, class, synthesis| {
        let attributes =
            format!(r#", "className":"{class}", "style":{{"fontSynthesis":"{synthesis}"}}"#);
        engine
            .render(one_text("Hamburg", &attributes).as_bytes())
            .expect("render")
    };
    let noto = |italic: bool| {
        let face = if italic {
            "NotoSans-Italic.ttf"
        } else {
            "NotoSans-Bold.ttf"
        };
        common::engine_with(
            vec![
                common::noto_sans("NotoSans-Regular.ttf"),
                common::noto_sans(face),
            ],
            Vec::new(),
        )
    };
    let open_sans = common::engine_with(
        vec![common::fixture("fonts/OpenSans-Variable-Subset.ttf")],
        Vec::new(),
    );
    for (engine, synthesized) in [
        (noto(true), "weight"),
        (noto(false), "style"),
        (open_sans, "style"),
    ] {
        let both = render(&engine, "font-bold italic", "weight style");
        assert_eq!(both, render(&engine, "font-bold italic", synthesized));
        assert_ne!(both, render(&engine, "font-bold italic", "none"));
    }
}

#[test]
fn fonts_without_an_ellipsis_use_periods_or_warn_when_it_shows() {
    let missing = |font: &str, text: &str, class: &str| {
        let engine = common::engine_with(vec![common::fixture(font)], Vec::new());
        let ir = serde_json::json!({ "v": 1, "pages": [{ "children": [
            { "t": "text", "text": text, "className": class }
        ] }] });
        let output = engine
            .render_detailed(ir.to_string().as_bytes())
            .expect("renders");
        output
            .warnings
            .iter()
            .map(|warning| warning.message().to_owned())
            .collect::<Vec<_>>()
    };
    let arabic = "السلام عليكم ورحمة الله وبركاته";
    let font = "fonts/NotoNaskhArabic-Regular.ttf";
    assert!(missing(font, arabic, "truncate w-[60pt]").is_empty());

    let hebrew = "שלום עולם שלום עולם שלום עולם";
    let font = "fonts/NotoSansHebrew-Regular.ttf";
    assert!(
        missing(font, hebrew, "truncate").is_empty(),
        "all text fits"
    );
    let warnings = missing(font, hebrew, "truncate w-[60pt]");
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("U+2026"), "{warnings:?}");
}

#[test]
fn uncovered_characters_warn_once_and_fail_in_strict_mode() {
    let engine = common::engine();
    let ir = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"日本 Hallo"},{"t":"text","text":"日"},{"t":"text","text":"ไทย"}]}]}"#;
    let output = engine
        .render_detailed(ir.as_bytes())
        .expect("renders with .notdef");
    let warnings: Vec<_> = output
        .warnings
        .iter()
        .map(|warning| (warning.code().as_str(), warning.path().unwrap_or_default()))
        .collect();
    // Each character once, at the first text that has it.
    assert_eq!(
        warnings,
        [
            ("MISSING_GLYPH", "pages[0].children[0]"),
            ("MISSING_GLYPH", "pages[0].children[2]"),
        ]
    );
    assert!(output.warnings[0].message().contains("U+65E5"));
    let strict = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        strict: true,
        ..common::engine_options()
    })
    .expect("engine");
    let error = strict.render(ir.as_bytes()).expect_err("strict");
    assert_eq!(error.code(), rentnerpdf::ErrorCode::FontNotFound);
    assert_eq!(error.warning(), Some(rentnerpdf::WarningCode::MissingGlyph));
    assert_eq!(error.path(), Some("pages[0].children[0]"));
}

#[test]
fn bitmap_and_vector_color_emoji_render_and_extract() {
    for font in [
        "fonts/NotoColorEmoji-CBDT-Subset.ttf",
        "fonts/NotoColorEmoji-COLRv1-Subset.ttf",
    ] {
        let engine = common::engine_with(
            vec![
                common::noto_sans("NotoSans-Regular.ttf"),
                common::fixture(font),
            ],
            Vec::new(),
        );
        let output = engine
            .render_detailed(one_text("Launch 🚀 party 🎉", "").as_bytes())
            .expect("render");
        assert!(output.warnings.is_empty(), "{font}: {:?}", output.warnings);
        // The PDF writer draws color glyphs as Type 3 glyphs.
        assert!(common::contains(&output.pdf, "/Type3"), "{font}");
        assert_eq!(lines(&output.pdf), ["Launch 🚀 party 🎉"], "{font}");
    }
}

#[test]
fn sbix_fallback_emoji_extract_as_written() {
    let document = common::fixture("text/emoji-color-fallback.json");
    let output = common::color_fallback_engine()
        .render_detailed(&document)
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert!(common::contains(&output.pdf, "/Type3"));
    assert_eq!(lines(&output.pdf), ["Launch 🚀", "Party 🎉"]);
    let sbix = common::engine_with(
        vec![
            common::noto_sans("NotoSans-Regular.ttf"),
            common::fixture("fonts/NotoEmoji-sbix-Subset.ttf"),
        ],
        Vec::new(),
    )
    .render(&document)
    .expect("render with sbix only");
    assert_eq!(
        output.pdf, sbix,
        "registering SVG first preserves sbix selection"
    );
}

#[test]
fn opentype_svg_glyphs_extract_as_the_written_emoji() {
    let output = common::svg_glyph_engine()
        .render_detailed(&common::fixture("text/emoji-color-fallback.json"))
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    assert_eq!(lines(&output.pdf), ["Launch 🚀", "Party 🎉"]);
    assert!(common::contains(&output.pdf, "/Type3"));
    assert!(common::contains(&output.pdf, "/ShadingType"));
}

#[test]
fn opentype_svg_byte_limit_is_propagated_out_of_the_writer() {
    let engine = rentnerpdf::Engine::new(rentnerpdf::EngineOptions {
        fonts: vec![
            common::noto_sans("NotoSans-Regular.ttf"),
            common::fixture("fonts/NotoEmoji-SVG-Subset.ttf"),
        ],
        limits: rentnerpdf::Limits {
            max_asset_bytes: 1024,
            ..rentnerpdf::Limits::default()
        },
        ..rentnerpdf::EngineOptions::default()
    })
    .expect("register fonts without converting glyphs");
    let error = engine
        .render(&common::fixture("text/emoji-color-fallback.json"))
        .expect_err("glyph conversion exceeds the render byte budget");
    assert_eq!(error.code(), rentnerpdf::ErrorCode::LimitExceeded);
    assert!(error.message().contains("OpenType SVG glyphs"));
    let text = engine
        .render(one_text("Plain", "").as_bytes())
        .expect("next render");
    assert_eq!(lines(&text), ["Plain"]);
}

#[test]
fn an_embedded_truetype_subset_keeps_components_of_the_requested_glyph() {
    let output = common::engine()
        .render(one_text("é", "").as_bytes())
        .expect("render");
    assert_eq!(lines(&output), ["é"]);
    let data = embedded_font_program(output, b"FontFile2");

    let table = |tag: &[u8; 4]| {
        let count = u16::from_be_bytes(data[4..6].try_into().expect("table count"));
        let directory = &data[12..12 + 16 * usize::from(count)];
        let record = directory
            .as_chunks::<16>()
            .0
            .iter()
            .find(|entry| &entry[..4] == tag)
            .expect("table");
        let offset = u32::from_be_bytes(record[8..12].try_into().expect("table offset")) as usize;
        let length = u32::from_be_bytes(record[12..16].try_into().expect("table length")) as usize;
        &data[offset..offset + length]
    };

    let glyphs = u16::from_be_bytes(table(b"maxp")[4..6].try_into().expect("glyph count"));
    assert_eq!(
        glyphs, 4,
        "missing glyph, the requested glyph, and its two components"
    );
    let loca = table(b"loca");
    let start = if table(b"head")[51] == 0 {
        usize::from(u16::from_be_bytes(
            loca[2..4].try_into().expect("short glyph location"),
        )) * 2
    } else {
        u32::from_be_bytes(loca[4..8].try_into().expect("long glyph location")) as usize
    };
    let glyph = &table(b"glyf")[start..];
    let contours = i16::from_be_bytes(glyph[..2].try_into().expect("contours"));
    let component = u16::from_be_bytes(glyph[12..14].try_into().expect("component glyph ID"));
    assert!(contours < 0);
    assert!(
        (2..glyphs).contains(&component),
        "component references a rewritten glyph ID"
    );
}

#[test]
fn an_embedded_cff_subset_starts_its_top_dict_with_ros() {
    let output = common::cjk_engine()
        .render(one_text("骨漢字", "").as_bytes())
        .expect("render");
    assert_eq!(lines(&output), ["骨漢字"]);
    let data = embedded_font_program(output, b"FontFile3");

    // Both the CFF Name and Top DICT indexes contain one entry.
    let index_entry = |offset: usize| {
        assert_eq!(&data[offset..offset + 2], &[0, 1]);
        let width = usize::from(data[offset + 2]);
        let start = offset + 3 + 2 * width;
        let terminal = data[offset + 3 + width..start]
            .iter()
            .fold(0, |value, &byte| (value << 8) | usize::from(byte));
        start..start + terminal - 1
    };
    let name = index_entry(usize::from(data[2]));
    let dictionary = &data[index_entry(name.end)];
    let integer_length = |first| match first {
        28 => 3,
        29 => 5,
        32..=246 => 1,
        247..=254 => 2,
        _ => panic!("expected an integer ROS operand"),
    };
    let operator = (0..3).fold(0, |offset, _| offset + integer_length(dictionary[offset]));
    assert_eq!(&dictionary[operator..operator + 2], &[12, 30]);
}

fn embedded_font_program(output: Vec<u8>, entry: &[u8]) -> Vec<u8> {
    use rentnerpdf::interpreter::syntax::Pdf;
    use rentnerpdf::interpreter::syntax::object::{Array, Dict, Stream};

    let pdf = Pdf::new(output).expect("PDF syntax");
    let page = pdf.page(0).expect("first page");
    let fonts = &page.resources().fonts;
    let subset = fonts
        .keys()
        .find_map(|name| {
            let font = fonts.get::<Dict<'_>>(&name)?;
            let descendants = font.get::<Array<'_>>(b"DescendantFonts")?;
            let cid = descendants.iter::<Dict<'_>>().next()?;
            let descriptor = cid.get::<Dict<'_>>(b"FontDescriptor")?;
            descriptor.get::<Stream<'_>>(entry)
        })
        .expect("embedded font subset");
    subset.decoded().expect("font bytes").into_owned()
}

#[test]
fn a_variable_font_embeds_one_instance_per_weight() {
    let engine = common::engine_with(
        vec![common::fixture("fonts/OpenSans-Variable-Subset.ttf")],
        Vec::new(),
    );
    let ir = r#"{"v":1,"pages":[{"children":[{"t":"text","text":"Regular"},{"t":"text","className":"font-bold","text":"Bold"},{"t":"text","className":"font-stretch-condensed","text":"Condensed"},{"t":"text","style":{"fontVariationSettings":"'wght' 650"},"text":"Settings"}]}]}"#;
    let output = engine.render_detailed(ir.as_bytes()).expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    let text = String::from_utf8_lossy(&output.pdf);
    // Four instances: the default one, wght 700, wdth 75 and wght 650.
    assert_eq!(text.matches("/FontFile2").count(), 4);
    assert_eq!(
        lines(&output.pdf),
        ["Regular", "Bold", "Condensed", "Settings"]
    );
    // Rendering again gives the same bytes.
    assert_eq!(engine.render(ir.as_bytes()).expect("render"), output.pdf);
}

#[test]
fn ir_dir_reaches_the_text_and_is_validated() {
    let engine = documents_engine();
    let rtl = one_text("שלום world", r#","dir":"rtl","lang":"he""#);
    let ltr = one_text("שלום world", r#","dir":"ltr""#);
    let lines_of = |ir: &str| lines(&engine.render(ir.as_bytes()).expect("render"));
    // Logical order either way; only the visual order differs.
    assert_eq!(lines_of(&rtl), ["שלום world"]);
    assert_eq!(lines_of(&ltr), ["שלום world"]);
    let invalid = one_text("x", r#","dir":"up""#);
    let error = engine.render(invalid.as_bytes()).expect_err("invalid dir");
    assert_eq!(error.code(), rentnerpdf::ErrorCode::InvalidDocument);
}
