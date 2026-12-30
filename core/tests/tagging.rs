//! Tagged PDF and PDF/UA-1: the structure tree of every node kind, reading
//! order, artifacts, links, alt text rules, strict mode and determinism,
//! checked in the PDF objects (the PDF writer writes structure elements as plain
//! dictionaries) and the decompressed page content.
mod common;
#[path = "tagging/structure.rs"]
mod structure;

use common::{assert_error, contains, engine, engine_options, fixture, tagged_page_contents};
use rentnerpdf::{Engine, EngineOptions, ErrorCode, RenderInput, Threads, WarningCode};
use structure::{all, outline};

/// A tagged document of 300 × 200 pt pages with these pages' JSON.
fn tagged(pages: &[&str]) -> String {
    format!(
        r#"{{"v":1,"meta":{{"title":"Report","lang":"en"}},"tagged":true,"pages":[{}]}}"#,
        pages.join(",")
    )
}

/// A 300 × 200 pt page with the given children (JSON).
fn page(children: &str) -> String {
    format!(r#"{{"size":{{"width":300,"height":200}},"className":"p-4","children":[{children}]}}"#)
}

fn render(json: &str) -> Vec<u8> {
    engine().render(json).expect("render")
}

fn render_with_image(json: &str) -> Vec<u8> {
    engine()
        .render(RenderInput::new(json.as_bytes()).with_assets(vec![fixture("images/rgb.png")]))
        .expect("render")
}

fn strict_engine() -> Engine {
    Engine::new(EngineOptions {
        strict: true,
        ..engine_options()
    })
    .expect("engine")
}

#[test]
fn texts_are_paragraphs_and_headings_in_document_order() {
    // `order` moves the heading below the paragraph on the page; the
    // reading order stays the document order.
    let pdf = render(&tagged(&[&page(
        r#"{"t":"view","className":"flex flex-col","children":[
            {"t":"text","role":"h2","text":"Results","className":"order-2"},
            {"t":"text","text":"First paragraph.","className":"order-1"},
            {"t":"text","role":"caption","text":"Table 1"},
            {"t":"text","role":"blockquote","text":"Quoted."},
            {"t":"text","role":"code","text":"let x = 1;"},
            {"t":"text","alt":"five stars","text":"*****"},
            {"t":"text","role":"presentation","text":"Plain"}
        ]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(H2{T=Results}(mc) P(mc) Caption(mc) BlockQuote(mc) Code(mc) \
         P{Alt=five stars}(mc) mc)"
    );
}

#[test]
fn a_paragraph_split_over_pages_stays_one_element() {
    let long = "Lorem ipsum dolor sit amet, consectetur adipiscing elit. ".repeat(40);
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"text","role":"h1","text":"Title"}},{{"t":"text","text":"{long}"}}"#
    ))]));
    assert!(common::page_count(&pdf) >= 2, "the text spans pages");
    let paragraphs = all(&pdf, "P");
    assert_eq!(paragraphs.len(), 1, "{paragraphs:?}");
    // One marked-content sequence per page the paragraph is on.
    let count = paragraphs[0].matches("mc").count();
    assert_eq!(count, common::page_count(&pdf), "{}", paragraphs[0]);
}

#[test]
fn reading_order_link_descriptions_and_destinations_use_the_final_pages() {
    let input = fixture("accessibility/final-layout.json");
    let pdf = engine().render(RenderInput::new(&input)).expect("render");
    assert_eq!(common::page_count(&pdf), 2);
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(TOC(TOCI(Link{Alt=See XIII}(mc annot))) H1{T=Chapter XIII}(mc))"
    );
    assert!(contains(&pdf, "/Contents(See XIII)"));
    assert!(contains(&pdf, "/Dest(chapter)"));
    assert_eq!(
        structure::destination_page(&String::from_utf8_lossy(&pdf), "chapter"),
        Some(1)
    );
}

#[test]
fn region_links_use_the_fields_of_each_painted_page() {
    let pdf = render(&tagged(&[r#"{"size":{"width":300,"height":200},
            "footer":{"t":"view","href":"https://example.com","children":[{"t":"text","text":["Page ",{"t":"pageNumber"}]}]},
            "children":[{"t":"text","text":"First","className":"break-after-page"},{"t":"text","text":"Second"}]}"#]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(P(mc) P(mc) Link{Alt=Page 1}(annot annot))"
    );
    assert!(contains(&pdf, "/Contents(Page 1)"));
    assert!(contains(&pdf, "/Contents(Page 2)"));
}

#[test]
fn views_with_roles_group_their_content() {
    let pdf = render(&tagged(&[&page(
        r#"{"t":"view","role":"section","lang":"de","children":[
            {"t":"text","role":"h1","text":"Bericht"},
            {"t":"view","role":"article","children":[{"t":"text","text":"Inhalt"}]},
            {"t":"view","children":[{"t":"text","text":"Ohne Rolle","lang":"en"}]},
            {"t":"view","role":"h2","className":"flex","children":[{"t":"text","text":"Teil"},{"t":"text","text":"zwei"}]},
            {"t":"view","role":"div","children":[{"t":"text","text":"Box"}]},
            {"t":"view","role":"part","children":[{"t":"text","text":"Part"}]},
            {"t":"view","role":"blockquote","children":[{"t":"text","text":"Zitat"}]}
        ]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Sect{Lang=de}(H1{T=Bericht}(mc) Art(P(mc)) P{Lang=en}(mc) \
         H2{T=Teil zwei}(mc mc) Div(P(mc)) Part(P(mc)) BlockQuote(P(mc))))"
    );
}

#[test]
fn lists_have_items_labels_and_bodies() {
    let item = |label: &str, text: &str| {
        format!(
            r#"{{"t":"view","role":"listitem","className":"flex","children":[{{"t":"text","role":"label","text":"{label}"}},{{"t":"text","text":"{text}"}}]}}"#
        )
    };
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"view","role":"list","children":[{},{},{{"t":"text","text":"Loose"}}]}},{{"t":"text","role":"label","text":"Not in a list"}}"#,
        item("1.", "First"),
        item("2.", "Second")
    ))]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(L{ListNumbering=None}(LI(Lbl(mc) LBody(P(mc))) LI(Lbl(mc) LBody(P(mc))) \
         LI(LBody(P(mc)))) P(mc))"
    );
}

#[test]
fn list_numbering_uses_the_visible_labels() {
    for (labels, numbering) in [
        (["a.", "b."], "LowerAlpha"),
        (["I.", "II."], "UpperRoman"),
        (["•", "•"], "Disc"),
        (["◦", "◦"], "Circle"),
        (["▪", "▪"], "Square"),
        (["1.", "•"], "None"),
    ] {
        let items: Vec<_> = labels
            .iter()
            .map(|label| {
                format!(
                    r#"{{"t":"view","role":"listitem","children":[{{"t":"text","role":"label","text":"{label}"}},{{"t":"text","text":"Item"}}]}}"#
                )
            })
            .collect();
        let pdf = render(&tagged(&[&page(&format!(
            r#"{{"t":"view","role":"list","children":[{},{{"t":"text","className":"hidden","text":"Unnumbered"}}]}}"#,
            items.join(",")
        ))]));
        assert!(all(&pdf, "L")[0].starts_with(&format!("L{{ListNumbering={numbering}}}")));
    }
}

/// The operators of a content stream in order, without their operands:
/// strings, names, numbers and delimiters are skipped.
fn operators(content: &[u8]) -> Vec<&str> {
    let delimiter = |byte: u8| byte.is_ascii_whitespace() || b"()<>[]{}/%".contains(&byte);
    let mut operators = Vec::new();
    let mut index = 0;
    while let Some(&byte) = content.get(index) {
        let next = content.get(index + 1).copied();
        match byte {
            // A literal string with nested parentheses and escapes.
            b'(' => {
                let mut depth = 0_u32;
                while let Some(&byte) = content.get(index) {
                    match byte {
                        b'\\' => index += 1,
                        b'(' => depth += 1,
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    index += 1;
                }
                index += 1;
            }
            b'<' | b'>' if next == Some(byte) => index += 2,
            // A hex string.
            b'<' => {
                while content.get(index).is_some_and(|&byte| byte != b'>') {
                    index += 1;
                }
                index += 1;
            }
            b'/' => {
                index += 1;
                while content.get(index).is_some_and(|&byte| !delimiter(byte)) {
                    index += 1;
                }
            }
            _ if delimiter(byte) => index += 1,
            _ => {
                let start = index;
                while content.get(index).is_some_and(|&byte| !delimiter(byte)) {
                    index += 1;
                }
                let token = std::str::from_utf8(&content[start..index]).unwrap_or_default();
                if token.starts_with(|first: char| first.is_ascii_alphabetic()) {
                    operators.push(token);
                }
            }
        }
    }
    operators
}

/// Whether the graphics states (`q`/`Q`) and marked content
/// (`BDC`/`BMC` … `EMC`) of a content stream nest.
fn nests(content: &str) -> bool {
    let mut open = Vec::new();
    for operator in operators(content.as_bytes()) {
        match operator {
            "q" => open.push('q'),
            "BDC" | "BMC" => open.push('m'),
            "Q" if open.pop() != Some('q') => return false,
            "EMC" if open.pop() != Some('m') => return false,
            _ => {}
        }
    }
    open.is_empty()
}

#[test]
fn clips_end_and_resume_marked_content_of_the_same_element() {
    let pdf = render_with_image(&tagged(&[&page(
        r#"{"t":"view","className":"overflow-hidden rounded-lg border border-dashed h-16","children":[
            {"t":"text","text":"Clipped","className":"underline"},
            {"t":"image","asset":0,"alt":"Portrait","className":"size-8 rounded-full"},
            {"t":"view","className":"overflow-hidden rounded-full size-8 bg-gray-200","children":[
                {"t":"text","text":"Nested"}]}]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(P(mc) Figure{Alt=Portrait}(mc) P(mc))"
    );
    let content = &tagged_page_contents(&pdf)[0];
    assert!(nests(content), "{content}");
    assert!(
        !nests("q/P<</MCID 0>>BDC Q EMC"),
        "the check sees crossings"
    );
    assert!(nests(r"q(Q\) EMC)Tj Q"), "strings are skipped");
}

#[test]
fn images_are_figures_with_alt_text_and_decorative_ones_artifacts() {
    let pdf = render_with_image(&tagged(&[&page(
        r#"{"t":"image","asset":0,"alt":"Company logo","className":"w-8"},
           {"t":"image","asset":0,"alt":"","className":"w-8"},
           {"t":"image","asset":0,"role":"artifact","className":"w-8"},
           {"t":"view","role":"figure","alt":"Sales chart","children":[
               {"t":"text","text":"Q1"},{"t":"image","asset":0,"className":"w-8"}]},
           {"t":"view","role":"artifact","children":[{"t":"text","text":"Decoration"}]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Figure{Alt=Company logo}(mc) Figure{Alt=Sales chart}(mc mc))"
    );
    let content = tagged_page_contents(&pdf).join("\n");
    // The logo, the figure's text and its image are real content; the two
    // decorative images (one run) and the decorative text are artifacts.
    assert_eq!(content.matches("<</MCID").count(), 3, "{content}");
    assert_eq!(
        content.matches("/Artifact<</Type/Layout>>BDC").count(),
        2,
        "{content}"
    );
}

#[test]
fn tables_tag_sections_header_scopes_spans_and_fill_rows() {
    let cell =
        |text: &str| format!(r#"{{"t":"cell","children":[{{"t":"text","text":"{text}"}}]}}"#);
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"table","children":[
            {{"t":"row","header":true,"children":[{},{},{}]}},
            {{"t":"row","children":[{{"t":"cell","role":"th","children":[{{"t":"text","text":"Tea"}}]}},{{"t":"cell","value":250}},{{"t":"cell","rowSpan":2,"children":[{{"t":"text","text":"Note"}}]}}]}},
            {{"t":"row","children":[{{"t":"cell","colSpan":2,"children":[{{"t":"text","text":"Both"}}]}}]}},
            {{"t":"row","children":[{}]}},
            {{"t":"row","footer":true,"children":[{{"t":"cell","role":"th","scope":"both","children":[{{"t":"text","text":"Sum"}}]}},{{"t":"cell","value":250}}]}}
        ]}}"#,
        cell("Item"),
        cell("Price"),
        cell("Remark"),
        cell("Short")
    ))]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Table(\
         THead(TR(TH{Scope=Column}(mc) TH{Scope=Column}(mc) TH{Scope=Column}(mc))) \
         TBody(TR(TH{Scope=Row}(mc) TD(mc) TD{RowSpan=2}(mc)) TR(TD{ColSpan=2}(mc)) TR(TD(mc) TD TD)) \
         TFoot(TR(TH{Scope=Both}(mc) TD(mc) TD))))"
    );
}

/// The fixture also runs through the reference PDF/UA validator.
fn accessibility_structure() -> Vec<u8> {
    let input = fixture("accessibility/structure.json");
    engine()
        .render(
            RenderInput::new(&input).with_assets(common::fixture_assets("accessibility/structure")),
        )
        .expect("render")
}

#[test]
fn hidden_rows_leave_no_tags_and_split_cells_keep_their_visible_headers() {
    let pdf = accessibility_structure();
    assert_eq!(all(&pdf, "TR").len(), 4);
    assert_eq!(all(&pdf, "THead").len(), 1);
    assert!(all(&pdf, "TH")[0].contains("RowSpan=2"));
    assert!(all(&pdf, "TD")[0].matches("mc").count() > 1);
    let text = String::from_utf8_lossy(&pdf);
    let headers = structure::dictionaries(&text, "TH");
    assert_eq!(headers.len(), 6);
    let ids: Vec<_> = headers
        .iter()
        .map(|header| {
            let (_, rest) = header.split_once("/ID(").expect("header ID");
            let (id, _) = rest.split_once(')').expect("ID end");
            format!("({id})")
        })
        .collect();
    let check = |dictionary: &str, expected: &[usize]| {
        let (_, rest) = dictionary.split_once("/Headers[").expect("headers array");
        let (actual, _) = rest.split_once(']').expect("headers end");
        let expected = expected
            .iter()
            .map(|&index| ids[index].as_str())
            .collect::<String>();
        assert_eq!(actual, expected);
    };
    check(headers[2], &[1]); // Q1 belongs to Volume.
    check(headers[3], &[1]); // Q2 belongs to Volume.
    check(headers[4], &[0]); // Paper belongs to Item.
    let cells = structure::dictionaries(&text, "TD");
    assert_eq!(cells.len(), 3);
    check(cells[0], &[1, 2, 4]); // Split cell: Volume, Q1, Paper.
    check(cells[1], &[1, 3, 4]); // Volume, Q2, Paper.
    check(cells[2], &[1, 2, 3, 5]); // Combined across both quarters, Ink.
}

#[test]
fn inline_roles_formulas_notes_lists_and_figures_are_tagged() {
    let pdf = accessibility_structure();
    let outline = outline(&pdf);
    assert!(
        outline.contains("P(Span(mc) Em(mc) Strong(mc) Reference(Link{Alt=[1]}(mc annot)))"),
        "{outline}"
    );
    assert!(outline.contains("Note(mc) Formula{Alt=E equals m c squared}(mc)"));
    assert!(outline.contains("L{ListNumbering=Decimal}(LI(Lbl(mc) LBody(P(mc)))"));
    let text = String::from_utf8_lossy(&pdf);
    assert!(structure::dictionaries(&text, "Note")[0].contains("/ID("));
    let figures = structure::dictionaries(&text, "Figure");
    assert_eq!(figures.len(), 1);
    assert!(figures[0].contains("/Alt(Color swatch)"));
    let (_, rest) = figures[0].split_once("/BBox[").expect("figure bounds");
    let (edges, _) = rest.split_once(']').expect("bounds end");
    let edges: Vec<f32> = edges
        .split_whitespace()
        .map(|edge| edge.parse().expect("coordinate"))
        .collect();
    assert_eq!(edges.len(), 4);
    assert_eq!(edges[0], 10.0);
    assert_eq!(edges[2] - edges[0], 24.0);
    assert_eq!(edges[3] - edges[1], 12.0);
}

#[test]
fn a_figure_spanning_pages_has_no_single_page_bbox() {
    let long = "A description printed within a figure. ".repeat(100);
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"view","role":"figure","alt":"Figure description","children":[{{"t":"text","text":"{long}"}}]}}"#
    ))]));
    assert!(common::page_count(&pdf) > 1);
    let text = String::from_utf8_lossy(&pdf);
    let figures = structure::dictionaries(&text, "Figure");
    assert_eq!(figures.len(), 1);
    assert!(!figures[0].contains("/BBox"));
}

#[test]
fn a_presentation_table_has_no_table_structure() {
    let pdf = render(&tagged(&[&page(
        r#"{"t":"table","role":"presentation","children":[
            {"t":"row","children":[{"t":"cell","children":[{"t":"text","text":"Left"}]},{"t":"cell","children":[{"t":"text","text":"Right"}]}]}
        ]}"#,
    )]));
    assert_eq!(outline(&pdf), "Document{Lang=en}(P(mc) P(mc))");
}

#[test]
fn repeated_header_rows_and_running_totals_are_artifacts() {
    let rows: Vec<String> = (0..30)
        .map(|index| {
            format!(
                r#"{{"t":"row","children":[{{"t":"cell","children":[{{"t":"text","text":"Row {index}"}}]}},{{"t":"cell","value":100}}]}}"#
            )
        })
        .collect();
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"table","columns":[{{}},{{"sum":true}}],"runningTotals":{{"carryForwardLabel":"Carried","broughtForwardLabel":"Brought"}},"children":[
            {{"t":"row","header":true,"children":[{{"t":"cell","children":[{{"t":"text","text":"Item"}}]}},{{"t":"cell","children":[{{"t":"text","text":"Amount"}}]}}]}},
            {}
        ]}}"#,
        rows.join(",")
    ))]));
    let pages = common::page_count(&pdf);
    assert!(pages >= 2, "the table spans pages");
    // The header cells hold the content of their first page only.
    assert_eq!(
        all(&pdf, "THead"),
        ["THead(TR(TH{Scope=Column}(mc) TH{Scope=Column}(mc)))"]
    );
    assert_eq!(all(&pdf, "TD").len(), 60, "every body cell once");
    let later = tagged_page_contents(&pdf)[1].clone();
    assert!(
        later.contains("/Artifact<</Type/Pagination>>BDC"),
        "the repeated header and the running totals: {later}"
    );
    assert!(
        !contains(&pdf, "Carried)"),
        "running totals stay out of the structure"
    );
}

#[test]
fn data_tables_get_the_same_structure() {
    let mut json: serde_json::Value =
        serde_json::from_slice(&fixture("documents/data-table.json")).expect("corpus JSON");
    json["tagged"] = serde_json::Value::Bool(true);
    let ir = serde_json::to_vec(&json).expect("JSON");
    let assets = common::fixture_assets("documents/data-table");
    let pdf = common::documents_engine()
        .render(RenderInput::new(&ir).with_assets(assets))
        .expect("render");
    let heads = all(&pdf, "THead");
    assert!(!heads.is_empty());
    assert!(
        heads
            .iter()
            .all(|head| head.starts_with("THead(TR(TH{Scope=Column}(mc)")),
        "{heads:?}"
    );
    assert!(
        all(&pdf, "TBody")
            .iter()
            .all(|body| body.contains("TR(TD(mc)"))
    );
}

#[test]
fn headers_footers_page_numbers_and_backgrounds_are_artifacts() {
    let pdf = render(&tagged(&[
        r##"{"size":{"width":300,"height":200},"className":"p-4 bg-gray-100",
        "header":{"t":"text","text":"Running title","className":"border-b"},
        "footer":{"t":"text","text":["Page ",{"t":"pageNumber"}," of ",{"t":"totalPages"}]},
        "children":[{"t":"text","text":"Body","className":"bg-yellow-100"}]}"##,
    ]));
    assert_eq!(outline(&pdf), "Document{Lang=en}(P(mc))");
    let content = &tagged_page_contents(&pdf)[0];
    for artifact in [
        "/Subtype/Header",
        "/Subtype/Footer",
        "/Type/Background",
        "/Type/Layout",
    ] {
        assert!(content.contains(artifact), "{artifact} in {content}");
    }
}

#[test]
fn links_are_link_elements_with_their_annotations() {
    let pdf = render(&tagged(&[
        r##"{"size":{"width":300,"height":200},"className":"p-4",
        "footer":{"t":"view","href":"https://example.com/imprint","children":[{"t":"text","text":"Imprint"}]},
        "children":[
            {"t":"view","href":"https://example.com","children":[{"t":"text","text":"Visit example.com"}]},
            {"t":"view","href":"#end","className":"w-8 h-8 bg-gray-200"},
            {"t":"text","text":"End","id":"end"}
        ]}"##,
    ]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Link{Alt=Visit example.com}(mc annot) Link{Alt=#end}(annot) P(mc) \
         Link{Alt=Imprint}(annot))"
    );
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("/Contents(Visit example.com)"),
        "annotations describe the link"
    );
    assert_eq!(
        text.matches("/StructParent ").count(),
        3,
        "every annotation is tagged"
    );
}

#[test]
fn pdf_ua_inline_structure_follows_logical_order_across_pages() {
    let json = r#"{"v":1,"meta":{"title":"Report","lang":"en"},"standards":["pdf-ua-1"],
        "pages":[{"size":{"width":250,"height":55},"children":[
            {"t":"text","className":"leading-[20pt]","text":[
                "A ",{"t":"span","text":"span","lang":"de"}," ",
                {"t":"span","role":"strong","className":"underline","text":"strong"}," ",
                {"t":"span","role":"em","text":"em"}," ",
                {"t":"span","role":"code","text":"code"}," ",
                {"t":"span","href":"https://example.com/details","text":"First\nSecond\nThird\nFourth"},
                " end"
            ]}
        ]}]}"#;
    let pdf = render(json);
    let tree = outline(&pdf);
    assert!(
        tree.starts_with(
            "Document{Lang=en}(P(mc Span{Lang=de}(mc) mc Strong(mc) mc Em(mc) mc Code(mc) mc Link"
        ),
        "{tree}"
    );
    assert!(tree.ends_with(" mc))"), "{tree}");

    let links = all(&pdf, "Link");
    assert_eq!(links.len(), 1, "one logical Link: {tree}");
    assert_eq!(links[0].matches("annot").count(), 4, "{tree}");
    assert!(links[0].matches("mc").count() >= 2, "{tree}");
    assert!(common::page_count(&pdf) > 1);

    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/Strong/Span"));
    assert!(text.contains("/Em/Span"));
    assert_eq!(text.matches("/Subtype/Link").count(), 4);
    assert_eq!(text.matches("/StructParent ").count(), 4);
    assert!(text.contains("/Contents(First Second Third Fourth)"));
    assert!(tagged_page_contents(&pdf)[0].contains("/Type/Layout"));
}

#[test]
fn inline_artifact_and_region_links_still_own_their_annotations() {
    let pdf = render(&tagged(&[
        r#"{"size":{"width":300,"height":200},"header":{"t":"view","children":[
                {"t":"text","text":[{"t":"span","href":"https://example.com/inline","text":"Inline header"}]},
                {"t":"view","href":"https://example.com/block","children":[{"t":"text","text":"Block header"}]}
            ]},"children":[
                {"t":"text","role":"artifact","text":[{"t":"span","href":"https://example.com/artifact","text":"Artifact link"}]},
                {"t":"text","text":"Body"}
            ]}"#,
    ]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Link{Alt=Artifact link}(annot) P(mc) \
         Link{Alt=Inline header}(annot) Link{Alt=Block header}(annot))"
    );
    let text = String::from_utf8_lossy(&pdf);
    assert_eq!(text.matches("/StructParent ").count(), 3);
}

#[test]
fn text_in_another_language_gets_a_span_in_a_cell() {
    let pdf = render(&tagged(&[&page(
        r#"{"t":"table","children":[{"t":"row","children":[{"t":"cell","children":[{"t":"text","text":"Danke","lang":"de"}]}]}]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Table(TBody(TR(TD(Span{Lang=de}(mc))))))"
    );
}

#[test]
fn pdf_ua_1_writes_its_identification() {
    let json = r#"{"v":1,"meta":{"title":"Report","lang":"en"},"standards":["pdf-ua-1"],"pages":[{"children":[{"t":"text","text":"Hello"}]}]}"#;
    let pdf = render(json);
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/MarkInfo<</Marked true"));
    assert!(text.contains("/ViewerPreferences<</DisplayDocTitle true>>"));
    assert!(
        text.contains("pdfuaid:part>1<"),
        "PDF/UA identification in the XMP"
    );
    assert!(
        text.contains("/Outlines"),
        "PDF/UA needs an outline, even an empty one"
    );
    assert_eq!(outline(&pdf), "Document{Lang=en}(P(mc))");
}

#[test]
fn pdf_ua_1_combines_with_pdf_a() {
    let json = r#"{"v":1,"meta":{"title":"Report","lang":"en","creationDate":"2026-12-01"},"standards":["pdf-a-3b","pdf-ua-1"],"pages":[{"children":[{"t":"text","role":"h1","text":"Hello"}]}]}"#;
    let pdf = render(json);
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("pdfaid:part>3<"), "PDF/A identification");
    assert!(text.contains("pdfuaid:part>1<"), "PDF/UA identification");
    assert_eq!(outline(&pdf), "Document{Lang=en}(H1{T=Hello}(mc))");

    let twice = r#"{"v":1,"meta":{"title":"T","lang":"en"},"standards":["pdf-ua-1","pdf-ua-1"],"pages":[{}]}"#;
    let error = engine().render(twice).expect_err("selected twice");
    assert_error(&error, ErrorCode::InvalidDocument, "standards[1]");
}

#[test]
fn pdf_ua_1_needs_title_language_and_alt_text() {
    let without = |meta: &str| {
        format!(
            r#"{{"v":1,"meta":{meta},"standards":["pdf-ua-1"],"pages":[{{"children":[{{"t":"text","text":"Hi"}}]}}]}}"#
        )
    };
    let error = engine()
        .render(&without(r#"{"lang":"en"}"#))
        .expect_err("no title");
    assert_error(&error, ErrorCode::StandardViolation, "meta.title");
    let error = engine()
        .render(&without(r#"{"title":"T"}"#))
        .expect_err("no lang");
    assert_error(&error, ErrorCode::StandardViolation, "meta.lang");

    let image = r#"{"v":1,"meta":{"title":"T","lang":"en"},"standards":["pdf-ua-1"],"pages":[{"children":[{"t":"view","children":[{"t":"image","asset":0}]}]}]}"#;
    let error = engine()
        .render(RenderInput::new(image.as_bytes()).with_assets(vec![fixture("images/rgb.png")]))
        .expect_err("no alt");
    assert_error(
        &error,
        ErrorCode::StandardViolation,
        "pages[0].children[0].children[0]",
    );

    // A letterhead is drawn again as an artifact (tests/letterhead_redraw.rs);
    // without the `letterhead-redraw` feature (WebAssembly) it is refused.
    let letterhead = r#"{"v":1,"meta":{"title":"T","lang":"en"},"standards":["pdf-ua-1"],"pages":[{"letterhead":{"asset":0}}]}"#;
    let result = engine().render(
        RenderInput::new(letterhead.as_bytes()).with_assets(vec![fixture("pdf/letterhead.pdf")]),
    );
    if cfg!(feature = "letterhead-redraw") {
        result.expect("letterhead");
    } else {
        let error = result.expect_err("no redraw");
        assert_error(
            &error,
            ErrorCode::UnsupportedLetterhead,
            "pages[0].letterhead",
        );
    }
}

#[test]
fn missing_alt_text_warns_and_strict_mode_rejects_it() {
    let json = tagged(&[&page(
        r#"{"t":"image","asset":0,"className":"w-8"},{"t":"view","role":"figure","children":[{"t":"image","asset":0,"className":"w-8"}]}"#,
    )]);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![fixture("images/rgb.png")]);
    let output = engine().render_detailed(input()).expect("render");
    let warnings: Vec<_> = output
        .warnings
        .iter()
        .map(|warning| {
            (
                warning.code(),
                warning.path().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        warnings,
        [
            (
                WarningCode::MissingAltText,
                "pages[0].children[0]".to_owned()
            ),
            (
                WarningCode::MissingAltText,
                "pages[0].children[1]".to_owned()
            ),
        ],
        "the figure's alt covers the image inside it"
    );
    let error = strict_engine().render(input()).expect_err("strict");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.warning(), Some(WarningCode::MissingAltText));
    assert_eq!(error.path(), Some("pages[0].children[0]"));

    // Untagged documents never ask for alt text.
    let untagged = json.replace(r#""tagged":true"#, r#""tagged":false"#);
    let output = strict_engine()
        .render_detailed(
            RenderInput::new(untagged.as_bytes()).with_assets(vec![fixture("images/rgb.png")]),
        )
        .expect("untagged");
    assert!(output.warnings.is_empty(), "{:?}", output.warnings);
}

#[test]
fn blank_figure_descriptions_and_empty_formulas_are_diagnosed() {
    for (role, alt) in [("figure", " "), ("formula", "")] {
        let page = page(&format!(
            r#"{{"t":"view","role":"{role}","alt":"{alt}","children":[{{"t":"text","text":"Content"}}]}}"#
        ));
        let json = tagged(&[&page]);
        let input = || RenderInput::new(json.as_bytes());
        let output = engine().render_detailed(input()).expect("tagged render");
        assert_eq!(output.warnings.len(), 1);
        assert_eq!(output.warnings[0].code(), WarningCode::MissingAltText);
        assert_eq!(output.warnings[0].path(), Some("pages[0].children[0]"));
        let error = strict_engine().render(input()).expect_err("strict");
        assert_eq!(error.warning(), Some(WarningCode::MissingAltText));

        let standard = json.replace(r#""tagged":true"#, r#""standards":["pdf-ua-1"]"#);
        let error = engine().render(&*standard).expect_err("PDF/UA-1");
        assert_error(&error, ErrorCode::StandardViolation, "pages[0].children[0]");
    }
}

#[test]
fn unknown_roles_warn_once_and_strict_mode_rejects_them() {
    let json = tagged(&[&page(
        r#"{"t":"text","role":"heading","text":"A"},{"t":"text","role":"heading","text":"B"},{"t":"image","asset":0,"alt":"x","role":"section","className":"w-8"}"#,
    )]);
    let input = || RenderInput::new(json.as_bytes()).with_assets(vec![fixture("images/rgb.png")]);
    let output = engine().render_detailed(input()).expect("render");
    let roles: Vec<_> = output
        .warnings
        .iter()
        .filter(|warning| warning.code() == WarningCode::UnknownRole)
        .map(|warning| warning.path().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        roles,
        ["pages[0].children[0].role", "pages[0].children[2].role"]
    );
    assert_eq!(
        outline(&output.pdf),
        "Document{Lang=en}(P(mc) P(mc) Figure{Alt=x}(mc))"
    );
    let error = strict_engine().render(input()).expect_err("strict");
    assert_eq!(error.code(), ErrorCode::InvalidDocument);
    assert_eq!(error.warning(), Some(WarningCode::UnknownRole));
    assert_eq!(error.path(), Some("pages[0].children[0].role"));
}

#[test]
fn a_lang_that_is_not_a_language_tag_warns_and_is_left_out() {
    // Like `meta.lang`, a node's `lang` is a BCP 47 tag. Other values are
    // reported once each and left out of the structure tree, so the
    // enclosing language applies; valid tags inside still apply.
    let json = tagged(&[&page(
        r#"{"t":"text","text":"Hallo","lang":"de DE"},
           {"t":"text","text":["Hi ",{"t":"span","text":"there","lang":""}]},
           {"t":"view","lang":"de DE","children":[{"t":"text","text":"Salut","lang":"fr"}]},
           {"t":"table","children":[{"t":"row","children":[{"t":"cell","lang":"de_DE","children":[{"t":"text","text":"Danke"}]}]}]}"#,
    )]);
    let input = || RenderInput::new(json.as_bytes());
    let output = engine().render_detailed(input()).expect("render");
    let langs: Vec<_> = output
        .warnings
        .iter()
        .filter(|warning| warning.code() == WarningCode::InvalidValue)
        .map(|warning| warning.path().unwrap_or_default().to_owned())
        .collect();
    assert_eq!(
        langs,
        [
            "pages[0].children[0].lang",
            "pages[0].children[1].text[1].lang",
            "pages[0].children[3].children[0].children[0].lang",
        ]
    );
    assert_eq!(
        outline(&output.pdf),
        "Document{Lang=en}(P(mc) P(mc Span(mc)) P{Lang=fr}(mc) Table(TBody(TR(TD(mc)))))"
    );
    let error = strict_engine().render(input()).expect_err("strict");
    assert_eq!(error.code(), ErrorCode::UnsupportedClass);
    assert_eq!(error.warning(), Some(WarningCode::InvalidValue));
    assert_eq!(error.path(), Some("pages[0].children[0].lang"));
}

#[test]
fn untagged_documents_have_no_structure() {
    let document = |tagged: &str| {
        format!(
            r#"{{"v":1,"meta":{{"title":"T","lang":"en"}}{tagged},"pages":[{{"children":[{{"t":"text","role":"h1","text":"Hi"}},{{"t":"view","href":"https://example.com","children":[{{"t":"text","text":"Link"}}]}}]}}]}}"#
        )
    };
    let plain = render(&document(""));
    assert!(!contains(&plain, "/StructTreeRoot"));
    assert!(!contains(&plain, "/MarkInfo"));
    assert!(
        !contains(&plain, "/Contents("),
        "no annotation descriptions"
    );
    assert!(
        tagged_page_contents(&plain)
            .iter()
            .all(|content| !content.contains("BDC"))
    );
    assert_eq!(render(&document(r#","tagged":false"#)), plain);
    assert_eq!(render(&document(r#","standards":[]"#)), plain);
}

#[test]
fn tagged_output_is_deterministic() {
    let long = "Lorem ipsum dolor sit amet. ".repeat(200);
    let json = tagged(&[&page(&format!(
        r#"{{"t":"text","role":"h1","text":"Title"}},{{"t":"text","text":"{long}"}},{{"t":"view","href":"https://example.com","children":[{{"t":"text","text":"Link"}}]}}"#
    ))]);
    let with_threads = |threads: usize| {
        Engine::new(EngineOptions {
            threads: Threads::Count(std::num::NonZeroUsize::new(threads).expect("non-zero")),
            ..engine_options()
        })
        .expect("engine")
        .render(json.as_bytes())
        .expect("render")
    };
    let one = with_threads(1);
    assert_eq!(with_threads(4), one);
    assert_eq!(with_threads(1), one);
}

#[test]
fn the_markup_path_reads_the_tagging_fields() {
    let markup = br#"<rpdf-document title="Report" lang="en" standards="[&quot;pdf-ua-1&quot;]" tagged=""><rpdf-page><rpdf-view role="figure" alt="Chart"><rpdf-text>Q1</rpdf-text></rpdf-view><rpdf-table><rpdf-row header=""><rpdf-cell scope="both"><rpdf-text>Item</rpdf-text></rpdf-cell></rpdf-row></rpdf-table></rpdf-page></rpdf-document>"#;
    let json = r#"{"v":1,"meta":{"title":"Report","lang":"en"},"standards":["pdf-ua-1"],"tagged":true,"pages":[{"children":[{"t":"view","role":"figure","alt":"Chart","children":[{"t":"text","text":"Q1"}]},{"t":"table","children":[{"t":"row","header":true,"children":[{"t":"cell","scope":"both","children":[{"t":"text","text":"Item"}]}]}]}]}]}"#;
    let from_markup = engine()
        .render(RenderInput::markup(markup))
        .expect("markup");
    assert_eq!(from_markup, render(json));
    assert_eq!(
        outline(&from_markup),
        "Document{Lang=en}(Figure{Alt=Chart}(mc) Table(THead(TR(TH{Scope=Both}(mc)))))"
    );
}

#[test]
fn invisible_content_has_no_tags() {
    let pdf = render(&tagged(&[&page(
        r#"{"t":"text","role":"h2","text":["Results ",{"t":"span","className":"invisible","text":"so far"}]},
        {"t":"text","className":"invisible","text":"Gone"},
        {"t":"view","role":"section","className":"invisible","children":[
            {"t":"text","text":"Gone"},
            {"t":"text","className":"visible","text":"Shown"}]},
        {"t":"view","role":"list","children":[
            {"t":"view","role":"listitem","children":[{"t":"text","text":"One"}]},
            {"t":"view","role":"listitem","className":"invisible","children":[{"t":"text","text":"Two"}]}]},
        {"t":"view","href":"https://example.com","className":"invisible","children":[{"t":"text","className":"visible","text":"No link"}]}"#,
    )]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(H2{T=Results}(mc) Sect(P(mc)) L{ListNumbering=None}(LI(LBody(P(mc)))) P(mc))"
    );
    let figure = render_with_image(&tagged(&[&page(
        r#"{"t":"image","asset":0,"alt":"Gone","className":"invisible"},{"t":"text","text":"Shown"}"#,
    )]));
    assert_eq!(outline(&figure), "Document{Lang=en}(P(mc))");
    assert!(
        !contains(&figure, "/Subtype/Image"),
        "nor is it in the file"
    );
}

#[test]
fn invisible_cells_are_empty_and_invisible_rows_are_left_out() {
    let cell = |class: &str, word: &str| {
        format!(
            r#"{{"t":"cell","className":"{class}","children":[{{"t":"text","text":"{word}"}}]}}"#
        )
    };
    let row = |class: &str, second: &str| {
        let cells = [cell("", "a"), cell(second, "b")].join(",");
        format!(r#"{{"t":"row","className":"{class}","children":[{cells}]}}"#)
    };
    let table = |class: &str| {
        let rows = [row("", "invisible"), row("invisible", ""), row("", "")].join(",");
        let table = format!(r#"{{"t":"table","className":"{class}","children":[{rows}]}}"#);
        outline(&render(&tagged(&[&page(&table)])))
    };
    assert_eq!(
        table(""),
        "Document{Lang=en}(Table(TBody(TR(TD(mc) TD) TR(TD(mc) TD(mc)))))"
    );
    assert_eq!(table("invisible"), "Document{Lang=en}");
}

/// The `/ActualText` of every `Lbl` of `pdf`, in UTF-16.
fn actual_texts(pdf: &[u8]) -> Vec<Option<String>> {
    let text = String::from_utf8_lossy(pdf);
    structure::dictionaries(&text, "Lbl")
        .into_iter()
        .map(|label| {
            let (_, text) = label.split_once("/ActualText")?;
            Some(
                text.split(['/', '>'])
                    .next()?
                    .trim_start_matches('<')
                    .to_owned(),
            )
        })
        .collect()
}

#[test]
fn list_markers_are_the_labels_of_their_items() {
    let items = r#"[{"t":"text","role":"listitem","text":"One"},
        {"t":"view","role":"listitem","children":[{"t":"text","text":"Two"},{"t":"text","text":"More"}]},
        {"t":"text","role":"listitem","className":"list-none","text":"Three"},
        {"t":"text","role":"listitem","className":"invisible","text":"Four"}]"#;
    for (class, start, numbering, drawn) in [
        ("list-decimal", 1, "Decimal", None),
        ("list-[decimal-leading-zero]", 8, "Decimal", None),
        // The first label, `i`, could be a roman number too.
        ("list-[lower-alpha]", 9, "LowerAlpha", None),
        ("list-[upper-alpha]", 1, "UpperAlpha", None),
        ("list-[lower-roman]", 1, "LowerRoman", None),
        ("list-[upper-roman]", 5, "UpperRoman", None),
        ("list-['–']", 1, "None", None),
        // Drawn ones have no characters to read, so the label has them.
        ("list-disc", 1, "Disc", Some("FEFF2022")),
        ("list-[circle]", 1, "Circle", Some("FEFF25E6")),
        ("list-[square]", 1, "Square", Some("FEFF25AA")),
    ] {
        for place in ["", "list-inside"] {
            let pdf = render(&tagged(&[&page(&format!(
                r#"{{"t":"view","role":"list","className":"pl-6 {class} {place}","start":{start},"children":{items}}}"#
            ))]));
            assert_eq!(
                outline(&pdf),
                format!(
                    "Document{{Lang=en}}(L{{ListNumbering={numbering}}}(LI(Lbl(mc) LBody(mc)) \
                     LI(Lbl(mc) LBody(P(mc) P(mc))) LI(LBody(mc))))"
                ),
                "{class}"
            );
            let texts = actual_texts(&pdf);
            assert_eq!(texts.len(), 2);
            assert!(
                texts.iter().all(|text| text.as_deref() == drawn),
                "{class}: {texts:?}"
            );
        }
    }
}

#[test]
fn lists_say_how_their_numbers_are_written() {
    let items = |count: usize| {
        let item = r#"{"t":"text","role":"listitem","text":"One"}"#;
        vec![item; count].join(",")
    };
    for (class, start, count, numbering) in [
        // Numbers that the system cannot write are decimal.
        ("list-[upper-roman]", 4000, 1, "Decimal"),
        ("list-[lower-alpha]", 0, 1, "Decimal"),
        // Next to others, they do not change what the list is numbered with.
        ("list-[upper-roman]", 3999, 2, "UpperRoman"),
        ("list-[lower-alpha]", -1, 3, "LowerAlpha"),
    ] {
        let pdf = render(&tagged(&[&page(&format!(
            r#"{{"t":"view","role":"list","className":"pl-6 {class}","start":{start},"children":[{}]}}"#,
            items(count)
        ))]));
        let start = format!("Document{{Lang=en}}(L{{ListNumbering={numbering}}}(");
        assert!(
            outline(&pdf).starts_with(&start),
            "{class}: {}",
            outline(&pdf)
        );
    }
}

#[test]
fn a_field_that_is_an_item_has_its_marker_as_label() {
    let field =
        r#"{"t":"view","role":"listitem","field":{"type":"text","name":"name","label":"Name"}}"#;
    for (class, label) in [("list-decimal", "Lbl(mc) "), ("", "")] {
        let pdf = render(&tagged(&[&page(&format!(
            r#"{{"t":"view","role":"list","className":"pl-6 {class}","children":[{field}]}}"#
        ))]));
        let item = format!("(LI({label}LBody(Form{{Alt=Name}}(annot)))))");
        assert!(outline(&pdf).ends_with(&item), "{}", outline(&pdf));
    }
}

#[test]
fn nested_lists_links_and_figures_keep_their_markers() {
    let list = |class: &str, items: &str| {
        format!(r#"{{"t":"view","role":"list","className":"pl-6 {class}","children":[{items}]}}"#)
    };
    let inner = list(
        "list-disc",
        r#"{"t":"text","role":"listitem","text":"Inner"},{"t":"text","role":"listitem","className":"list-[square]","text":"Other"}"#,
    );
    let items = format!(
        r#"{{"t":"view","role":"listitem","children":[{{"t":"text","text":"Outer"}},{inner}]}},
        {{"t":"view","role":"listitem","children":[]}},
        {{"t":"text","role":"listitem","text":[{{"t":"span","href":"https://example.com","text":"Link"}}]}},
        {{"t":"view","role":"listitem","href":"https://example.com","children":[{{"t":"text","text":"Box"}}]}}"#
    );
    let pdf = render(&tagged(&[&page(&list("list-decimal", &items))]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(L{ListNumbering=Decimal}(\
         LI(Lbl(mc) LBody(P(mc) L{ListNumbering=None}(LI(Lbl(mc) LBody(mc)) LI(Lbl(mc) LBody(mc))))) \
         LI(Lbl(mc)) \
         LI(Lbl(mc) LBody(Link{Alt=Link}(mc annot))) \
         LI(Lbl(mc) LBody(Link{Alt=Box}(mc annot)))))"
    );
    // In a figure and in an artifact, there are no list items.
    let items = r#"{"t":"text","role":"listitem","text":"One"}"#;
    let pdf = render(&tagged(&[&page(&format!(
        r#"{{"t":"view","role":"figure","alt":"A list","children":[{}]}},{{"t":"view","role":"artifact","children":[{}]}}"#,
        list("list-decimal", items),
        list("list-disc", items)
    ))]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Figure{Alt=A list}(mc mc))"
    );
}

#[test]
fn list_markers_pass_the_checks_of_pdf_ua() {
    let json = r#"{"v":1,"meta":{"title":"Report","lang":"en"},"standards":["pdf-ua-1"],"pages":[{"children":[
        {"t":"view","role":"list","className":"list-decimal pl-6 marker:text-red-500","children":[
            {"t":"text","role":"listitem","text":"One"},
            {"t":"view","role":"listitem","children":[
                {"t":"text","text":"Two"},
                {"t":"view","role":"list","className":"list-disc pl-6","children":[{"t":"text","role":"listitem","text":"Inner"}]}]}]}]}]}"#;
    let pdf = strict_engine().render(json).expect("a PDF/UA-1 document");
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(L{ListNumbering=Decimal}(LI(Lbl(mc) LBody(mc)) LI(Lbl(mc) LBody(P(mc) \
         L{ListNumbering=Disc}(LI(Lbl(mc) LBody(mc)))))))"
    );
}

#[test]
fn notes_come_after_the_text_that_they_are_in() {
    let pdf = render(&tagged(&[r#"{"notes":[{"text":"Page"}],"children":[
            {"t":"text","role":"h1","text":["Chap",{"t":"note","text":"One"},"ter"]},
            {"t":"view","notes":[{"text":"Box"}],"children":[{"t":"text","text":"Text"}]}]}"#]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(Annot(annot) H1{T=Chapter}(mc Annot(annot)) P(mc) Annot(annot))"
    );
    let pdf = render(&tagged(&[
        r#"{"children":[{"t":"view","href":"https://example.com","notes":[{"text":"no"}],
            "children":[{"t":"text","text":["Vis",{"t":"note","text":"no"},"it"]}]}]}"#,
    ]));
    assert!(contains(&pdf, "/Contents(Visit)"));
}

#[test]
fn a_note_has_an_element_wherever_it_is() {
    let pdf = render(&tagged(&[
        r#"{"children":[{"t":"text","text":[{"t":"note","text":"Alone"}]}]}"#,
    ]));
    assert_eq!(outline(&pdf), "Document{Lang=en}(P(Annot(annot)))");
    // Notes of spans come after the text of their span.
    let pdf = render(&tagged(&[r#"{"children":[{"t":"text","text":[
            {"t":"note","text":"First"},
            {"t":"span","text":["One",{"t":"note","text":"Second"}]},
            {"t":"span","text":"Two"},
            {"t":"note","text":"Third"}]}]}"#]));
    assert_eq!(all(&pdf, "Annot").len(), 3);
    // Only entries can be in a table of contents.
    let pdf = render(&tagged(&[
        r#"{"children":[{"t":"view","role":"toc","notes":[{"text":"Box"}],"children":[
            {"t":"view","role":"tocitem","children":[{"t":"text","text":"One"}]}]}]}"#,
    ]));
    assert_eq!(
        outline(&pdf),
        "Document{Lang=en}(TOC(TOCI(mc) TOCI(Annot(annot))))"
    );
}

#[test]
fn notes_of_headers_have_one_element_for_all_pages() {
    let pdf = render(&tagged(&[r#"{"size":{"width":300,"height":200},
        "header":{"t":"text","text":["Page ",{"t":"pageNumber"},{"t":"note","text":"Header"}]},
        "children":[{"t":"text","text":"First","className":"break-after-page"},{"t":"text","text":"Second"}]}"#]));
    assert_eq!(all(&pdf, "Annot"), ["Annot(annot annot)"]);
}

#[test]
fn notes_that_are_not_shown_have_no_element() {
    let pdf = render(&tagged(&[r#"{"children":[
            {"t":"view","className":"h-[10pt] overflow-hidden","children":[
                {"t":"text","className":"mt-[60pt]","text":["Cut",{"t":"note","text":"no"}]}]},
            {"t":"text","className":"invisible","text":["Hidden",{"t":"note","text":"no"}]},
            {"t":"text","text":["Shown",{"t":"note","text":"yes"}]}]}"#]));
    assert_eq!(all(&pdf, "Annot"), ["Annot(annot)"]);
}
