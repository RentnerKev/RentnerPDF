//! `className` and typed `style` through the engine: warnings, `strict` mode
//! and their effect on the interim layout (page padding and background) and
//! the text pipeline (size, line height, color, family, weight, slant and
//! alignment), checked in the PDF content streams.

mod common;

use common::{
    assert_error, contains, engine, engine_options, engine_with, noto_sans_family, page_contents,
    page_count,
};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, Limits, RenderOutput, WarningCode};

fn render(input: &str) -> RenderOutput {
    engine()
        .render_detailed(input.as_bytes())
        .unwrap_or_else(|error| panic!("render failed: {error}"))
}

fn strict_engine() -> Engine {
    Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine")
}

/// A one-page document; `page` and `text` are extra JSON members.
fn page_with_text(page: &str, text: &str) -> String {
    format!(r#"{{"v":1,"pages":[{{{page}"children":[{{"t":"text","text":"Ab\nCd"{text}}}]}}]}}"#)
}

/// The numbers before each occurrence of `operator` in a content stream.
fn operands(content: &str, operator: &str, count: usize) -> Vec<Vec<f32>> {
    let tokens: Vec<&str> = content
        .split(|character: char| character.is_whitespace() || matches!(character, '/' | '[' | '('))
        .filter(|token| !token.is_empty())
        .collect();
    tokens
        .iter()
        .enumerate()
        .filter(|(_, token)| **token == operator)
        .map(|(index, _)| {
            tokens[index.saturating_sub(count)..index]
                .iter()
                .map(|token| token.parse::<f32>().expect("numeric operand"))
                .collect()
        })
        .collect()
}

/// `(x, baseline)` of every text line on the first page.
fn lines(output: &RenderOutput) -> Vec<(f32, f32)> {
    let contents = page_contents(&output.pdf);
    operands(&contents[0], "Tm", 6)
        .into_iter()
        .map(|matrix| (matrix[4], matrix[5]))
        .collect()
}

fn word_breaking_lines(
    engine: &Engine,
    text: &str,
    parent_class: &str,
    class_name: &str,
    style: serde_json::Value,
) -> Vec<String> {
    let document = serde_json::json!({
        "v": 1,
        "pages": [{
            "children": [{
                "t": "view",
                "className": format!("w-[48pt] {parent_class}"),
                "children": [{ "t": "text", "text": text, "className": class_name, "style": style }],
            }],
        }],
    });
    let output = engine
        .render_detailed(document.to_string().as_bytes())
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    common::extract::lines(&output.pdf)
}

fn font_sizes(output: &RenderOutput) -> Vec<f32> {
    let contents = page_contents(&output.pdf);
    operands(&contents[0], "Tf", 1)
        .into_iter()
        .map(|size| size[0])
        .collect()
}

fn fills(content: &str) -> Vec<[f32; 3]> {
    operands(content, "rg", 3)
        .into_iter()
        .map(|rgb| [rgb[0], rgb[1], rgb[2]])
        .collect()
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.01,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn word_breaking_wraps_long_tokens_without_losing_pdf_text() {
    use serde_json::json;

    let engine = strict_engine();
    for (class, style) in [
        ("break-words", json!({})),
        ("wrap-break-word", json!({})),
        ("wrap-anywhere", json!({})),
        ("break-all", json!({})),
        ("wrap-anywhere text-pretty", json!({})),
        ("wrap-break-word text-balance", json!({})),
        ("", json!({ "overflowWrap": "anywhere" })),
        ("", json!({ "wordBreak": "break-all" })),
    ] {
        for token in [
            "https://example.com/averylongpathwithoutanyseparators",
            "CustomerAccountMigrationReference42",
            "averylongmailboxwithoutseparators@example.com",
        ] {
            let lines = word_breaking_lines(&engine, token, class, "", style.clone());
            assert!(lines.len() > 1, "{class} {style}: {lines:?}");
            assert_eq!(lines.concat(), token);
        }
    }
}

#[test]
fn normal_word_breaking_resets_inherited_policies() {
    use serde_json::json;

    let engine = strict_engine();
    let text = "CustomerAccountMigrationReference42";
    for (parent_class, class, style) in [
        ("wrap-anywhere", "wrap-normal", json!({})),
        ("break-all wrap-anywhere", "break-normal", json!({})),
        (
            "break-all wrap-anywhere",
            "",
            json!({ "wordBreak": "normal", "overflowWrap": "normal" }),
        ),
    ] {
        let lines = word_breaking_lines(&engine, text, parent_class, class, style);
        assert_eq!(lines, [text], "{parent_class} -> {class}");
    }
}

#[test]
fn break_keep_keeps_cjk_words_together_and_preserves_forced_breaks() {
    use serde_json::json;

    let engine = engine_with(
        vec![common::fixture("fonts/NotoSansSC-Subset.otf")],
        Vec::new(),
    );
    let text = "中文没有空格\n中文";
    let normal = word_breaking_lines(&engine, text, "", "", json!({}));
    assert!(normal.len() > 2, "{normal:?}");
    assert_eq!(normal.concat(), text.replace('\n', ""));
    for (class, style) in [
        ("break-keep", json!({})),
        ("", json!({ "wordBreak": "keep-all" })),
    ] {
        let lines = word_breaking_lines(&engine, text, "", class, style);
        assert_eq!(lines, text.split('\n').collect::<Vec<_>>(), "{class}");
    }
}

/// The extracted lines of one text in a box `width` points wide; `text` is
/// the text node's JSON content, a string or parts.
fn text_lines(
    engine: &Engine,
    width: u16,
    text: serde_json::Value,
    class_name: &str,
    style: serde_json::Value,
) -> Vec<String> {
    let document = serde_json::json!({
        "v": 1,
        "meta": { "lang": "en" },
        "pages": [{
            "children": [{
                "t": "view",
                "className": format!("w-[{width}pt]"),
                "children": [{ "t": "text", "text": text, "className": class_name, "style": style }],
            }],
        }],
    });
    let output = engine
        .render_detailed(document.to_string().as_bytes())
        .expect("render");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    common::extract::lines(&output.pdf)
}

#[test]
fn white_space_classes_collapse_and_preserve_as_css() {
    use serde_json::json;

    let engine = strict_engine();
    let text = json!("a  b\n  c\td ");
    for (class, style, expected) in [
        // A line feed starts a new line in a `Text` by default (`pre-line`).
        ("", json!({}), ["a b", "c d"].as_slice()),
        ("whitespace-pre-line", json!({}), &["a b", "c d"]),
        ("text-nowrap", json!({}), &["a b", "c d"]),
        ("whitespace-normal", json!({}), &["a b c d"]),
        ("whitespace-nowrap", json!({}), &["a b c d"]),
        // Preserved spaces at a line end hang when the text wraps.
        ("whitespace-pre", json!({}), &["a  b", "  c     d "]),
        ("whitespace-pre-wrap", json!({}), &["a  b", "  c     d"]),
        (
            "",
            json!({ "whiteSpace": "pre-wrap" }),
            &["a  b", "  c     d"],
        ),
        (
            "whitespace-pre",
            json!({ "whiteSpace": "normal" }),
            &["a b c d"],
        ),
    ] {
        let lines = text_lines(&engine, 200, text.clone(), class, style.clone());
        assert_eq!(lines, expected, "{class} {style}");
    }
}

#[test]
fn nowrap_suppresses_soft_wraps_hyphens_and_emergency_breaks() {
    use serde_json::json;

    let engine = strict_engine();
    for text in [
        "Payment is due within fourteen days",
        "CustomerAccountMigrationReference42",
        "Internationalization",
        "Kontoauszugs\u{AD}nummer",
    ] {
        let wrapped = text_lines(
            &engine,
            48,
            json!(text),
            "break-all hyphens-auto",
            json!({}),
        );
        assert!(wrapped.len() > 1, "{text}: {wrapped:?}");
        for (class, style) in [
            (
                "whitespace-nowrap break-all wrap-anywhere hyphens-auto",
                json!({}),
            ),
            ("whitespace-pre wrap-anywhere hyphens-auto", json!({})),
            ("text-nowrap wrap-break-word", json!({})),
            ("wrap-anywhere", json!({ "whiteSpace": "nowrap" })),
        ] {
            let lines = text_lines(&engine, 48, json!(text), class, style.clone());
            assert_eq!(lines, [text], "{class} {style}");
        }
    }
}

#[test]
fn pre_wrap_wraps_between_preserved_spaces() {
    use serde_json::json;

    let engine = strict_engine();
    let lines = text_lines(
        &engine,
        48,
        json!("  one  two  three  four"),
        "whitespace-pre-wrap",
        json!({}),
    );
    assert!(lines.len() > 1, "{lines:?}");
    assert!(lines[0].starts_with("  one"), "{lines:?}");
    // Spaces hang at each wrap and the next line starts with a word.
    assert!(
        lines[1..].iter().all(|line| !line.starts_with(' ')),
        "{lines:?}"
    );
    assert_eq!(lines.join("  "), "  one  two  three  four");
}

#[test]
fn inline_runs_set_their_own_white_space() {
    use serde_json::json;

    let engine = strict_engine();
    let label = json!({"t": "span", "className": "whitespace-nowrap", "text": "net 30 days"});
    let lines = text_lines(
        &engine,
        60,
        json!(["Payment terms are ", label, " after the invoice date"]),
        "wrap-anywhere",
        json!({}),
    );
    assert!(lines.len() > 2, "{lines:?}");
    assert!(
        lines.iter().any(|line| line.contains("net 30 days")),
        "{lines:?}"
    );

    let code = json!({"t": "span", "role": "code", "style": {"whiteSpace": "pre-wrap"}, "text": "git  push\t--tags"});
    let lines = text_lines(&engine, 300, json!(["Run  ", code, "  now"]), "", json!({}));
    // The tab stop counts from the start of the line: column 13 to 16.
    assert_eq!(lines, ["Run git  push   --tags now"]);
}

#[test]
fn the_nearest_common_ancestor_decides_wrapping_between_runs() {
    use serde_json::json;

    let engine = strict_engine();
    let nowrap = |text| json!({"t": "span", "className": "whitespace-nowrap", "text": text});
    let normal = |text| json!({"t": "span", "className": "whitespace-normal", "text": text});
    // Adjacent nowrap siblings: the paragraph between them wraps.
    let lines = text_lines(
        &engine,
        48,
        json!([nowrap("aaaa bbbb "), nowrap("cccc dddd")]),
        "",
        json!({}),
    );
    assert_eq!(lines, ["aaaa bbbb", "cccc dddd"]);
    // A wrapping run inside nowrap text wraps only within itself.
    let lines = text_lines(
        &engine,
        48,
        json!(["aaaa ", normal("bbbb cccc"), " dddd"]),
        "whitespace-nowrap",
        json!({}),
    );
    assert_eq!(lines, ["aaaa bbbb", "cccc dddd"]);
    // The nowrap run's leading space collapses into the paragraph's, so the
    // paragraph and the underlined run meet: their common ancestor wraps.
    let lines = text_lines(
        &engine,
        48,
        json!([
            "aaaa ",
            {"t": "span", "className": "whitespace-nowrap", "text": [
                " ",
                {"t": "span", "className": "underline", "text": "bbbb"},
                " cccc",
            ]},
        ]),
        "",
        json!({}),
    );
    assert_eq!(lines, ["aaaa", "bbbb cccc"]);
}

#[test]
fn page_padding_from_classes_moves_the_content_box() {
    let plain = lines(&render(&page_with_text("", "")));
    let padded = lines(&render(&page_with_text(
        r#""className":"pt-[100pt] pl-[50pt]","#,
        "",
    )));
    assert_close(plain[0].0, 0.0);
    assert_close(padded[0].0, 50.0);
    assert_close(padded[0].1 - plain[0].1, 100.0);
    // `p-4` is 1 rem = 16 px = 12 pt, like the browser at 100 % zoom.
    let spacing = lines(&render(&page_with_text(r#""className":"p-4","#, "")));
    assert_close(spacing[0].0, 12.0);
    // `p-page` is the 20 mm page margin token.
    let page = lines(&render(&page_with_text(r#""className":"px-page","#, "")));
    assert_close(page[0].0, 20.0 * 72.0 / 25.4);
    // Percentages refer to the page width (A4: 595.28 pt).
    let percent = lines(&render(&page_with_text(r#""className":"pl-[10%]","#, "")));
    assert_close(percent[0].0, 59.528);
}

#[test]
fn text_size_and_line_height_from_classes() {
    let output = render(&page_with_text("", r#","className":"text-sm""#));
    assert_eq!(font_sizes(&output), [10.5, 10.5]);
    let lines = lines(&output);
    // `text-sm` pairs line height 1.25 / 0.875 = 15 pt at 10.5 pt.
    assert_close(lines[1].1 - lines[0].1, 15.0);
    let leading = self::lines(&render(&page_with_text(
        "",
        r#","className":"leading-8 text-sm""#,
    )));
    assert_close(leading[1].1 - leading[0].1, 24.0);
    // Without classes: 12 pt with Tailwind preflight's line height 1.5.
    let default = render(&page_with_text("", ""));
    assert_eq!(font_sizes(&default), [12.0, 12.0]);
    let default_lines = self::lines(&default);
    assert_close(default_lines[1].1 - default_lines[0].1, 18.0);
}

#[test]
fn font_sizes_and_line_heights_text_cannot_render_warn_instead_of_failing() {
    // Each value is an `INVALID_VALUE` warning; the text keeps the inherited
    // 12 pt font size and 18 pt line height.
    for (text, path, class) in [
        (
            r#","className":"text-[20000pt]""#,
            "pages[0].children[0]",
            None,
        ),
        (
            r#","style":{"fontSize":20000}"#,
            "pages[0].children[0]",
            None,
        ),
        (
            r#","className":"leading-[1e38]""#,
            "pages[0].children[0]",
            Some("leading-[1e38]"),
        ),
        (
            r#","style":{"lineHeight":1e38}"#,
            "pages[0].children[0].style.lineHeight",
            None,
        ),
        (
            r#","className":"leading-[1e38em]""#,
            "pages[0].children[0]",
            None,
        ),
    ] {
        let input = page_with_text("", text);
        let output = render(&input);
        let summary: Vec<(WarningCode, Option<&str>, Option<&str>)> = output
            .warnings
            .iter()
            .map(|warning| (warning.code(), warning.path(), warning.class()))
            .collect();
        assert_eq!(
            summary,
            [(WarningCode::InvalidValue, Some(path), class)],
            "{text}"
        );
        assert_eq!(font_sizes(&output), [12.0, 12.0], "{text}");
        let lines = lines(&output);
        assert_close(lines[1].1 - lines[0].1, 18.0);
        let error = strict_engine()
            .render(input.as_bytes())
            .expect_err("strict error");
        assert_error(&error, ErrorCode::UnsupportedClass, path);
        assert_eq!(error.warning(), Some(WarningCode::InvalidValue), "{error}");
    }
    // A relative size that grows past the limit keeps its parent's size.
    let output = render(&page_with_text(
        r#""className":"text-[10em]","#,
        r#","className":"text-[200em]""#,
    ));
    assert_eq!(font_sizes(&output), [120.0, 120.0]);
    assert_eq!(output.warnings.len(), 1, "{:?}", output.warnings);
    assert_eq!(output.warnings[0].path(), Some("pages[0].children[0]"));
    assert!(
        output.warnings[0].message().contains("24000 pt"),
        "{}",
        output.warnings[0]
    );
}

#[test]
fn negative_font_sizes_warn_and_keep_the_inherited_size() {
    // CSS rejects a negative font size: the declaration is dropped with an
    // `INVALID_VALUE` warning instead of hiding the text at size zero.
    for (text, path, class) in [
        (
            r#","className":"text-[-12px]""#,
            "pages[0].children[0]",
            Some("text-[-12px]"),
        ),
        (
            r#","style":{"fontSize":-5}"#,
            "pages[0].children[0].style.fontSize",
            None,
        ),
        (
            r#","style":{"fontSize":"-1rem"}"#,
            "pages[0].children[0].style.fontSize",
            None,
        ),
    ] {
        let output = render(&page_with_text("", text));
        let summary: Vec<(WarningCode, Option<&str>, Option<&str>)> = output
            .warnings
            .iter()
            .map(|warning| (warning.code(), warning.path(), warning.class()))
            .collect();
        assert_eq!(
            summary,
            [(WarningCode::InvalidValue, Some(path), class)],
            "{text}"
        );
        assert_eq!(font_sizes(&output), [12.0, 12.0], "{text}");
    }
}

#[test]
fn inline_font_size_changes_only_its_span_and_spaces_collapse_across_boundaries() {
    let output = render(
        r#"{"v":1,"pages":[{"children":[{"t":"text","style":{"fontSize":"10pt"},"text":[
            "Alpha  \t", {"t":"span","text":"  Bravo  ","style":{"fontSize":"26pt"}}, "  Charlie"
        ]}]}]}"#,
    );
    assert_eq!(font_sizes(&output), [10.0, 26.0, 10.0]);
    assert_eq!(common::extract::lines(&output.pdf), ["Alpha Bravo Charlie"]);
}

#[test]
fn nested_inline_page_numbers_resolve_after_pagination() {
    let output = render(
        r#"{"v":1,"pages":[{"numbering":{"start":9},"children":[
            {"t":"text","text":"First"},
            {"t":"text","className":"break-before-page","text":["Page ",
                {"t":"span","text":[{"t":"span","className":"font-bold","text":[{"t":"pageNumber"}]}]},
                " of ",{"t":"totalPages"}]}
        ]}]}"#,
    );
    assert_eq!(output.page_count, 2);
    assert_eq!(
        common::extract::lines(&output.pdf),
        ["First", "Page 10 of 2"]
    );
}

#[test]
fn text_properties_inherit_from_page_and_views() {
    let input = r##"{"v":1,"pages":[{"className":"text-[#336699] text-[20pt]/[1.2]","children":[
        {"t":"view","className":"text-[#ff0000]","children":[{"t":"text","text":"Red"}]},
        {"t":"text","text":"Page color"},
        {"t":"text","text":"Own","className":"text-[#00ff00] text-[0.5em]"}
    ]}]}"##;
    let output = render(input);
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
    let contents = page_contents(&output.pdf);
    assert_eq!(
        fills(&contents[0]),
        [[1.0, 0.0, 0.0], [0.2, 0.4, 0.6], [0.0, 1.0, 0.0]]
    );
    assert_eq!(font_sizes(&output), [20.0, 20.0, 10.0]);
    // A unitless line height inherits as a multiplier: 1.2 × own font size,
    // so the 10 pt line is 12 pt high and the 20 pt lines 24 pt.
    let lines = lines(&output);
    assert_close(lines[1].1 - lines[0].1, 24.0);
    let own = self::lines(&render(
        r##"{"v":1,"pages":[{"className":"text-[20pt]/[1.2]","children":[
            {"t":"text","text":"a\nb","className":"text-[0.5em]"}]}]}"##,
    ));
    assert_close(own[1].1 - own[0].1, 12.0);
}

#[test]
fn palette_colors_and_opacity_reach_the_pdf() {
    let output = render(&page_with_text(
        r#""className":"bg-paper text-ink","#,
        r#","className":"text-gray-500/50""#,
    ));
    let pdf = String::from_utf8_lossy(&output.pdf);
    assert!(pdf.contains("/ca 0.5"), "fill opacity in an ExtGState");
    let contents = page_contents(&output.pdf);
    let fills = fills(&contents[0]);
    // The white page background, then the gray text.
    assert_eq!(fills[0], [1.0, 1.0, 1.0]);
    assert!(fills[1][0] > 0.35 && fills[1][0] < 0.5, "{:?}", fills[1]);
}

#[test]
fn page_background_repeats_on_overflow_pages() {
    let lines = vec!["Line"; 60].join("\\n");
    let input = format!(
        r##"{{"v":1,"pages":[{{"size":"A5","className":"bg-[#ff0000] py-[100pt]","children":[{{"t":"text","text":"{lines}"}}]}}]}}"##
    );
    let output = render(&input);
    // 18 pt lines between 100 pt padding: (595.28 - 200) / 18 = 21 lines a page.
    assert_eq!(output.page_count, 3);
    assert_eq!(page_count(&output.pdf), 3);
    for content in page_contents(&output.pdf) {
        assert!(
            content.contains("1 0 0 rg 0 0 m 419.53 0 l"),
            "background on every page: {content}"
        );
    }
}

#[test]
fn typed_style_wins_over_classes_and_loses_to_important_ones() {
    let style = |class: &str| {
        lines(&render(&page_with_text(
            &format!(r#""className":"{class}","style":{{"paddingTop":30,"paddingLeft":"1in"}},"#),
            "",
        )))
    };
    let normal = style("pt-[10pt] pl-[5pt]");
    let plain = lines(&render(&page_with_text("", "")));
    assert_close(normal[0].1 - plain[0].1, 30.0);
    assert_close(normal[0].0, 72.0);
    let important = style("pt-[10pt]! pl-[5pt]");
    assert_close(important[0].1 - plain[0].1, 10.0);
    let output = render(&page_with_text(
        "",
        r#","style":{"fontSize":"20pt","lineHeight":2,"color":"rgb(0 0 255)"}"#,
    ));
    assert_eq!(font_sizes(&output), [20.0, 20.0]);
    let text_lines = lines(&output);
    assert_close(text_lines[1].1 - text_lines[0].1, 40.0);
    assert_eq!(fills(&page_contents(&output.pdf)[0])[0], [0.0, 0.0, 1.0]);
}

#[test]
fn warnings_carry_code_path_class_and_suggestion() {
    let input = r#"{"v":1,"pages":[{"className":"p-4 hover:p-8","children":[
        {"t":"text","text":"a","className":"pading-4 cursor-pointer"},
        {"t":"text","text":"b","className":"pading-4"},
        {"t":"view","className":"w-[42xx]","style":{"color":"nope"}}
    ]}]}"#;
    let output = render(input);
    let summary: Vec<(WarningCode, Option<&str>, Option<&str>)> = output
        .warnings
        .iter()
        .map(|warning| (warning.code(), warning.path(), warning.class()))
        .collect();
    assert_eq!(
        summary,
        [
            (
                WarningCode::IgnoredVariant,
                Some("pages[0]"),
                Some("hover:p-8")
            ),
            (
                WarningCode::UnknownClass,
                Some("pages[0].children[0]"),
                Some("pading-4")
            ),
            (
                WarningCode::NoEffect,
                Some("pages[0].children[0]"),
                Some("cursor-pointer")
            ),
            (
                WarningCode::InvalidValue,
                Some("pages[0].children[2]"),
                Some("w-[42xx]")
            ),
            (
                WarningCode::InvalidValue,
                Some("pages[0].children[2].style.color"),
                None
            ),
        ],
        "the repeated `pading-4` is reported once"
    );
    let unknown = &output.warnings[1];
    assert_eq!(unknown.suggestion(), Some("p-4"));
    assert_eq!(
        unknown.to_string(),
        "UNKNOWN_CLASS: `pading-4`: unknown class; did you mean `p-4`? (at pages[0].children[0])"
    );
    assert_eq!(
        engine().render(input.as_bytes()).expect("render"),
        output.pdf
    );
}

#[test]
fn strict_mode_turns_class_and_value_problems_into_errors() {
    for (class_name, path, warning) in [
        (
            r#""className":"pading-4""#,
            "pages[0]",
            WarningCode::UnknownClass,
        ),
        (
            r#""className":"w-[42xx]""#,
            "pages[0]",
            WarningCode::InvalidValue,
        ),
        (
            r#""className":"drop-shadow-md""#,
            "pages[0]",
            WarningCode::UnsupportedClass,
        ),
        (
            r#""style":{"color":"nope"}"#,
            "pages[0].style.color",
            WarningCode::InvalidValue,
        ),
    ] {
        let input = format!(r#"{{"v":1,"pages":[{{{class_name}}}]}}"#);
        let error = strict_engine()
            .render(input.as_bytes())
            .expect_err("strict error");
        assert_error(&error, ErrorCode::UnsupportedClass, path);
        assert_eq!(error.warning(), Some(warning), "{error}");
    }
    let error = strict_engine()
        .render(br#"{"v":1,"pages":[{"className":"pading-4"}]}"#)
        .expect_err("strict error");
    // The bindings read the code and the warning's code from the front.
    assert_eq!(
        error.to_string(),
        "UNSUPPORTED_CLASS[UNKNOWN_CLASS]: `pading-4`: unknown class; did you mean `p-4`? (at pages[0])"
    );
    // Screen variants and classes without paper meaning stay warnings, so
    // components shared with a web UI also render in strict mode.
    let output = strict_engine()
        .render_detailed(br#"{"v":1,"pages":[{"className":"p-4 sm:p-8 cursor-pointer"}]}"#)
        .expect("render");
    let codes: Vec<WarningCode> = output
        .warnings
        .iter()
        .map(rentnerpdf::Warning::code)
        .collect();
    assert_eq!(codes, [WarningCode::IgnoredVariant, WarningCode::NoEffect]);
}

#[test]
fn sibling_variants_style_alternating_nodes() {
    let input = r##"{"v":1,"pages":[{"children":[
        {"t":"text","text":"1","className":"odd:text-[#ff0000] even:text-[#0000ff] last:text-[#00ff00]"},
        {"t":"text","text":"2","className":"odd:text-[#ff0000] even:text-[#0000ff] last:text-[#00ff00]"},
        {"t":"text","text":"3","className":"odd:text-[#ff0000] even:text-[#0000ff] last:text-[#00ff00]"}
    ],"className":"first:bg-[#ffff00]"},{"className":"first:bg-[#ffff00]"}]}"##;
    let output = render(input);
    let contents = page_contents(&output.pdf);
    // The last row is also odd, and `odd:` rules come after `last:` rules in
    // Tailwind's variant order, so it stays red.
    assert_eq!(
        fills(&contents[0]),
        [
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0]
        ]
    );
    assert_eq!(contents.len(), 1, "only the first page has a background");
}

#[test]
fn class_strings_over_the_limits_are_rejected() {
    let limited = Engine::new(EngineOptions {
        limits: Limits {
            max_class_name_bytes: 16,
            max_classes: 2,
            ..Limits::default()
        },
        ..EngineOptions::default()
    })
    .expect("engine");
    let long = limited
        .render(br#"{"v":1,"pages":[{"className":"p-4 m-4 w-full h-full"}]}"#)
        .expect_err("too long");
    assert_error(&long, ErrorCode::LimitExceeded, "pages[0].className");
    let many = limited
        .render(br#"{"v":1,"pages":[{"children":[{"t":"view","className":"p-1 p-2 p-3"}]}]}"#)
        .expect_err("too many classes");
    assert_error(
        &many,
        ErrorCode::LimitExceeded,
        "pages[0].children[0].className",
    );
}

#[test]
fn typed_style_is_validated_by_the_decoder() {
    for input in [
        r#"{"v":1,"pages":[{"style":{"colour":"red"}}]}"#,
        r#"{"v":1,"pages":[{"style":{"display":"table"}}]}"#,
        r#"{"v":1,"pages":[{"style":{"fontWeight":"bold"}}]}"#,
    ] {
        let error = engine().render(input.as_bytes()).expect_err(input);
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{input}");
    }
}

#[test]
fn line_height_normal_uses_the_font_metrics() {
    let output = render(&page_with_text("", r#","className":"leading-[normal]""#));
    let lines = lines(&output);
    // Noto Sans: ascender 1.069 + descender 0.293 per em at 12 pt.
    assert_close(lines[1].1 - lines[0].1, (1.069 + 0.293) * 12.0);
}

#[test]
fn font_classes_select_faces_of_the_family() {
    let engine = engine_with(noto_sans_family(), Vec::new());
    let render = |class: &str| {
        let input = page_with_text("", &format!(r#","className":"{class}""#));
        engine.render(input.as_bytes()).expect("render")
    };
    let bold_italic = render("font-bold italic");
    assert!(contains(&bold_italic, "NotoSans-BoldItalic"));
    let regular = render("font-[Noto_Sans]");
    assert!(contains(&regular, "NotoSans-Regular"));
    assert!(!contains(&regular, "NotoSans-Bold"));
    // Inherited from the page, overridden by the typed style of the text.
    let inherited = engine
        .render(
            page_with_text(
                r#""className":"font-bold","#,
                r#","style":{"fontWeight":400,"fontStyle":"italic"}"#,
            )
            .as_bytes(),
        )
        .expect("render");
    assert!(contains(&inherited, "NotoSans-Italic"));
    assert!(!contains(&inherited, "NotoSans-Bold"));
}

#[test]
fn alignment_and_line_width_follow_the_content_box() {
    let x = |page: &str, text: &str| lines(&render(&page_with_text(page, text)))[0].0;
    let start = x(r#""className":"px-[100pt]","#, "");
    let center = x(
        r#""className":"px-[100pt]","#,
        r#","className":"text-center""#,
    );
    let right = x(
        r#""className":"px-[100pt]","#,
        r#","className":"text-right""#,
    );
    assert_close(start, 100.0);
    assert!(start < center && center < right, "{start} {center} {right}");
    // The line box ends at the right padding: A4 595.28 pt minus 100 pt.
    assert!(right < 495.28 && right > 400.0, "{right}");
    // Narrower content boxes wrap into more lines.
    let words = vec!["word"; 60].join(" ");
    let count = |class: &str| {
        let input = format!(
            r#"{{"v":1,"pages":[{{"className":"{class}","children":[{{"t":"text","text":"{words}"}}]}}]}}"#
        );
        lines(&render(&input)).len()
    };
    assert!(count("px-[200pt]") > count("px-0"));
}

#[test]
fn line_breaking_classes_and_typed_style_reach_the_text_pipeline() {
    let words = "Zahlungserinnerung Rechnungsbetrag Lieferbedingungen ".repeat(8);
    let pdf = |text: &str| {
        let input = format!(
            r#"{{"v":1,"meta":{{"lang":"de"}},"pages":[{{"className":"px-[220pt]","children":[{{"t":"text","text":"{words}"{text}}}]}}]}}"#
        );
        render(&input)
    };
    let plain = pdf("");
    for (classes, style) in [
        (
            "hyphens-auto text-justify text-pretty",
            r#"{"hyphens":"auto","textAlign":"justify","textWrapStyle":"pretty"}"#,
        ),
        ("text-balance", r#"{"textWrapStyle":"balance"}"#),
        ("hyphens-none", r#"{"hyphens":"none"}"#),
    ] {
        let from_classes = pdf(&format!(r#","className":"{classes}""#));
        let from_style = pdf(&format!(r#","style":{style}"#));
        assert!(
            from_classes.warnings.is_empty(),
            "{:?}",
            from_classes.warnings
        );
        assert!(from_classes.pdf == from_style.pdf, "{classes}");
        if classes.starts_with("hyphens-auto") {
            assert!(from_classes.pdf != plain.pdf, "{classes}");
        }
    }
    // Hyphenation makes lines; justified lines start at the content box.
    let hyphenated = pdf(r#","className":"hyphens-auto text-justify""#);
    assert!(lines(&hyphenated).len() <= lines(&plain).len());
    assert!(
        lines(&hyphenated)
            .iter()
            .all(|&(x, _)| (x - 220.0).abs() < 0.01)
    );
}

#[test]
fn hyphens_auto_without_patterns_has_no_effect_and_warns() {
    let document = |lang: &str, view_lang: &str| {
        format!(
            r#"{{"v":1{lang},"pages":[{{"children":[{{"t":"view"{view_lang},"className":"hyphens-auto","children":[{{"t":"text","text":"Silbentrennung"}}]}}]}}]}}"#
        )
    };
    let warnings = |input: &str| {
        let output = strict_engine()
            .render_detailed(input.as_bytes())
            .expect("NO_EFFECT is no strict error");
        output
            .warnings
            .iter()
            .map(|warning| {
                (
                    warning.code(),
                    warning.path().map(str::to_owned),
                    warning.message().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let without = warnings(&document("", ""));
    assert_eq!(without.len(), 1);
    assert_eq!(without[0].0, WarningCode::NoEffect);
    assert_eq!(
        without[0].1.as_deref(),
        Some("pages[0].children[0].children[0]")
    );
    assert!(
        without[0].2.contains("needs a language"),
        "{}",
        without[0].2
    );

    let unsupported = warnings(&document(r#","meta":{"lang":"ja"}"#, ""));
    assert_eq!(unsupported.len(), 1);
    assert!(unsupported[0].2.contains("`ja`"), "{}", unsupported[0].2);

    // The document's, a view's or the text's own language counts.
    assert!(warnings(&document(r#","meta":{"lang":"de-DE"}"#, "")).is_empty());
    assert!(warnings(&document(r#","meta":{"lang":"ja"}"#, r#","lang":"en""#)).is_empty());
}

#[test]
fn table_cells_take_vertical_align_utilities_and_column_widths_warn() {
    let input = r#"{"v":1,"pages":[{"children":[{"t":"table",
        "columns":[{"width":"abc"},{"width":"1fr"}],
        "children":[{"t":"row","className":"align-bottom","children":[
            {"t":"cell","className":"align-top align-[4px]","children":[{"t":"text","text":"a"}]},
            {"t":"cell","style":{"verticalAlign":"middle"},"children":[{"t":"text","text":"b"}]}
        ]}]}]}]}"#;
    let output = render(input);
    let summary: Vec<(WarningCode, Option<&str>, Option<&str>)> = output
        .warnings
        .iter()
        .map(|warning| (warning.code(), warning.path(), warning.class()))
        .collect();
    assert_eq!(
        summary,
        [
            (
                WarningCode::InvalidValue,
                Some("pages[0].children[0].columns[0].width"),
                None
            ),
            (
                WarningCode::UnsupportedClass,
                Some("pages[0].children[0].children[0].children[0]"),
                Some("align-[4px]")
            ),
        ]
    );
    assert!(
        output.warnings[1].message().contains("align-top"),
        "{}",
        output.warnings[1]
    );
}
