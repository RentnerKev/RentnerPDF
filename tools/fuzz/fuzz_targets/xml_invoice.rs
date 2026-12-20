//! Read and validate invoice XML as bytes and as text with tight limits:
//! decoding, the XML reader, the CII and UBL mapping, the validation and
//! the JSON of each reading and validation.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rentnerpdf::invoice::{Limits, Reading, Severity, Source, Validation, read, validate};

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

        let validation = validate(source, &limits);
        if let Validation::Checked(report) = &validation {
            assert!(report.findings.len() <= 1000);
            for finding in &report.findings {
                assert!(finding.location.line >= 1 && finding.location.column >= 1);
                assert!(!finding.message.is_empty());
            }
            let errors = report
                .findings
                .iter()
                .any(|finding| finding.severity == Severity::Error);
            assert_eq!(report.is_valid(), !errors);
        }
        let json: serde_json::Value =
            serde_json::from_str(&validation.to_json()).expect("the JSON of a validation");
        assert!(json["status"].is_string());
    }
});
