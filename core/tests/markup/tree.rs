//! The tree rules of the own JSX runtime, applied to markup.

use rentnerpdf::ErrorCode;
use rentnerpdf::ir::{Node, Override, RowChild, TableChild, TextContent, TextPart};

use crate::support::{decode, error, json, page};

#[test]
fn blank_text_between_boxes_is_ignored() {
    let document = decode(concat!(
        " \n<rpdf-document>\t<rpdf-page>\u{a0}<rpdf-view> \u{3000}<rpdf-text>a</rpdf-text>",
        "&nbsp;\u{feff}<!-- -->\u{2028}</rpdf-view>\r\n</rpdf-page> </rpdf-document>\n",
    ))
    .expect("blank text is ignored");
    assert_eq!(
        document,
        json(
            r#"{"v":1,"pages":[{"children":[{"t":"view","children":[{"t":"text","text":"a"}]}]}]}"#
        )
    );
}

#[test]
fn other_text_outside_text_nodes_is_an_error() {
    let cases = [
        (
            page("<rpdf-view>Hello</rpdf-view>"),
            "found \"Hello\" in <View>",
            "pages[0].children[0]",
        ),
        (page("x"), "found \"x\" in <Page>", "pages[0]"),
        (
            "<rpdf-document>x</rpdf-document>".to_owned(),
            "found \"x\" in <Document>",
            "",
        ),
        (
            page("<rpdf-table>x</rpdf-table>"),
            "in <Table>",
            "pages[0].children[0]",
        ),
        (
            page("<rpdf-table><rpdf-row>x</rpdf-row></rpdf-table>"),
            "in <Row>",
            "pages[0].children[0].children[0]",
        ),
        // U+0085 is white space in Rust but not in JavaScript's `\s`.
        (
            page("<rpdf-view>\u{85}</rpdf-view>"),
            "in <View>",
            "pages[0].children[0]",
        ),
    ];
    for (markup, message, path) in cases {
        let error = error(&markup);
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{markup}");
        assert!(
            error.message().contains("Text must be inside <Text>"),
            "{error}"
        );
        assert!(error.message().contains(message), "{error}");
        assert_eq!(error.path().unwrap_or_default(), path, "{error}");
    }
    let outside = error("<rpdf-document></rpdf-document>text");
    assert!(
        outside.message().contains("outside <rpdf-document>"),
        "{outside}"
    );
}

#[test]
fn elements_must_be_where_the_components_allow_them() {
    let cases = [
        (
            "<rpdf-view></rpdf-view>".to_owned(),
            "root element must render one <Document>; found <View>",
        ),
        (
            "<rpdf-document></rpdf-document><rpdf-document></rpdf-document>".to_owned(),
            "found a second <Document>",
        ),
        (
            page("<rpdf-document></rpdf-document>"),
            "<Document> must be the root element",
        ),
        (
            page("<rpdf-page></rpdf-page>"),
            "<Page> must be a direct child of <Document>",
        ),
        (
            "<rpdf-document><rpdf-view></rpdf-view></rpdf-document>".to_owned(),
            "must be inside a <Page>",
        ),
        (
            page("<rpdf-row></rpdf-row>"),
            "<Row> must be a direct child of <Table>",
        ),
        (
            page("<rpdf-cell></rpdf-cell>"),
            "<Cell> must be a direct child of <Row>",
        ),
        (
            page("<rpdf-table><rpdf-view></rpdf-view></rpdf-table>"),
            "<Table> children are <Row> elements",
        ),
        (
            page("<rpdf-table><rpdf-row><rpdf-text></rpdf-text></rpdf-row></rpdf-table>"),
            "<Row> children are <Cell> elements",
        ),
        (
            page("<rpdf-text><rpdf-view></rpdf-view></rpdf-text>"),
            "<Text> accepts strings, numbers, placeholders, notes and inline <Text> or <Link> elements. Found <View>.",
        ),
        (
            page("<rpdf-text><rpdf-text></rpdf-text></rpdf-text>"),
            "<Text> accepts strings, numbers, placeholders, notes and inline <Text> or <Link> elements. Found <Text>.",
        ),
        (
            page("<rpdf-span></rpdf-span>"),
            "<rpdf-span> must be inside <Text>; found it in <Page>",
        ),
        (
            page("<rpdf-page-number></rpdf-page-number>"),
            "<PageNumber> must be inside <Text>; found it in <Page>",
        ),
        (
            page(r#"<rpdf-page-reference target="chapter"></rpdf-page-reference>"#),
            "<PageReference> must be inside <Text>; found it in <Page>",
        ),
        (
            page("<rpdf-view><rpdf-marker name=\"x\"></rpdf-marker></rpdf-view>"),
            "<Marker> must be inside <Text>",
        ),
        (
            page(r#"<rpdf-image asset="0"><rpdf-view></rpdf-view></rpdf-image>"#),
            "<Image> has no children",
        ),
        (
            page(r#"<rpdf-svg asset="0">x</rpdf-svg>"#),
            "<Svg> has no children; found text \"x\"",
        ),
        (
            page("<rpdf-text><rpdf-page-number>1</rpdf-page-number></rpdf-text>"),
            "<PageNumber> has no children",
        ),
        (
            page(r#"<rpdf-view><rpdf-slot name="header"></rpdf-slot></rpdf-view>"#),
            "<Header> belongs directly inside <Page>; found it inside <View>. Make it a child of <Page>",
        ),
        (
            page(
                r#"<rpdf-text><rpdf-slot name="last.footer"><rpdf-view></rpdf-view></rpdf-slot></rpdf-text>"#,
            ),
            "<Footer on=\"last\"> belongs directly inside <Page>; found it inside <Text>",
        ),
        (
            page(
                r#"<rpdf-slot name="header"><rpdf-view><rpdf-slot name="footer"></rpdf-slot></rpdf-view></rpdf-slot>"#,
            ),
            "<Footer> belongs directly inside <Page>; found it inside a <Page> header or footer",
        ),
        (
            page(r#"<rpdf-slot name="header"><rpdf-slot name="header"></rpdf-slot></rpdf-slot>"#),
            "<Header> belongs directly inside <Page>; found it inside a <Page> header or footer",
        ),
        (
            r#"<rpdf-document><rpdf-slot name="header"></rpdf-slot></rpdf-document>"#.to_owned(),
            "<Header> belongs directly inside <Page>; found it inside <Document>",
        ),
        (
            page(r#"<rpdf-view><rpdf-slot name="aside"></rpdf-slot></rpdf-view>"#),
            "\"aside\" is not a slot",
        ),
    ];
    for (markup, message) in cases {
        let error = error(&markup);
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{markup}");
        assert!(error.message().contains(message), "{markup}: {error}");
    }
}

#[test]
fn text_runs_and_placeholders_build_paragraphs() {
    let document = decode(&page(concat!(
        r#"<rpdf-text>Page <!-- --><rpdf-page-number></rpdf-page-number> of <rpdf-total-pages scope="section" format="upper-roman"></rpdf-total-pages></rpdf-text>"#,
        r#"<rpdf-text><rpdf-marker name="chapter" select="first-except"></rpdf-marker><rpdf-page-number></rpdf-page-number></rpdf-text>"#,
        "<rpdf-text></rpdf-text>",
        "<rpdf-text>  </rpdf-text>",
    )))
    .expect("valid markup");
    assert_eq!(
        document,
        json(concat!(
            r#"{"v":1,"pages":[{"children":["#,
            r#"{"t":"text","text":["Page ",{"t":"pageNumber"}," of ",{"t":"totalPages","scope":"section","format":"upper-roman"}]},"#,
            r#"{"t":"text","text":[{"t":"marker","name":"chapter","select":"first-except"},{"t":"pageNumber"}]},"#,
            r#"{"t":"text","text":""},"#,
            r#"{"t":"text","text":"  "}"#,
            "]}]}",
        ))
    );
}

#[test]
fn nested_spans_and_fields_keep_their_order_and_attributes() {
    let markup = page(concat!(
        r#"<rpdf-text>See <rpdf-span debug="1" lang="de" role="strong" class="font-bold">"#,
        r##"<rpdf-span debug="2" href="#terms" style-json="{&quot;textDecoration&quot;:&quot;underline&quot;}">Bedingungen</rpdf-span>"##,
        r#"<rpdf-page-number></rpdf-page-number></rpdf-span>."#,
        r#"</rpdf-text><rpdf-view id="terms"></rpdf-view>"#,
    ));
    assert_eq!(
        decode(&markup).expect("valid markup"),
        json(concat!(
            r#"{"v":1,"pages":[{"children":[{"t":"text","text":["See ","#,
            r#"{"t":"span","lang":"de","role":"strong","className":"font-bold","text":["#,
            r##"{"t":"span","href":"#terms","style":{"textDecoration":"underline"},"text":"Bedingungen"},"##,
            r#"{"t":"pageNumber"}]},"."]},{"t":"view","id":"terms"}]}]}"#,
        )),
    );
    let paths = rentnerpdf::markup::debug_paths(markup.as_bytes(), &Default::default());
    let paths: Vec<_> = paths.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "pages[0].children[0].text[1]",
            "pages[0].children[0].text[1].text[0]",
        ],
    );
}

#[test]
fn cells_with_only_text_and_placeholders_get_one_text_node() {
    let document = decode(&page(concat!(
        "<rpdf-table><rpdf-row>",
        r#"<rpdf-cell class="font-bold">Total<!-- --> </rpdf-cell>"#,
        "<rpdf-cell> Page <rpdf-page-number></rpdf-page-number> </rpdf-cell>",
        "<rpdf-cell> </rpdf-cell>",
        r#"<rpdf-cell value="100"></rpdf-cell>"#,
        r#"<rpdf-cell> <rpdf-text>a</rpdf-text> <rpdf-image asset="0"></rpdf-image></rpdf-cell>"#,
        "</rpdf-row></rpdf-table>",
    )))
    .expect("valid markup");
    let Some(Node::Table(table)) = document.pages[0].children.first() else {
        panic!("expected a table");
    };
    let TableChild::Row(row) = &table.children[0];
    let cells: Vec<_> = row
        .children
        .iter()
        .map(|RowChild::Cell(cell)| cell)
        .collect();
    let text_of = |index: usize| match cells[index].children.as_slice() {
        [Node::Text(text)] => {
            assert!(text.class_name.is_none() && text.markers.is_empty());
            text.text.clone()
        }
        other => panic!("cell {index}: expected one text node, got {other:?}"),
    };
    assert_eq!(text_of(0), TextContent::Plain("Total ".to_owned()));
    assert_eq!(cells[0].class_name.as_deref(), Some("font-bold"));
    assert_eq!(
        text_of(1),
        TextContent::Parts(vec![
            TextPart::Text(" Page ".to_owned()),
            TextPart::Field(rentnerpdf::ir::Placeholder::PageNumber(Default::default())),
            TextPart::Text(" ".to_owned()),
        ])
    );
    assert!(
        cells[2].children.is_empty(),
        "blank text alone is no content"
    );
    assert!(cells[3].children.is_empty());
    assert_eq!(cells[3].value, Some(100));
    assert!(matches!(
        cells[4].children.as_slice(),
        [Node::Text(_), Node::Image(_)]
    ));
}

#[test]
fn cells_cannot_mix_text_and_nodes() {
    let text_and_node = error(&page(
        "<rpdf-table><rpdf-row><rpdf-cell>Total <rpdf-text>x</rpdf-text></rpdf-cell></rpdf-row></rpdf-table>",
    ));
    assert!(
        text_and_node
            .message()
            .contains("found \"Total \" in <Cell>"),
        "{text_and_node}"
    );
    assert_eq!(
        text_and_node.path(),
        Some("pages[0].children[0].children[0].children[0]")
    );
    let field_and_node = error(&page(
        "<rpdf-table><rpdf-row><rpdf-cell><rpdf-view></rpdf-view><rpdf-page-number></rpdf-page-number></rpdf-cell></rpdf-row></rpdf-table>",
    ));
    assert!(
        field_and_node
            .message()
            .contains("<PageNumber> must be inside <Text>; found it in <Cell>"),
        "{field_and_node}"
    );
    let split_run_and_node = error(&page(concat!(
        "<rpdf-table><rpdf-row><rpdf-cell> <!-- -->ä&amp;<!-- -->ignored",
        "<rpdf-page-number></rpdf-page-number>more<rpdf-text>x</rpdf-text>",
        "</rpdf-cell></rpdf-row></rpdf-table>",
    )));
    assert_eq!(
        split_run_and_node.message(),
        "Text must be inside <Text>: found \"ä&\" in <Cell>"
    );
}

#[test]
fn slots_become_headers_and_footers() {
    let document = decode(concat!(
        "<rpdf-document><rpdf-page ",
        r#"first="{&quot;letterhead&quot;:{&quot;asset&quot;:1,&quot;page&quot;:2}}" last="{}" odd="{&quot;letterhead&quot;:null}">"#,
        r#"<rpdf-slot name="header"><rpdf-text>H</rpdf-text></rpdf-slot>"#,
        r#"<rpdf-slot name="footer"> <rpdf-text>F1</rpdf-text> <rpdf-text>F2</rpdf-text> </rpdf-slot>"#,
        r#"<rpdf-slot name="first.header"></rpdf-slot>"#,
        r#"<rpdf-slot name="last.footer"><rpdf-view class="x"></rpdf-view></rpdf-slot>"#,
        r#"<rpdf-slot name="even.footer"><rpdf-text>E</rpdf-text></rpdf-slot>"#,
        "<rpdf-text>Body</rpdf-text>",
        "</rpdf-page></rpdf-document>",
    ))
    .expect("valid markup");
    assert_eq!(
        document,
        json(concat!(
            r#"{"v":1,"pages":[{"#,
            r#""header":{"t":"text","text":"H"},"#,
            r#""footer":{"t":"view","children":[{"t":"text","text":"F1"},{"t":"text","text":"F2"}]},"#,
            r#""first":{"header":null,"letterhead":{"asset":1,"page":2}},"#,
            r#""odd":{"letterhead":null},"#,
            r#""even":{"footer":{"t":"text","text":"E"}},"#,
            r#""last":{"footer":{"t":"view","className":"x"}},"#,
            r#""children":[{"t":"text","text":"Body"}]"#,
            "}]}",
        ))
    );
    let page = &document.pages[0];
    assert_eq!(
        page.first.as_ref().map(|variant| &variant.header),
        Some(&Override::Remove)
    );
}

#[test]
fn an_empty_template_slot_sets_nothing() {
    let document = decode(&page(r#"<rpdf-slot name="header"> </rpdf-slot>"#)).expect("valid");
    assert!(document.pages[0].header.is_none());
}

#[test]
fn slot_names_are_checked() {
    for (slot, message) in [
        (r#"<rpdf-slot name="aside"></rpdf-slot>"#, "not a slot"),
        (
            r#"<rpdf-slot name="second.header"></rpdf-slot>"#,
            "not a slot",
        ),
        (r#"<rpdf-slot></rpdf-slot>"#, "needs the attribute `name`"),
        (
            r#"<rpdf-slot name="footer"></rpdf-slot><rpdf-slot name="footer"></rpdf-slot>"#,
            "<Page> has two footers for the same pages. Keep one <Footer>, and leave out the prop `footer` of <Page>.",
        ),
        (
            r#"<rpdf-slot name="first.header"></rpdf-slot><rpdf-text>x</rpdf-text><rpdf-slot name="first.header"></rpdf-slot>"#,
            "<Page> has two headers for the same pages. Keep one <Header on=\"first\">, and leave out the prop `first.header` of <Page>.",
        ),
        (
            r#"<rpdf-slot name="header">x</rpdf-slot>"#,
            "found \"x\" in a <Page> header or footer",
        ),
    ] {
        let error = error(&page(slot));
        assert_eq!(error.code(), ErrorCode::InvalidDocument, "{slot}");
        assert!(error.message().contains(message), "{slot}: {error}");
    }
}

#[test]
fn truncated_markup_is_an_error() {
    let truncated = error("<rpdf-document><rpdf-page><rpdf-view>");
    assert!(
        truncated.message().contains("ends inside <rpdf-view>"),
        "{truncated}"
    );
    let unopened = error("</rpdf-view>");
    assert!(
        unopened.message().contains("closes no open element"),
        "{unopened}"
    );
}
