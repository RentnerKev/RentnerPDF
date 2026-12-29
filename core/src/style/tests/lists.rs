//! `list-*` and `marker:*`: which items get a marker, with which number and
//! in which style.

use super::{app_system, issue, style, system};
use crate::ir::Document;
use crate::style::document::LineHeight;
use crate::style::list::{ListStylePosition, ListStyleType, MarkerContent, Numbering, Symbol};
use crate::style::text_decoration::TextDecorations;
use crate::style::{DocumentStyles, style_document};
use crate::warning::{Warning, WarningCode};

fn styled(content: &str) -> (DocumentStyles, Vec<Warning>) {
    let json = format!(r#"{{"v":1,"pages":[{{"children":[{content}]}}]}}"#);
    let document = Document::from_json(json.as_bytes()).expect("a document");
    style_document(&document, &system(), false).expect("styles")
}

/// The markers of a page in the order of their items; drawn ones as the
/// character that stands for them.
fn markers(content: &str) -> Vec<String> {
    let (styles, warnings) = styled(content);
    assert!(warnings.is_empty(), "{warnings:?}");
    written(&styles)
}

fn written(styles: &DocumentStyles) -> Vec<String> {
    styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.marker)
        .map(|id| match &styles.pools.marker(id).content {
            MarkerContent::Text(text) => text.to_string(),
            MarkerContent::Symbol(symbol) => symbol.character().to_owned(),
        })
        .collect()
}

fn list(attributes: &str, items: &str) -> String {
    format!(r#"{{"t":"view","role":"list",{attributes},"children":[{items}]}}"#)
}

fn item(attributes: &str) -> String {
    format!(r#"{{"t":"text","role":"listitem","text":"a"{attributes}}}"#)
}

fn items(count: usize) -> String {
    vec![item(""); count].join(",")
}

#[test]
fn items_in_a_hidden_box_are_not_counted() {
    let hidden = |class: &str, children: &str| {
        format!(r#"{{"t":"view","className":"{class}","children":[{children}]}}"#)
    };
    let decimal = r#""className":"list-decimal""#;
    let table = |table: &str, row: &str, cell: &str| {
        format!(
            r#"{{"t":"table","className":"{table}","children":[{{"t":"row","className":"{row}","children":[{{"t":"cell","className":"{cell}","children":[{}]}}]}}]}}"#,
            item("")
        )
    };
    for before in [
        hidden("hidden", &item("")),
        hidden("hidden", &hidden("", &items(2))),
        table("hidden", "", ""),
        table("", "hidden", ""),
        table("", "", "hidden"),
    ] {
        let content = list(decimal, &format!("{before},{}", item("")));
        assert_eq!(markers(&content), ["1. "], "{before}");
    }
    let shown = format!("{},{}", hidden("invisible", &item("")), item(""));
    assert_eq!(markers(&list(decimal, &shown)), ["1. ", "2. "]);
    // A list with nothing but hidden items still has markers.
    assert!(markers(&list(decimal, &hidden("hidden", &item("")))).is_empty());
}

#[test]
fn quoted_markers_are_shown_as_they_are() {
    for content in [
        list(r#""style":{"listStyleType":"'var(--missing)'"}"#, &item("")),
        list(r#""className":"list-['var(--missing)']""#, &item("")),
    ] {
        assert_eq!(markers(&content), ["var(--missing)"], "{content}");
    }
}

#[test]
fn classes_set_the_marker_as_in_tailwind() {
    let system = system();
    let kind = |classes| style(&system, classes).list.and_then(|list| list.kind);
    for (classes, expected) in [
        ("list-disc", ListStyleType::Symbol(Symbol::Disc)),
        ("list-decimal", ListStyleType::Numbers(Numbering::Decimal)),
        ("list-disc list-none", ListStyleType::None),
        ("list-[square]", ListStyleType::Symbol(Symbol::Square)),
        (
            "list-[upper-roman]",
            ListStyleType::Numbers(Numbering::UpperRoman),
        ),
        ("list-['→_']", ListStyleType::Text("→ ".into())),
        ("list-[circle]", ListStyleType::Symbol(Symbol::Circle)),
    ] {
        assert_eq!(kind(classes), Some(expected), "{classes}");
    }
    let position = |classes| style(&system, classes).list.and_then(|list| list.position);
    assert_eq!(position("list-inside"), Some(ListStylePosition::Inside));
    assert_eq!(
        position("list-inside list-outside"),
        Some(ListStylePosition::Outside)
    );
    assert_eq!(style(&system, "p-4").list, None);
}

#[test]
fn unknown_markers_are_reported_with_a_hint() {
    let system = system();
    for (class, code, hint) in [
        ("list-square", WarningCode::InvalidValue, "list-[square]"),
        ("list-bullet", WarningCode::InvalidValue, "is not a marker"),
        ("list-[hebrew]", WarningCode::InvalidValue, "`lower-alpha`"),
        ("list-image-none", WarningCode::UnsupportedClass, "images"),
        ("list-item", WarningCode::UnsupportedClass, "listitem"),
        ("marker:p-4", WarningCode::NoEffect, "only a color, fonts"),
    ] {
        let issue = issue(&system, class);
        assert_eq!(issue.code, code, "{class}");
        assert!(issue.message.contains(hint), "{class}: {}", issue.message);
    }
}

#[test]
fn items_are_numbered_from_the_start_of_their_list() {
    let decimal = r#""className":"list-decimal""#;
    assert_eq!(markers(&list(decimal, &items(3))), ["1. ", "2. ", "3. "]);
    let start = format!(r#"{decimal},"start":-1"#);
    assert_eq!(markers(&list(&start, &items(3))), ["-1. ", "0. ", "1. "]);
    let last = format!(r#"{decimal},"start":{}"#, i32::MAX);
    assert_eq!(
        markers(&list(&last, &items(2))),
        ["2147483647. ", "2147483648. "]
    );
    let typed = r#""style":{"listStyleType":"lower-alpha"}"#;
    assert_eq!(markers(&list(typed, &items(2))), ["a. ", "b. "]);
}

#[test]
fn a_list_in_an_item_has_its_own_numbers_and_markers() {
    let inner = list(r#""className":"list-[lower-alpha]""#, &items(2));
    let plain = list(r#""className":"pl-4""#, &items(2));
    let outer = format!(
        r#"{},{{"t":"view","role":"listitem","children":[{{"t":"text","text":"a"}},{inner},{plain}]}},{}"#,
        item(""),
        item("")
    );
    // As with Tailwind's preflight, the list without a class has no markers.
    assert_eq!(
        markers(&list(r#""className":"list-decimal""#, &outer)),
        ["1. ", "2. ", "a. ", "b. ", "3. "]
    );
}

#[test]
fn items_without_a_marker_count_and_other_boxes_do_not() {
    let content = [
        item(r#","className":"list-none""#),
        item(r#","className":"list-disc""#),
        r#"{"t":"text","text":"no item"}"#.to_owned(),
        r#"{"t":"view","role":"listitem","className":"flex","children":[]}"#.to_owned(),
        item(r#","className":"hidden""#),
        // Items can be in other boxes.
        format!(r#"{{"t":"view","children":[{}]}}"#, item("")),
    ]
    .join(",");
    assert_eq!(
        markers(&list(r#""className":"list-decimal""#, &content)),
        ["•", "3. "]
    );
}

#[test]
fn markers_take_the_text_style_of_their_item_and_marker_classes() {
    let content = list(
        r#""className":"list-decimal text-sm marker:text-red-500 marker:font-bold""#,
        &[
            item(r#","className":"text-blue-500 underline uppercase indent-4""#),
            item(r#","className":"text-lg marker:text-green-500""#),
            item(r#","className":"marker:text-2xl""#),
            item(r#","className":"marker:leading-10""#),
        ]
        .join(","),
    );
    let (styles, warnings) = styled(&content);
    assert!(warnings.is_empty(), "{warnings:?}");
    let looks: Vec<_> = styles.pages[0]
        .nodes
        .iter()
        .filter_map(|node| node.marker)
        .map(|id| {
            let style = styles.pools.text(styles.pools.marker(id).text);
            let paragraph = &style.paragraph;
            assert_eq!(style.decorations, TextDecorations::default());
            assert!(paragraph.text_indent.is_zero());
            (
                style.color.to_hex(),
                paragraph.font_size,
                style.line_height,
                paragraph.font_weight,
            )
        })
        .collect();
    assert_eq!(
        looks,
        [
            ("#fb2c36".to_owned(), 10.5, LineHeight::Points(15.0), 700),
            ("#00c950".to_owned(), 13.5, LineHeight::Points(21.0), 700),
            ("#fb2c36".to_owned(), 18.0, LineHeight::Points(24.0), 700),
            ("#fb2c36".to_owned(), 10.5, LineHeight::Points(30.0), 700),
        ]
    );
}

#[test]
fn sizes_that_no_marker_can_have_are_reported() {
    for (class, message) in [
        ("marker:text-[1e30px]", "font size"),
        ("marker:leading-[1e39px]", "line height"),
    ] {
        let attributes = format!(r#""className":"list-decimal text-sm {class}""#);
        let (styles, warnings) = styled(&list(&attributes, &items(2)));
        assert_eq!(warnings.len(), 1, "{class}: {warnings:?}");
        assert_eq!(warnings[0].code(), WarningCode::InvalidValue);
        assert!(warnings[0].message().contains(message), "{warnings:?}");
        for id in styles.pages[0].nodes.iter().filter_map(|node| node.marker) {
            let style = styles.pools.text(styles.pools.marker(id).text);
            assert!((style.paragraph.font_size - 10.5).abs() < 0.01);
            assert_eq!(style.line_height, LineHeight::Points(15.0));
        }
    }
}

#[test]
fn theme_markers_have_a_class() {
    let system = app_system();
    assert_eq!(
        issue(&system, "list-dash").code,
        WarningCode::InvalidValue,
        "without the theme"
    );
    let (theme, issues) = crate::style::theme::Theme::from_sources(
        crate::style::units::UnitContext::default(),
        &["@theme { --list-style-type-dash: \"– \"; }"],
    );
    assert!(issues.is_empty(), "{issues:?}");
    let system = crate::style::StyleSystem::with_theme(std::sync::Arc::new(theme));
    assert_eq!(
        style(&system, "list-dash").list.and_then(|list| list.kind),
        Some(ListStyleType::Text("– ".into()))
    );
}

#[test]
fn markers_and_numbers_without_an_effect_are_reported() {
    for (content, message) in [
        (
            r#"{"t":"view","className":"list-disc","children":[{"t":"text","text":"a"}]}"#
                .to_owned(),
            "no item takes it",
        ),
        (
            list(
                r#""className":"list-disc""#,
                r#"{"t":"text","text":"without a role"}"#,
            ),
            "no item takes it",
        ),
        (
            format!(
                r#"{{"t":"view","className":"list-disc","children":[{}]}}"#,
                items(1)
            ),
            "no item takes it",
        ),
        (
            r#"{"t":"view","start":3,"children":[]}"#.to_owned(),
            "`start` has no effect",
        ),
    ] {
        let (styles, warnings) = styled(&content);
        assert!(written(&styles).is_empty(), "{content}");
        assert_eq!(warnings.len(), 1, "{content}: {warnings:?}");
        assert_eq!(warnings[0].code(), WarningCode::NoEffect);
        assert!(warnings[0].message().contains(message), "{warnings:?}");
    }
    // So are those that no item shows for now.
    for (attributes, content) in [
        (
            r#""className":"list-disc""#,
            item(r#","className":"hidden""#),
        ),
        (r#""className":"list-['']""#, items(2)),
    ] {
        assert!(markers(&list(attributes, &content)).is_empty());
    }
    // An empty list and one that sets no marker are fine.
    for attributes in [r#""className":"list-disc""#, r#""className":"list-none""#] {
        assert!(markers(&list(attributes, "")).is_empty());
    }
    assert!(markers(&list(r#""className":"list-none""#, &items(2))).is_empty());
}
