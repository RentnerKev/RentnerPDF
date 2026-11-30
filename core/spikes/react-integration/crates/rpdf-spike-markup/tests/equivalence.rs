//! The same document through JSON and markup produces identical IR.

mod common;

use common::{json, markup_with};

#[test]
fn json_and_markup_inputs_produce_identical_ir() {
    let from_json = json(
        r#"{"v":1,"meta":{"title":"Invoice & Co"},"pages":[{"size":"A4","cls":"p-8","footer":[{"t":"text","c":["Page ",{"t":"pageNumber"}]}],"c":[{"t":"view","cls":"flex","style":{"fontSize":12,"opacity":0.5},"c":[{"t":"image","asset":0,"alt":"Logo"},{"t":"text","role":"h1","c":["Invoice ","42"]}]},{"t":"table","cls":"text-sm","columns":[{"key":"name","header":"Item"},{"key":"cents","header":"Amount","format":{"minorUnits":2,"decimal":",","suffix":" €"},"sum":true}],"data":0,"repeatHeader":true}]}],"data":[{"rows":[["A",100],["B",250]]}],"assets":[{"kind":"image"}]}"#,
        &[512],
    );
    let columns = "[{&quot;key&quot;:&quot;name&quot;,&quot;header&quot;:&quot;Item&quot;},\
        {&quot;key&quot;:&quot;cents&quot;,&quot;header&quot;:&quot;Amount&quot;,\
        &quot;format&quot;:{&quot;minorUnits&quot;:2,&quot;decimal&quot;:&quot;,&quot;,\
        &quot;suffix&quot;:&quot; €&quot;},&quot;sum&quot;:true}]";
    let from_markup = markup_with(
        &format!(
            r#"<rpdf-document title="Invoice &amp; Co"><rpdf-page size="A4" class="p-8"><rpdf-slot name="footer"><rpdf-text>Page <rpdf-page-number></rpdf-page-number></rpdf-text></rpdf-slot><rpdf-view class="flex" style="font-size:12px;opacity:0.5"><rpdf-image asset="0" alt="Logo"></rpdf-image><rpdf-text role="h1">Invoice <!-- -->42</rpdf-text></rpdf-view><rpdf-table class="text-sm" columns="{columns}" data="0" repeat-header=""></rpdf-table></rpdf-page></rpdf-document>"#
        ),
        r#"{"data":[{"rows":[["A",100],["B",250]]}],"assets":[{"kind":"image"}]}"#,
        &[512],
    );
    assert_eq!(from_json, from_markup);
}
