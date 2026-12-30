//! Markup and JSON describe the same documents: the corpus written as the
//! markup React renders decodes to the same IR and renders to the same
//! PDF bytes.

use rentnerpdf::ir::{DataChannel, Document, FontStretch, LineHeight, StyleLength};
use rentnerpdf::{Limits, RenderInput};
use serde_json::Value;

use crate::common::{CorpusDocument, corpus_documents, default_engine};
use crate::support::{Noise, decode, json, markup};

/// The corpus document as markup, with the channel that travels next to it.
fn as_markup(document: &CorpusDocument, noise: &mut Noise) -> (String, Option<DataChannel>) {
    let value: Value = serde_json::from_slice(&document.ir).expect("corpus JSON");
    let ir = Document::from_json(&document.ir).expect("corpus IR");
    (markup(&value, noise), ir.channel)
}

#[test]
fn every_corpus_document_decodes_to_the_same_ir() {
    for document in corpus_documents() {
        let expected = Document::from_json(&document.ir).expect("corpus IR");
        for seed in [0, 1, 7, 42] {
            let mut noise = if seed == 0 {
                Noise::quiet()
            } else {
                Noise::seeded(seed)
            };
            let (markup, channel) = as_markup(&document, &mut noise);
            let mut decoded = decode(&markup)
                .unwrap_or_else(|error| panic!("{} (seed {seed}): {error}", document.name));
            decoded.channel = channel;
            assert_eq!(decoded, expected, "{} (seed {seed})", document.name);
        }
    }
}

#[test]
fn markup_and_json_render_the_same_pdf() {
    let engine = default_engine();
    for document in corpus_documents() {
        let (markup, channel) = as_markup(&document, &mut Noise::seeded(3));
        let mut input = RenderInput::markup(markup.as_bytes()).with_assets(document.assets.clone());
        if let Some(channel) = channel {
            input = input.with_channel(channel);
        }
        let from_markup = engine
            .render_detailed(input)
            .unwrap_or_else(|error| panic!("{}: {error}", document.name));
        let from_json = engine
            .render_detailed(document.input())
            .unwrap_or_else(|error| panic!("{}: {error}", document.name));
        assert!(
            from_markup.pdf == from_json.pdf,
            "{}: markup and JSON render different bytes",
            document.name
        );
        assert_eq!(
            from_markup.warnings, from_json.warnings,
            "{}",
            document.name
        );
        assert_eq!(
            from_markup.diagnostics, from_json.diagnostics,
            "{}",
            document.name
        );
    }
}

#[test]
fn style_scalars_accept_numbers_and_css_strings() -> Result<(), Box<dyn std::error::Error>> {
    fn document_with_style(style: &str) -> Result<Document, rentnerpdf::Error> {
        let input = format!(r#"{{"v":1,"pages":[{{"style":{style}}}]}}"#);
        Document::from_json(input.as_bytes())
    }

    let numeric = document_with_style(r#"{"width":17,"lineHeight":1.25,"fontStretch":-75}"#)?;
    let numeric = numeric.pages[0]
        .style
        .as_deref()
        .ok_or("missing numeric style")?;
    assert_eq!(numeric.width, Some(StyleLength::Points(17.0)));
    assert_eq!(numeric.line_height, Some(LineHeight::Multiplier(1.25)));
    assert_eq!(numeric.font_stretch, Some(FontStretch::Percent(-75.0)));

    let css =
        document_with_style(r#"{"width":"12mm","lineHeight":"normal","fontStretch":"condensed"}"#)?;
    let css = css.pages[0].style.as_deref().ok_or("missing CSS style")?;
    assert_eq!(css.width, Some(StyleLength::Css("12mm".into())));
    assert_eq!(css.line_height, Some(LineHeight::Css("normal".into())));
    assert_eq!(css.font_stretch, Some(FontStretch::Css("condensed".into())));

    for json in [
        r#"{"width":true}"#,
        r#"{"lineHeight":[1.25]}"#,
        r#"{"fontStretch":{"percentage":75}}"#,
    ] {
        document_with_style(json).expect_err("invalid style type");
    }
    Ok(())
}

/// Every node kind and field family in one document, written by hand.
#[test]
fn a_document_with_every_node_kind_matches_its_json() {
    let markup = concat!(
        r#"<rpdf-document title="Invoice 2026-0815" author="A &amp; B" subject="S" keywords="[&quot;k&quot;]" lang="de-DE" creator="Billing" creation-date="2026-12-01T09:30:00Z">"#,
        r#"<rpdf-page size="A5" orientation="landscape" class="p-page" style-json="{&quot;paddingTop&quot;:10}" letterhead="{&quot;asset&quot;:2}" numbering="{&quot;start&quot;:3,&quot;format&quot;:&quot;lower-roman&quot;}" last="{}" mirror-margins="">"#,
        r#"<rpdf-slot name="footer"><rpdf-text class="text-xs">Page <rpdf-page-number></rpdf-page-number> of <rpdf-total-pages></rpdf-total-pages></rpdf-text></rpdf-slot>"#,
        r#"<rpdf-slot name="last.header"><rpdf-text>Last</rpdf-text></rpdf-slot>"#,
        r#"<rpdf-view class="flex" role="section" lang="en" id="top" bookmark="{&quot;title&quot;:&quot;Top&quot;}" markers="[{&quot;name&quot;:&quot;customer&quot;,&quot;value&quot;:&quot;ACME&quot;}]">"#,
        r#"<rpdf-image asset="0" alt="Logo" class="w-[40mm]" role="artifact" id="logo" bookmark="{&quot;title&quot;:&quot;Logo&quot;}" markers="[{&quot;name&quot;:&quot;figure&quot;,&quot;value&quot;:&quot;Logo&quot;}]"></rpdf-image>"#,
        r#"<rpdf-svg asset="1" alt="Chart" class="w-48" style-json="{&quot;width&quot;:&quot;30mm&quot;}" markers="[{&quot;name&quot;:&quot;figure&quot;,&quot;value&quot;:&quot;Chart&quot;}]"></rpdf-svg>"#,
        "</rpdf-view>",
        r#"<rpdf-view href="https://example.com"><rpdf-text role="h1" marker="x" markers="[{&quot;name&quot;:&quot;chapter&quot;}]" alt="Alt" id="h" bookmark="false">Invoice</rpdf-text></rpdf-view>"#,
        r#"<rpdf-view class="break-after-page"></rpdf-view>"#,
        r#"<rpdf-table columns="[{&quot;width&quot;:&quot;1fr&quot;},{&quot;width&quot;:&quot;30mm&quot;,&quot;align&quot;:&quot;right&quot;,&quot;sum&quot;:true,&quot;format&quot;:{&quot;minorUnits&quot;:2,&quot;decimal&quot;:&quot;,&quot;,&quot;suffix&quot;:&quot; €&quot;}}]" cell-class-name="px-2" repeat-header="" repeat-footer="false" running-totals="{&quot;carryForwardLabel&quot;:&quot;Carried&quot;,&quot;broughtForwardLabel&quot;:&quot;Brought&quot;}" class="text-sm" role="table" lang="de" id="items" split-rows="" markers="[{&quot;name&quot;:&quot;section&quot;,&quot;value&quot;:&quot;Items&quot;}]">"#,
        r#"<rpdf-row header="" class="font-bold"><rpdf-cell>Item</rpdf-cell><rpdf-cell>Amount</rpdf-cell></rpdf-row>"#,
        r#"<rpdf-row style-json="{&quot;minHeight&quot;:20}"><rpdf-cell row-span="1" role="td" lang="en"><rpdf-text>Coffee</rpdf-text></rpdf-cell><rpdf-cell value="-1234" class="text-right"></rpdf-cell></rpdf-row>"#,
        r#"<rpdf-row footer="true"><rpdf-cell col-span="2">Page <rpdf-marker name="customer" select="last"></rpdf-marker></rpdf-cell></rpdf-row>"#,
        "</rpdf-table>",
        r#"<rpdf-table rows="2" row-class-name="odd:bg-gray-50" header-class-name="font-bold" totals="{&quot;label&quot;:&quot;Total&quot;}" columns="[{&quot;key&quot;:&quot;name&quot;,&quot;header&quot;:&quot;Item&quot;,&quot;text&quot;:{&quot;at&quot;:0,&quot;len&quot;:2}},{&quot;key&quot;:&quot;cents&quot;,&quot;sum&quot;:true,&quot;values&quot;:{&quot;at&quot;:0,&quot;len&quot;:2}}]">"#,
        r#"<rpdf-row before="1"><rpdf-cell col-span="2">Sub</rpdf-cell></rpdf-row>"#,
        r#"<rpdf-cell column="1" class="font-bold"></rpdf-cell><rpdf-cell column="1"><rpdf-text>B</rpdf-text></rpdf-cell>"#,
        "</rpdf-table>",
        "</rpdf-page></rpdf-document>",
    );
    let expected = json(concat!(
        r#"{"v":1,"meta":{"title":"Invoice 2026-0815","author":"A & B","subject":"S","keywords":["k"],"lang":"de-DE","creator":"Billing","creationDate":"2026-12-01T09:30:00Z"},"#,
        r#""pages":[{"size":"A5","orientation":"landscape","className":"p-page","style":{"paddingTop":10},"letterhead":{"asset":2},"numbering":{"start":3,"format":"lower-roman"},"mirrorMargins":true,"#,
        r#""footer":{"t":"text","className":"text-xs","text":["Page ",{"t":"pageNumber"}," of ",{"t":"totalPages"}]},"#,
        r#""last":{"header":{"t":"text","text":"Last"}},"#,
        r#""children":["#,
        r#"{"t":"view","className":"flex","role":"section","lang":"en","id":"top","bookmark":{"title":"Top"},"markers":[{"name":"customer","value":"ACME"}],"children":["#,
        r#"{"t":"image","asset":0,"alt":"Logo","className":"w-[40mm]","role":"artifact","id":"logo","bookmark":{"title":"Logo"},"markers":[{"name":"figure","value":"Logo"}]},"#,
        r#"{"t":"svg","asset":1,"alt":"Chart","className":"w-48","style":{"width":"30mm"},"markers":[{"name":"figure","value":"Chart"}]}]},"#,
        r#"{"t":"view","href":"https://example.com","children":[{"t":"text","role":"h1","markers":[{"name":"chapter"}],"alt":"Alt","id":"h","bookmark":false,"text":"Invoice"}]},"#,
        r#"{"t":"view","className":"break-after-page"},"#,
        r#"{"t":"table","columns":[{"width":"1fr"},{"width":"30mm","align":"right","sum":true,"format":{"minorUnits":2,"decimal":",","suffix":" €"}}],"cellClassName":"px-2","repeatHeader":true,"repeatFooter":false,"runningTotals":{"carryForwardLabel":"Carried","broughtForwardLabel":"Brought"},"className":"text-sm","role":"table","lang":"de","id":"items","splitRows":true,"markers":[{"name":"section","value":"Items"}],"children":["#,
        r#"{"t":"row","header":true,"className":"font-bold","children":[{"t":"cell","children":[{"t":"text","text":"Item"}]},{"t":"cell","children":[{"t":"text","text":"Amount"}]}]},"#,
        r#"{"t":"row","style":{"minHeight":20},"children":[{"t":"cell","rowSpan":1,"role":"td","lang":"en","children":[{"t":"text","text":"Coffee"}]},{"t":"cell","value":-1234,"className":"text-right"}]},"#,
        r#"{"t":"row","footer":true,"children":[{"t":"cell","colSpan":2,"children":[{"t":"text","text":["Page ",{"t":"marker","name":"customer","select":"last"}]}]}]}"#,
        "]},",
        r#"{"t":"table","rows":2,"rowClassName":"odd:bg-gray-50","headerClassName":"font-bold","totals":{"label":"Total"},"columns":[{"key":"name","header":"Item","text":{"at":0,"len":2}},{"key":"cents","sum":true,"values":{"at":0,"len":2},"cells":[{"t":"cell","className":"font-bold"},{"t":"cell","children":[{"t":"text","text":"B"}]}]}],"#,
        r#""children":[{"t":"row","before":1,"children":[{"t":"cell","colSpan":2,"children":[{"t":"text","text":"Sub"}]}]}]}"#,
        "]}]}",
    ));
    // `marker="x"` is not an attribute of rpdf-text: the components write
    // `markers`.
    let error = decode(markup).expect_err("unknown attribute");
    assert!(error.message().contains("`marker`"), "{error}");
    let decoded = decode(&markup.replace(r#" marker="x""#, "")).expect("valid markup");
    assert_eq!(decoded, expected);
}

#[test]
fn notes_are_apart_from_the_children_of_boxes_and_inside_of_texts() {
    let markup = concat!(
        r##"<rpdf-document><rpdf-page><rpdf-note title="Kim" color="#fde68a" date="2026-12-30">Page</rpdf-note>"##,
        r#"<rpdf-slot name="header"><rpdf-note debug="1">Header</rpdf-note></rpdf-slot>"#,
        r#"<rpdf-slot name="footer"><rpdf-text>F</rpdf-text><rpdf-note>Footer</rpdf-note></rpdf-slot>"#,
        r#"<rpdf-view> <rpdf-note>A</rpdf-note><rpdf-text>x<rpdf-note debug="2">1 &lt; 2<!-- -->
3</rpdf-note><rpdf-span>y<rpdf-note debug="3">B</rpdf-note></rpdf-span></rpdf-text><rpdf-note debug="4">C</rpdf-note></rpdf-view>"#,
        "<rpdf-table><rpdf-row>",
        r#"<rpdf-cell>Text<rpdf-note debug="5">D</rpdf-note></rpdf-cell>"#,
        r#"<rpdf-cell> <rpdf-note debug="6">E</rpdf-note> </rpdf-cell>"#,
        "<rpdf-cell><rpdf-text>z</rpdf-text><rpdf-note>F</rpdf-note></rpdf-cell>",
        r#"<rpdf-cell><rpdf-note debug="7">G</rpdf-note> <rpdf-note debug="8">H</rpdf-note>Text<rpdf-note debug="9">I</rpdf-note></rpdf-cell>"#,
        r#"<rpdf-cell><rpdf-note debug="10">J</rpdf-note><rpdf-page-number debug="11"></rpdf-page-number></rpdf-cell>"#,
        "</rpdf-row></rpdf-table></rpdf-page></rpdf-document>",
    );
    let expected = json(concat!(
        r##"{"v":1,"pages":[{"notes":[{"text":"Page","title":"Kim","color":"#fde68a","date":"2026-12-30"}],"##,
        r#""header":{"t":"view","notes":[{"text":"Header"}]},"#,
        r#""footer":{"t":"view","children":[{"t":"text","text":"F"}],"notes":[{"text":"Footer"}]},"#,
        r#""children":[{"t":"view","notes":[{"text":"A"},{"text":"C"}],"children":["#,
        r#"{"t":"text","text":["x",{"t":"note","text":"1 < 2\n3"},{"t":"span","text":["y",{"t":"note","text":"B"}]}]}]},"#,
        r#"{"t":"table","children":[{"t":"row","children":["#,
        r#"{"t":"cell","children":[{"t":"text","text":["Text",{"t":"note","text":"D"}]}]},"#,
        r#"{"t":"cell","notes":[{"text":"E"}]},"#,
        r#"{"t":"cell","children":[{"t":"text","text":"z"}],"notes":[{"text":"F"}]},"#,
        r#"{"t":"cell","children":[{"t":"text","text":[{"t":"note","text":"G"}," ",{"t":"note","text":"H"},"Text",{"t":"note","text":"I"}]}]},"#,
        r#"{"t":"cell","children":[{"t":"text","text":[{"t":"note","text":"J"},{"t":"pageNumber"}]}]}"#,
        "]}]}]}]}",
    ));
    assert_eq!(decode(markup).expect("valid markup"), expected);
    let paths = rentnerpdf::markup::debug_paths(markup.as_bytes(), &Limits::default());
    let found: Vec<&str> = paths.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(
        found,
        [
            "pages[0].header.notes[0]",
            "pages[0].children[0].children[0].text[1]",
            "pages[0].children[0].children[0].text[2].text[1]",
            "pages[0].children[0].notes[1]",
            "pages[0].children[1].children[0].children[0].children[0].text[1]",
            "pages[0].children[1].children[0].children[1].notes[0]",
            "pages[0].children[1].children[0].children[3].children[0].text[0]",
            "pages[0].children[1].children[0].children[3].children[0].text[2]",
            "pages[0].children[1].children[0].children[3].children[0].text[4]",
            "pages[0].children[1].children[0].children[4].children[0].text[0]",
            "pages[0].children[1].children[0].children[4].children[0].text[1]",
        ]
    );
}

#[test]
fn text_in_a_list_item_becomes_paragraphs() {
    let markup = concat!(
        r##"<rpdf-document><rpdf-page><rpdf-view role="list">"##,
        r##"<rpdf-list-item role="listitem" class="a" inline="true" debug="1"> <rpdf-note debug="2">N</rpdf-note>"##,
        r##"One <rpdf-text class="b" debug="3">two<rpdf-span debug="4">!</rpdf-span></rpdf-text> "##,
        r##"<rpdf-view href="#x" debug="5">three <rpdf-text debug="6">four</rpdf-text></rpdf-view><rpdf-note debug="7">M</rpdf-note>"##,
        r##"<rpdf-view debug="8"><rpdf-text debug="9">five</rpdf-text></rpdf-view> "##,
        r##"<rpdf-page-number debug="10"></rpdf-page-number></rpdf-list-item>"##,
        r##"<rpdf-list-item role="listitem"><rpdf-text id="x" debug="11">six</rpdf-text> seven</rpdf-list-item>"##,
        r##"<rpdf-list-item role="listitem"> </rpdf-list-item>"##,
        "</rpdf-view></rpdf-page></rpdf-document>",
    );
    let expected = json(concat!(
        r##"{"v":1,"pages":[{"children":[{"t":"view","role":"list","children":["##,
        r##"{"t":"view","role":"listitem","className":"a","notes":[{"text":"N"}],"children":["##,
        r##"{"t":"text","text":[" One ",{"t":"span","className":"b","text":["two",{"t":"span","text":"!"}]}," ","##,
        r##"{"t":"span","href":"#x","text":["three ",{"t":"span","text":"four"}]},{"t":"note","text":"M"}]},"##,
        r##"{"t":"view","children":[{"t":"text","text":"five"}]},"##,
        r##"{"t":"text","text":[" ",{"t":"pageNumber"}]}]},"##,
        r##"{"t":"view","role":"listitem","children":[{"t":"text","id":"x","text":"six"},{"t":"text","text":" seven"}]},"##,
        r##"{"t":"view","role":"listitem"}"##,
        "]}]}]}",
    ));
    assert_eq!(decode(markup).expect("valid markup"), expected);
    let paths = rentnerpdf::markup::debug_paths(markup.as_bytes(), &Limits::default());
    let found: Vec<&str> = paths.iter().map(|entry| entry.path.as_str()).collect();
    let item = "pages[0].children[0].children[0]";
    assert_eq!(
        found,
        [
            item.to_owned(),
            format!("{item}.notes[0]"),
            format!("{item}.children[0].text[1]"),
            format!("{item}.children[0].text[1].text[1]"),
            format!("{item}.children[0].text[3]"),
            format!("{item}.children[0].text[3].text[1]"),
            format!("{item}.children[0].text[4]"),
            format!("{item}.children[1]"),
            format!("{item}.children[1].children[0]"),
            format!("{item}.children[2].text[1]"),
            "pages[0].children[0].children[1].children[0]".to_owned(),
        ]
    );
}

#[test]
fn a_list_item_names_what_it_cannot_have() {
    for (markup, message, path) in [
        (
            r#"<rpdf-list-item inline="true">a <rpdf-text id="x">b</rpdf-text></rpdf-list-item>"#,
            "<Text> does not accept `id` inside <Text>",
            "pages[0].children[0].children[0].text[1]",
        ),
        (
            r##"<rpdf-list-item inline="true">a <rpdf-view href="#x" dir="rtl">b</rpdf-view></rpdf-list-item>"##,
            "<Link> does not accept `dir` inside <Text>",
            "pages[0].children[0].children[0].text[1]",
        ),
        (
            "<rpdf-list-item><rpdf-row></rpdf-row></rpdf-list-item>",
            "<Row> must be a direct child of <Table>",
            "pages[0].children[0]",
        ),
        (
            r#"<rpdf-view role="list">a</rpdf-view>"#,
            "The text of a list must be inside <ListItem>: found \"a\"",
            "pages[0].children[0]",
        ),
        (
            r#"<rpdf-view inline="true"></rpdf-view>"#,
            "`inline`",
            "pages[0].children[0]",
        ),
        (
            r#"<rpdf-list-item inline="true">a<rpdf-text>b</rpdf-span></rpdf-list-item>"#,
            "</rpdf-span> closes <rpdf-text>",
            "",
        ),
    ] {
        let page = format!("<rpdf-document><rpdf-page>{markup}</rpdf-page></rpdf-document>");
        let error = decode(&page).expect_err("a misplaced element");
        assert!(error.message().contains(message), "{error}");
        if !path.is_empty() {
            assert_eq!(error.path(), Some(path), "{error}");
        }
    }
}

#[test]
fn a_note_has_only_text_and_is_not_everywhere() {
    for (markup, message) in [
        (
            "<rpdf-view><rpdf-note>a<rpdf-text>b</rpdf-text></rpdf-note></rpdf-view>",
            "<Note> contains only text",
        ),
        (
            "<rpdf-table><rpdf-note>a</rpdf-note></rpdf-table>",
            "<Note>",
        ),
        (
            "<rpdf-table><rpdf-row><rpdf-note>a</rpdf-note></rpdf-row></rpdf-table>",
            "<Note>",
        ),
        (
            "<rpdf-view><rpdf-note size=\"3\">a</rpdf-note></rpdf-view>",
            "size",
        ),
    ] {
        let page = format!("<rpdf-document><rpdf-page>{markup}</rpdf-page></rpdf-document>");
        let error = decode(&page).expect_err("a misplaced note");
        assert!(error.message().contains(message), "{error}");
    }
}

#[test]
fn debug_paths_point_at_the_decoded_nodes() {
    let markup = concat!(
        r#"<rpdf-document debug="0"><rpdf-page debug="1">"#,
        r#"<rpdf-slot name="header"><rpdf-text debug="2">H</rpdf-text></rpdf-slot>"#,
        r#"<rpdf-slot name="first.footer"><rpdf-text debug="3">A</rpdf-text><rpdf-view debug="4"><rpdf-text debug="5">B</rpdf-text></rpdf-view></rpdf-slot>"#,
        r#"<rpdf-view debug="6"></rpdf-view>"#,
        r#"<rpdf-text debug="7">Page <rpdf-page-number debug="8"></rpdf-page-number></rpdf-text>"#,
        r#"<rpdf-table debug="9"><rpdf-row debug="10"><rpdf-cell debug="11">x <rpdf-total-pages debug="12"></rpdf-total-pages></rpdf-cell></rpdf-row></rpdf-table>"#,
        "</rpdf-page></rpdf-document>",
    );
    let paths: Vec<(String, String)> =
        rentnerpdf::markup::debug_paths(markup.as_bytes(), &Limits::default())
            .into_iter()
            .map(|entry| (entry.debug, entry.path))
            .collect();
    let expected = [
        ("0", ""),
        ("1", "pages[0]"),
        ("2", "pages[0].header"),
        ("3", "pages[0].first.footer.children[0]"),
        ("4", "pages[0].first.footer.children[1]"),
        ("5", "pages[0].first.footer.children[1].children[0]"),
        ("6", "pages[0].children[0]"),
        ("7", "pages[0].children[1]"),
        ("8", "pages[0].children[1].text[1]"),
        ("9", "pages[0].children[2]"),
        ("10", "pages[0].children[2].children[0]"),
        ("11", "pages[0].children[2].children[0].children[0]"),
        (
            "12",
            "pages[0].children[2].children[0].children[0].children[0].text[1]",
        ),
    ];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(debug, path)| ((*debug).to_owned(), (*path).to_owned()))
        .collect();
    assert_eq!(paths, expected);
    // The decoded document has the debug ids nowhere.
    decode(markup).expect("debug attributes are allowed");
}

#[test]
fn debug_paths_of_invalid_markup_stop_at_the_problem() {
    let markup = concat!(
        r#"<rpdf-document><rpdf-page><rpdf-view debug="1"></rpdf-view>"#,
        r#"<rpdf-view debug="2">oops</rpdf-view></rpdf-page></rpdf-document>"#,
    );
    let paths = rentnerpdf::markup::debug_paths(markup.as_bytes(), &Limits::default());
    let found: Vec<&str> = paths.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(found, ["pages[0].children[0]", "pages[0].children[1]"]);
    let error = decode(markup).expect_err("text in a view");
    assert_eq!(error.path(), Some("pages[0].children[1]"));
}

#[test]
fn custom_cells_sit_directly_inside_data_tables() {
    let data = concat!(
        r#"<rpdf-document><rpdf-page><rpdf-table rows="1" columns="[{&quot;header&quot;:&quot;A&quot;}]">"#,
        r#"<rpdf-cell column="0" debug="1"><rpdf-text debug="2">x</rpdf-text></rpdf-cell>"#,
        "</rpdf-table></rpdf-page></rpdf-document>",
    );
    decode(data).expect("a custom cell");
    let paths = rentnerpdf::markup::debug_paths(data.as_bytes(), &Limits::default());
    let found: Vec<&str> = paths.iter().map(|entry| entry.path.as_str()).collect();
    assert_eq!(
        found,
        [
            "pages[0].children[0].columns[0].cells[0]",
            "pages[0].children[0].columns[0].cells[0].children[0]"
        ]
    );
    // A custom cell needs a column of the table; cells of rows have none.
    let missing = data.replace(r#" column="0""#, "");
    let error = decode(&missing).expect_err("no column");
    assert!(error.message().contains("`column`"), "{error}");
    let outside = data.replace(r#"column="0""#, r#"column="3""#);
    let error = decode(&outside).expect_err("no such column");
    assert!(error.message().contains("column 3"), "{error}");
    let in_row = concat!(
        r#"<rpdf-document><rpdf-page><rpdf-table><rpdf-row>"#,
        r#"<rpdf-cell column="0"></rpdf-cell></rpdf-row></rpdf-table></rpdf-page></rpdf-document>"#,
    );
    let error = decode(in_row).expect_err("column in a row");
    assert_eq!(
        error.path(),
        Some("pages[0].children[0].children[0].children[0]")
    );
    let in_element_table = concat!(
        r#"<rpdf-document><rpdf-page><rpdf-table>"#,
        r#"<rpdf-cell column="0"></rpdf-cell></rpdf-table></rpdf-page></rpdf-document>"#,
    );
    let error = decode(in_element_table).expect_err("cell in an element table");
    assert!(error.message().contains("<Row>"), "{error}");
}
