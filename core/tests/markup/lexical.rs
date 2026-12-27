//! Lexical rules: tags, attributes, character references, comments.

use rentnerpdf::ErrorCode;
use rentnerpdf::ir::{Node, TextContent};

use crate::support::{decode, error, page};

fn first_text(markup: &str) -> TextContent {
    let document = decode(markup).expect("valid markup");
    match document.pages[0].children.first() {
        Some(Node::Text(text)) => text.text.clone(),
        other => panic!("expected a text node, got {other:?}"),
    }
}

#[test]
fn character_references_decode_in_text_and_attributes() {
    let text = first_text(&page(
        r#"<rpdf-text class="a&amp;b &quot;c&quot; &#x27;d&#x27;">&lt;Tom &amp; Jerry&gt; &quot;&#x27;&apos;&nbsp;&#169;&#x1F600;</rpdf-text>"#,
    ));
    assert_eq!(
        text,
        TextContent::Plain("<Tom & Jerry> \"''\u{a0}©😀".to_owned())
    );
    let document = decode(&page(
        r#"<rpdf-view class="a&amp;b &quot;c&quot; &#x27;d&#x27;"></rpdf-view>"#,
    ))
    .expect("valid markup");
    let Some(Node::View(view)) = document.pages[0].children.first() else {
        panic!("expected a view");
    };
    assert_eq!(view.class_name.as_deref(), Some("a&b \"c\" 'd'"));
}

#[test]
fn unsupported_or_broken_references_are_rejected() {
    for text in [
        "&copy;",
        "Tom & Jerry",
        "&amp",
        "&#0;",
        "&#xD800;",
        "&#x110000;",
        "&#12a;",
        "&#;",
        "&#x;",
        "&averyveryverylongname;",
    ] {
        let error = error(&page(&format!("<rpdf-text>{text}</rpdf-text>")));
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{text}: {error}");
        assert_eq!(
            error.path(),
            Some("pages[0].children[0]"),
            "{text}: {error}"
        );
    }
}

#[test]
fn comments_are_ignored_and_text_around_them_merges() {
    let text = first_text(&page(
        "<rpdf-text>No. <!-- -->2026<!--$-->-<!--/$-->0815<!-- anything else --></rpdf-text>",
    ));
    assert_eq!(text, TextContent::Plain("No. 2026-0815".to_owned()));
    // Comments may also stand between boxes and around the document.
    let document = decode(
        "<!--$--><rpdf-document><!-- --><rpdf-page><!-- x --></rpdf-page></rpdf-document><!--/$-->",
    )
    .expect("valid markup");
    assert_eq!(document.pages.len(), 1);
}

#[test]
fn malformed_tags_are_rejected() {
    let cases = [
        page("<rpdf-view/>"),
        page("<rpdf-view />"),
        page("<rpdf-view class='x'></rpdf-view>"),
        page("<rpdf-view class=x></rpdf-view>"),
        page("<rpdf-view class></rpdf-view>"),
        page(r#"<rpdf-view class="x"id="y"></rpdf-view>"#),
        page(r#"<rpdf-view class="x></rpdf-view>"#),
        page("<rpdf-view"),
        page("</ rpdf-view>"),
        page("<rpdf-text>1 < 2</rpdf-text>"),
        page("<RPDF-VIEW></RPDF-VIEW>"),
        page("<!DOCTYPE html>"),
        page("<rpdf-text>a<!-- unclosed</rpdf-text>"),
        "<?xml version=\"1.0\"?><rpdf-document></rpdf-document>".to_owned(),
    ];
    for markup in cases {
        let error = error(&markup);
        assert_eq!(
            error.code(),
            ErrorCode::InvalidDocument,
            "{markup}: {error}"
        );
    }
}

#[test]
fn elements_outside_the_vocabulary_are_rejected() {
    for markup in [
        page("<div></div>"),
        page("<template></template>"),
        page("<script></script>"),
    ] {
        let error = error(&markup);
        assert_eq!(
            error.code(),
            ErrorCode::InvalidDocument,
            "{markup}: {error}"
        );
        assert!(error.message().contains("not an element"), "{error}");
    }
}

#[test]
fn unknown_duplicate_and_invalid_attributes_are_rejected() {
    let cases = [
        (page(r#"<rpdf-view colour="red"></rpdf-view>"#), "no attribute `colour`"),
        (page(r#"<rpdf-view className="x"></rpdf-view>"#), "no attribute `className`"),
        (page(r#"<rpdf-view style="color:red"></rpdf-view>"#), "no attribute `style`"),
        (page(r#"<rpdf-view id="a" id="b"></rpdf-view>"#), "twice"),
        (page(r#"<rpdf-view style-json="{&quot;colour&quot;:1}"></rpdf-view>"#), "colour"),
        (page(r#"<rpdf-view markers="nope"></rpdf-view>"#), "markers"),
        (page(r#"<rpdf-view debug="x1"></rpdf-view>"#), "debug id"),
        (page(r#"<rpdf-image></rpdf-image>"#), "needs the attribute `asset`"),
        (page(r#"<rpdf-image asset="-1"></rpdf-image>"#), "not an integer"),
        (page(r#"<rpdf-image asset="+1"></rpdf-image>"#), "not an integer"),
        (page(r#"<rpdf-image asset=" 1"></rpdf-image>"#), "not an integer"),
        (page(r#"<rpdf-image asset="4294967296"></rpdf-image>"#), "out of range"),
        (page(r#"<rpdf-table repeat-header="yes"></rpdf-table>"#), "not a boolean"),
        (
            page(r#"<rpdf-table><rpdf-row><rpdf-cell col-span="70000"></rpdf-cell></rpdf-row></rpdf-table>"#),
            "out of range",
        ),
        (
            page(r#"<rpdf-table><rpdf-row><rpdf-cell value="1.5"></rpdf-cell></rpdf-row></rpdf-table>"#),
            "not an integer",
        ),
        (page(r#"<rpdf-text><rpdf-marker></rpdf-marker></rpdf-text>"#), "needs the attribute `name`"),
        (
            page(r#"<rpdf-text><rpdf-page-number format="roman"></rpdf-page-number></rpdf-text>"#),
            "roman",
        ),
        (
            r#"<rpdf-document><rpdf-page size="A9"></rpdf-page></rpdf-document>"#.to_owned(),
            "A9",
        ),
        (
            r#"<rpdf-document><rpdf-page orientation="Landscape"></rpdf-page></rpdf-document>"#.to_owned(),
            "Landscape",
        ),
        (
            r#"<rpdf-document><rpdf-page first="{&quot;header&quot;:null}"></rpdf-page></rpdf-document>"#.to_owned(),
            "header",
        ),
        (
            r#"<rpdf-document keywords="a,b"><rpdf-page></rpdf-page></rpdf-document>"#.to_owned(),
            "keywords",
        ),
    ];
    for (markup, expected) in cases {
        let error = error(&markup);
        assert_eq!(
            error.code(),
            ErrorCode::InvalidDocument,
            "{markup}: {error}"
        );
        assert!(error.message().contains(expected), "{markup}: {error}");
    }
}

#[test]
fn invalid_attribute_values_are_described_in_words() {
    for (markup, message) in [
        (
            r#"<rpdf-document><rpdf-page size="A9"></rpdf-page></rpdf-document>"#,
            r#"attribute `size` of <rpdf-page>: invalid value "A9", expected one of "A0", "A1", "A2", "A3", "A4", "A5", "A6", "B4", "B5", "Letter", "Legal", "Tabloid" or a size such as { width: "100mm", height: "62mm" }"#,
        ),
        (
            r#"<rpdf-document><rpdf-page size="{&quot;width&quot;:&quot;5rem&quot;,&quot;height&quot;:9}"></rpdf-page></rpdf-document>"#,
            r#"attribute `size` of <rpdf-page>: `width`: invalid value "5rem", expected a number of points or a length such as "100mm" (mm, cm, in, pt or px)"#,
        ),
        (
            r#"<rpdf-document><rpdf-page style-json="&quot;red&quot;"></rpdf-page></rpdf-document>"#,
            r#"attribute `style-json` of <rpdf-page>: invalid value "red", expected an object"#,
        ),
    ] {
        let error = error(markup);
        assert_eq!(error.message(), message);
        assert_eq!(error.path(), Some("pages[0]"));
    }
    // The document itself has no path.
    let error = error(r#"<rpdf-document standards="[1]"><rpdf-page></rpdf-page></rpdf-document>"#);
    assert_eq!(error.path(), None, "{error}");
}

#[test]
fn attribute_values_have_the_dialects_types() {
    let document = decode(concat!(
        r#"<rpdf-document title="T" keywords="[&quot;a&quot;,&quot;b&quot;]" creation-date="2026-12-01">"#,
        r#"<rpdf-page size="{&quot;width&quot;:200,&quot;height&quot;:300}" orientation="landscape">"#,
        r#"<rpdf-table repeat-header="" repeat-footer="false" rows="0" columns="[]"></rpdf-table>"#,
        r#"<rpdf-table><rpdf-row header="true"><rpdf-cell value="-12345" col-span="2"></rpdf-cell></rpdf-row></rpdf-table>"#,
        "</rpdf-page></rpdf-document>",
    ))
    .expect("valid markup");
    assert_eq!(document.meta.keywords, ["a", "b"]);
    assert_eq!(document.meta.creation_date.as_deref(), Some("2026-12-01"));
    assert_eq!(document.pages[0].dimensions(), (300.0, 200.0));
    let [Node::Table(data), Node::Table(elements)] = document.pages[0].children.as_slice() else {
        panic!("expected two tables");
    };
    assert_eq!(data.repeat_header, Some(true));
    assert_eq!(data.repeat_footer, Some(false));
    assert_eq!(data.rows, Some(0));
    let rentnerpdf::ir::TableChild::Row(row) = &elements.children[0];
    assert_eq!(row.header, Some(true));
    let rentnerpdf::ir::RowChild::Cell(cell) = &row.children[0];
    assert_eq!(cell.value, Some(-12_345));
    assert_eq!(cell.col_span, Some(2));
}

#[test]
fn markup_must_be_utf8() {
    let mut markup = page("<rpdf-text>ok</rpdf-text>").into_bytes();
    markup.insert(40, 0xff);
    let error = rentnerpdf::markup::to_document(&markup, &rentnerpdf::Limits::default())
        .expect_err("invalid UTF-8");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert!(error.message().contains("UTF-8"), "{error}");
}

#[test]
fn errors_carry_the_path_of_the_open_element() {
    let reference = error(&page(
        "<rpdf-view></rpdf-view><rpdf-view><rpdf-view><rpdf-text>&bogus;</rpdf-text></rpdf-view></rpdf-view>",
    ));
    assert_eq!(
        reference.path(),
        Some("pages[0].children[1].children[0].children[0]")
    );
    let attribute = error(&page(
        r#"<rpdf-view></rpdf-view><rpdf-image asset="x"></rpdf-image>"#,
    ));
    assert_eq!(attribute.path(), Some("pages[0].children[1]"));
    let closing = error(&page("<rpdf-view></rpdf-text>"));
    assert_eq!(closing.path(), Some("pages[0].children[0]"));
    assert!(
        closing
            .message()
            .contains("</rpdf-text> closes <rpdf-view>"),
        "{closing}"
    );
}
