//! Markup parsing against real React 19 static-render output.

mod common;

use common::{body, markup, markup_error, markup_with, page};
use rpdf_spike_markup::ErrorCode;
use serde_json::json;

#[test]
fn merges_text_across_react_separators_and_decodes_entities() {
    // React 19.3.1 output for adjacent text children with escapes.
    let ir = markup(&page(
        "<rpdf-text>Hello <!-- -->world<!-- --> <!-- -->3<!-- --> &amp; &lt;b&gt; &quot;q&quot; &#x27;s&#x27;</rpdf-text>",
    ));
    assert_eq!(
        body(&ir),
        &json!([{ "t": "text", "c": ["Hello world 3 & <b> \"q\" 's'"] }])
    );
}

#[test]
fn reads_class_style_role_and_id_on_custom_elements() {
    let ir = markup(&page(
        r#"<rpdf-view id="_R_2_" class="flex gap-4" style="font-size:12px;line-height:1.5;--x:3;-ms-transform:none;background:url(&quot;a;b&quot;)" role="h1"><rpdf-text>x</rpdf-text></rpdf-view>"#,
    ));
    assert_eq!(
        body(&ir)[0],
        json!({
            "t": "view",
            "cls": "flex gap-4",
            "style": {
                "font-size": "12px",
                "line-height": "1.5",
                "--x": "3",
                "-ms-transform": "none",
                "background": "url(\"a;b\")"
            },
            "role": "h1",
            "id": "_R_2_",
            "c": [{ "t": "text", "c": ["x"] }]
        })
    );
}

#[test]
fn ignores_completed_suspense_boundaries() {
    let ir = markup(&page(
        "<!--$--><rpdf-text>loaded: <!-- -->async &amp; data</rpdf-text><!--/$-->",
    ));
    assert_eq!(
        body(&ir),
        &json!([{ "t": "text", "c": ["loaded: async & data"] }])
    );
}

#[test]
fn wraps_inline_content_of_block_containers_in_anonymous_text() {
    let ir = markup(&page(
        "<rpdf-view>Total: <rpdf-span class=\"font-bold\">42</rpdf-span> <rpdf-text>p</rpdf-text>  </rpdf-view>",
    ));
    assert_eq!(
        body(&ir)[0]["c"],
        json!([
            { "t": "text", "c": ["Total: ", { "t": "span", "cls": "font-bold", "c": ["42"] }, " "] },
            { "t": "text", "c": ["p"] }
        ])
    );
}

#[test]
fn builds_pages_slots_and_placeholders() {
    let ir = markup(
        r#"<rpdf-document title="T &quot;1&quot;" lang="de-DE"><rpdf-page size="A4" class="p-8"><rpdf-slot name="footer"><rpdf-text>Page <rpdf-page-number></rpdf-page-number> of <rpdf-total-pages></rpdf-total-pages></rpdf-text></rpdf-slot><rpdf-text>Body</rpdf-text></rpdf-page></rpdf-document>"#,
    );
    assert_eq!(ir["meta"], json!({ "title": "T \"1\"", "lang": "de-DE" }));
    assert_eq!(ir["pages"][0]["size"], "A4");
    assert_eq!(ir["pages"][0]["cls"], "p-8");
    assert_eq!(
        ir["pages"][0]["footer"],
        json!([{ "t": "text", "c": ["Page ", { "t": "pageNumber" }, " of ", { "t": "totalPages" }] }])
    );
}

#[test]
fn resolves_tables_images_and_side_channel() {
    let side =
        r#"{"data":[{"rows":[["Item",2,1999],["Other",1,null]]}],"assets":[{"kind":"image"}]}"#;
    let columns = "[{&quot;key&quot;:&quot;name&quot;,&quot;header&quot;:&quot;Item&quot;},\
        {&quot;key&quot;:&quot;qty&quot;,&quot;header&quot;:&quot;Qty&quot;,&quot;align&quot;:&quot;right&quot;},\
        {&quot;key&quot;:&quot;cents&quot;,&quot;header&quot;:&quot;Amount&quot;,&quot;sum&quot;:true}]";
    let ir = markup_with(
        &page(&format!(
            r#"<rpdf-image asset="0" alt="Logo"></rpdf-image><rpdf-table class="text-sm odd:bg-gray-50" columns="{columns}" data="0" repeat-header=""><rpdf-row header=""><rpdf-cell colspan="3">Head</rpdf-cell></rpdf-row></rpdf-table>"#
        )),
        side,
        &[2048],
    );
    assert_eq!(
        body(&ir)[0],
        json!({ "t": "image", "asset": 0, "alt": "Logo" })
    );
    assert_eq!(body(&ir)[1]["data"], 0);
    assert_eq!(body(&ir)[1]["repeatHeader"], true);
    assert_eq!(body(&ir)[1]["columns"][2]["sum"], true);
    assert_eq!(
        body(&ir)[1]["c"],
        json!([{
            "t": "row",
            "header": true,
            "c": [{ "t": "cell", "colSpan": 3, "c": [{ "t": "text", "c": ["Head"] }] }]
        }])
    );
    assert_eq!(ir["data"][0]["rows"][0], json!(["Item", 2, 1999]));
    assert_eq!(ir["assets"], json!([{ "kind": "image", "len": 2048 }]));
}

#[test]
fn rejects_error_and_pending_suspense_boundaries() {
    // A component threw inside <Suspense> (React 19.0 also uses this marker on abort).
    let error = markup_error(&page(
        "<!--$!--><template></template><rpdf-text>fb</rpdf-text><!--/$-->",
    ));
    assert_eq!(error.code, ErrorCode::IncompleteRender);
    // React 19.3: aborted prerender with a pending boundary plus a trailing script.
    let pending = markup_error(
        "<rpdf-document><rpdf-page><!--$?--><template id=\"B:0\"></template><rpdf-text>fb</rpdf-text><!--/$--></rpdf-page></rpdf-document><script>requestAnimationFrame(function(){$RT=performance.now()});</script>",
    );
    assert_eq!(pending.code, ErrorCode::IncompleteRender);
    let script = markup_error("<rpdf-document></rpdf-document><script>x()</script>");
    assert!(script.message.contains("unsupported element <script>"));
}

#[test]
fn rejects_contract_violations_with_locations() {
    let cases = [
        (String::new(), "no <rpdf-document>"),
        (page("<div>x</div>"), "unsupported element <div>"),
        (
            page("<rpdf-view onclick=\"x\"></rpdf-view>"),
            "unknown attribute `onclick`",
        ),
        (page("<rpdf-view></rpdf-text>"), "expected </rpdf-view>"),
        (
            page("<rpdf-text>&copy;</rpdf-text>"),
            "unsupported character reference",
        ),
        (
            "<rpdf-document>loose text</rpdf-document>".to_owned(),
            "text directly inside",
        ),
        (
            "<rpdf-document><rpdf-view></rpdf-view></rpdf-document>".to_owned(),
            "not allowed here",
        ),
        (
            page("<rpdf-text><rpdf-view></rpdf-view></rpdf-text>"),
            "not allowed inside text",
        ),
        (
            page("<rpdf-image asset=\"0\"></rpdf-image>"),
            "asset 0 does not exist",
        ),
        (
            "<rpdf-document><rpdf-page><rpdf-view>".to_owned(),
            "unclosed <rpdf-view>",
        ),
        (
            page("<rpdf-view>"),
            "expected </rpdf-view>, found </rpdf-page>",
        ),
    ];
    for (input, expected) in cases {
        let error = markup_error(&input);
        assert_eq!(error.code, ErrorCode::InvalidDocument, "{input}");
        assert!(
            error.to_string().contains(expected),
            "`{input}` produced `{error}`, expected `{expected}`"
        );
    }
    let located = markup_error(&page(
        "<rpdf-view><rpdf-text><rpdf-view></rpdf-view></rpdf-text></rpdf-view>",
    ));
    assert_eq!(located.path.as_deref(), Some("pages[0].c[0].c[0].c[0]"));
}

#[test]
fn rejects_invalid_utf8() {
    let error = rpdf_spike_markup::parse_markup(b"<rpdf-document>\xff</rpdf-document>", "", &[])
        .expect_err("invalid UTF-8");
    assert_eq!(error.offset, Some(15));
}
