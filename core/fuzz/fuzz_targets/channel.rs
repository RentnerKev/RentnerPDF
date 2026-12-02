//! The columnar channel (D-06): text, end offsets and values of a
//! data-driven table come from the fuzzer, through the IR JSON and through
//! React markup. Taking and validating the buffers, reading cells, running
//! totals and pagination must never panic or fail with an internal error.
#![no_main]

use libfuzzer_sys::arbitrary::{Result, Unstructured};
use libfuzzer_sys::fuzz_target;
use rentnerpdf::RenderInput;
use rentnerpdf::ir::DataChannel;

#[path = "engine.rs"]
mod engine;

/// The three channel buffers and the table's row count.
fn channel(data: &[u8]) -> Result<(u32, Vec<Vec<u8>>)> {
    let mut input = Unstructured::new(data);
    let rows: u32 = input.int_in_range(0..=48)?;
    let valid_values: bool = input.arbitrary()?;
    let mut ends = Vec::new();
    let mut end = 0_u32;
    for _ in 0..rows {
        // Mostly growing ends, sometimes anything.
        end = if input.ratio(1, 8)? {
            input.arbitrary()?
        } else {
            end.saturating_add(input.int_in_range(0..=12)?)
        };
        ends.extend_from_slice(&end.to_le_bytes());
    }
    let mut values = Vec::new();
    for _ in 0..rows {
        let value = if valid_values {
            f64::from(input.int_in_range(-1_000_000_i32..=1_000_000)?)
        } else {
            f64::from_bits(input.arbitrary()?)
        };
        values.extend_from_slice(&value.to_le_bytes());
    }
    let text = input.take_rest().to_vec();
    Ok((rows, vec![text, ends, values]))
}

fuzz_target!(|data: &[u8]| {
    let Ok((rows, buffers)) = channel(data) else {
        return;
    };
    let json = format!(
        r#"{{"v":0,"pages":[{{"size":{{"width":300,"height":200}},"children":[{{"t":"table","rows":{rows},"totals":{{"label":"Summe"}},"runningTotals":{{"carryForwardLabel":"Übertrag"}},"columns":[{{"header":"Text","text":{{"at":0,"len":{rows}}}}},{{"header":"Betrag","sum":true,"format":{{"minorUnits":2}},"values":{{"at":0,"len":{rows}}}}}]}}]}}],"channel":{{"text":0,"ends":1,"values":2}}}}"#
    );
    engine::render(
        engine::engine(),
        RenderInput::new(json.as_bytes()).with_assets(buffers.clone()),
    );
    let markup = format!(
        r#"<rpdf-document><rpdf-page><rpdf-table rows="{rows}" totals="{{&quot;label&quot;:&quot;Total&quot;}}" columns="[{{&quot;header&quot;:&quot;Item&quot;,&quot;text&quot;:{{&quot;at&quot;:0,&quot;len&quot;:{rows}}}}},{{&quot;sum&quot;:true,&quot;values&quot;:{{&quot;at&quot;:0,&quot;len&quot;:{rows}}}}}]"></rpdf-table></rpdf-page></rpdf-document>"#
    );
    let channel = DataChannel {
        text: Some(0),
        ends: Some(1),
        values: Some(2),
    };
    engine::render(
        engine::engine(),
        RenderInput::markup(markup.as_bytes())
            .with_assets(buffers)
            .with_channel(channel),
    );
});
