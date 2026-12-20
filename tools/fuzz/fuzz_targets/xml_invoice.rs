//! Read invoice XML as bytes and as text with tight limits: decoding, the
//! XML reader, the CII and UBL mapping and the JSON of each reading.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::invoice::{Limits, Reading, Source, read};

fuzz_target!(|bytes: &[u8]| {
    if bytes.len() > 1 << 20 {
        return;
    }
    let limits = Limits {
        input_bytes: 1 << 20,
        depth: 32,
        elements: 20_000,
        attributes: 20_000,
    };
    let text = std::str::from_utf8(bytes).ok().map(Source::Text);
    for source in [Some(Source::Bytes(bytes)), text].into_iter().flatten() {
        let reading = read(source, &limits);
        if let Reading::Unreadable(unreadable) = &reading
            && let Some((line, column)) = unreadable.position
        {
            assert!(line >= 1 && column >= 1);
        }
        let json: serde_json::Value =
            serde_json::from_str(&reading.to_json()).expect("the JSON of a reading");
        assert!(json["status"].is_string());
    }
});
