#![allow(clippy::expect_used, clippy::panic, reason = "reads a fixture")]

use crate::invoice::{Limits, Severity, Source, Validation, validate};

/// BR-DE-21 has no recorded case: KoSIT picks its XRechnung scenario by
/// the exact identifier and so never reports the rule.
#[test]
fn warns_about_other_specification_identifiers() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/e-invoices/validation/document-allowance.xrechnung.ubl.xml"
    );
    let xml = std::fs::read_to_string(path)
        .expect("the fixture")
        .replace("kosit:xrechnung_3.0", "kosit:XRechnung_3.0");
    let Validation::Checked(report) = validate(Source::Text(&xml), &Limits::default()) else {
        panic!("an XRechnung invoice");
    };
    let rules: Vec<_> = report
        .findings
        .iter()
        .map(|finding| (finding.rule, finding.severity))
        .collect();
    assert_eq!(rules, [("BR-DE-21", Severity::Warning)]);
}
