//! Read and validate invoice XML as bytes and as text with tight limits:
//! decoding, the XML reader, the CII and UBL mapping, the validation and
//! the JSON of each reading and validation. The repeated parts of a model
//! stay within its budget.
#![no_main]

use std::mem::size_of_val;

use libfuzzer_sys::fuzz_target;
use rentnerpdf::invoice::{Invoice, Limits, Reading, Severity, Source, Validation, read, validate};

/// The bytes of the repeated parts of the model, such as the lines, which
/// the reader counts against the budget before it reads them.
fn repeated_bytes(invoice: &Invoice) -> usize {
    let parties = [
        &invoice.seller,
        &invoice.buyer,
        &invoice.payee,
        &invoice.tax_representative,
    ];
    let party_ids = parties
        .into_iter()
        .flatten()
        .map(|party| size_of_val(party.ids.as_slice()));
    let lines = invoice.lines.iter().map(|line| {
        let item = line.item.as_ref().map_or(0, |item| {
            size_of_val(item.classifications.as_slice()) + size_of_val(item.attributes.as_slice())
        });
        size_of_val(line.allowances.as_slice()) + size_of_val(line.charges.as_slice()) + item
    });
    party_ids.chain(lines).sum::<usize>()
        + size_of_val(invoice.lines.as_slice())
        + size_of_val(invoice.notes.as_slice())
        + size_of_val(invoice.preceding_invoices.as_slice())
        + size_of_val(invoice.payment.means.as_slice())
        + size_of_val(invoice.allowances.as_slice())
        + size_of_val(invoice.charges.as_slice())
        + size_of_val(invoice.tax_breakdown.as_slice())
        + size_of_val(invoice.supporting_documents.as_slice())
}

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
        // Sixteen bytes per byte of text, which takes at most three per
        // byte of XML, and at least 64 KiB.
        if let Reading::Ready(invoice) = &reading {
            assert!(repeated_bytes(invoice) <= (48 * bytes.len()).max(64 * 1024));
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
