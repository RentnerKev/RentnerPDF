//! Read and validate invoice XML as bytes and as text with tight limits:
//! decoding, the XML reader, the CII and UBL mapping, the validation and
//! the JSON of each reading and validation. The repeated parts of a model
//! stay within its budget.
#![no_main]

use std::mem::size_of;

use libfuzzer_sys::fuzz_target;
use rentnerpdf::invoice::{Invoice, Limits, Reading, Severity, Source, Validation, read, validate};

/// The bytes allocated for a repeated part of the model.
fn allocated<T>(parts: &Vec<T>) -> usize {
    parts.capacity() * size_of::<T>()
}

/// The bytes allocated for the repeated parts of the model, such as the
/// lines, which the reader counts against the budget before it reads them.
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
        .map(|party| allocated(&party.ids));
    let lines = invoice.lines.iter().map(|line| {
        let item = line.item.as_ref().map_or(0, |item| {
            allocated(&item.classifications) + allocated(&item.attributes)
        });
        allocated(&line.allowances) + allocated(&line.charges) + item
    });
    party_ids.chain(lines).sum::<usize>()
        + allocated(&invoice.lines)
        + allocated(&invoice.notes)
        + allocated(&invoice.preceding_invoices)
        + allocated(&invoice.payment.means)
        + allocated(&invoice.allowances)
        + allocated(&invoice.charges)
        + allocated(&invoice.tax_breakdown)
        + allocated(&invoice.supporting_documents)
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
        // Sixteen bytes per byte of the input, and at least 64 KiB.
        if let Reading::Ready(invoice) = &reading {
            assert!(repeated_bytes(invoice) <= (16 * bytes.len()).max(64 * 1024));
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
