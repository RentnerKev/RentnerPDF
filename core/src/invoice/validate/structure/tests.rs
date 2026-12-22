#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "asserts invariants of fixtures"
)]

use std::fs;
use std::path::Path;

use super::lexical::{date_minutes, is_valid};
use super::schema::Lexical;
use super::{cii, ubl};
use crate::invoice::validate::{Validation, validate};
use crate::invoice::{Limits, Source};

/// The structure findings of an invoice as `rule message` lines.
fn structure_findings(xml: &str) -> Vec<String> {
    let Validation::Checked(report) = validate(Source::Text(xml), &Limits::default()) else {
        panic!("an invoice that the validation checks");
    };
    report
        .findings
        .iter()
        .filter(|finding| finding.rule.starts_with("XSD-"))
        .map(|finding| {
            format!(
                "{} {} at {}",
                finding.rule, finding.message, finding.location.path
            )
        })
        .collect()
}

#[test]
fn accepts_schema_valid_fixtures() {
    // The KoSIT Validator finds no schema errors in these, only business
    // rules that some of them break.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    for file in [
        "zugferd/factur-x.xml",
        "e-invoices/all-fields-credit-note.cii.xml",
        "e-invoices/all-fields-credit-note.ubl.xml",
    ] {
        let xml = fs::read_to_string(root.join(file)).expect("the fixture");
        assert_eq!(structure_findings(&xml), Vec::<String>::new(), "{file}");
    }
}

#[test]
fn decodes_the_names_of_the_tables() {
    let schema = &cii::SCHEMA;
    let particles = schema.particles(&schema.types[usize::from(cii::ROOT)]);
    let names: Vec<String> = (0..particles.len)
        .map(|index| {
            schema.qualified_name(
                schema
                    .particle(particles, index)
                    .expect("a particle")
                    .element,
            )
        })
        .collect();
    assert_eq!(
        names,
        [
            "rsm:ExchangedDocumentContext",
            "rsm:ExchangedDocument",
            "rsm:SupplyChainTradeTransaction",
            "rsm:ValuationBreakdownStatement",
        ]
    );
    let required: Vec<bool> = (0..particles.len)
        .map(|index| {
            schema
                .particle(particles, index)
                .expect("a particle")
                .required
        })
        .collect();
    assert_eq!(required, [true, true, true, false]);

    let schema = &ubl::SCHEMA;
    let particles = schema.particles(&schema.types[usize::from(ubl::INVOICE)]);
    let id = (0..particles.len)
        .filter_map(|index| schema.particle(particles, index))
        .find(|particle| schema.qualified_name(particle.element) == "cbc:ID")
        .expect("cbc:ID");
    assert!(id.required && !id.unbounded);
    let namespace = schema.namespace(Some(
        "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2",
    ));
    let names = schema.names();
    assert_eq!(names.matches(id.element, namespace, "ID"), Some(true));
    assert_eq!(names.matches(id.element, None, "ID"), Some(false));
    assert_eq!(names.matches(id.element, namespace, "IDs"), None);
    let lines = (0..particles.len)
        .filter_map(|index| schema.particle(particles, index))
        .find(|particle| schema.qualified_name(particle.element) == "cac:InvoiceLine")
        .expect("cac:InvoiceLine");
    assert!(lines.required && lines.unbounded);
}

#[test]
fn checks_lexical_forms_as_xerces() {
    let valid = |lexical, values: &[&str]| {
        for value in values {
            assert!(is_valid(lexical, value), "{lexical:?} {value:?}");
        }
    };
    let invalid = |lexical, values: &[&str]| {
        for value in values {
            assert!(!is_valid(lexical, value), "{lexical:?} {value:?}");
        }
    };
    valid(Lexical::Decimal, &["1", " -1.50 ", "+.5", "1.", "007"]);
    invalid(
        Lexical::Decimal,
        &["", ".", "1,5", "1e3", "1 000", "--1", "1.2.3"],
    );
    valid(
        Lexical::Date,
        &[
            "2024-02-29",
            "2000-02-29",
            "-0044-03-15",
            "12024-01-01",
            "2024-01-31Z",
            "2024-01-31+14:00",
            "2024-01-31-14:00",
            "2024-01-31+13:59",
        ],
    );
    invalid(
        Lexical::Date,
        &[
            "2023-02-29",
            "1900-02-29",
            "0000-01-01",
            "02024-01-01",
            "2024-13-01",
            "2024-04-31",
            "2024-1-01",
            "20240101",
            "2024-01-01T00:00:00",
            "2024-01-01+15:00",
            "2024-01-01+14:01",
            "2024-01-01-14:30",
            "2024-01-01+13:60",
        ],
    );
    valid(
        Lexical::DateTime,
        &[
            "2024-01-01T12:30:00",
            "2024-01-01T24:00:00",
            "2024-01-01T23:59:59.999-05:30",
        ],
    );
    invalid(
        Lexical::DateTime,
        &[
            "2024-01-01",
            "2024-01-01T24:00:01",
            "2024-01-01T12:60:00",
            "2024-01-01T12:00:00.",
            "2024-01-01T12:00:00+14:01",
        ],
    );
    valid(
        Lexical::Time,
        &["00:00:00", "23:59:59.5Z", "12:00:00-14:00"],
    );
    invalid(
        Lexical::Time,
        &["24:30:00", "12:00", "12:00:60", "12:00:00-14:01"],
    );
    valid(Lexical::Boolean, &["true", " false ", "1", "0"]);
    invalid(Lexical::Boolean, &["TRUE", "yes", ""]);
    valid(
        Lexical::Base64,
        &["", "QUJD", "QUI=", "QQ==", "QU JD\n", "SGVs bG8="],
    );
    invalid(
        Lexical::Base64,
        &["QUJ", "QUJ=D", "QR==", "QUJ=", "Q===", "QU*D"],
    );
    valid(Lexical::Language, &["de", "de-DE", "x-klingon1"]);
    invalid(
        Lexical::Language,
        &["", "de_DE", "1de", "toolonglanguage", "de-"],
    );
    valid(Lexical::Code3, &["C62", " H87 ", "a b"]);
    invalid(Lexical::Code3, &["", "   ", "ABCD"]);
    valid(Lexical::Text, &["", "anything <at> all"]);
}

/// The single structure finding that each case of structure.json has.
const CASES: [(&str, &str); 33] = [
    ("structure-cii-unknown-element", "XSD-UNEXPECTED"),
    ("structure-cii-wrong-order", "XSD-UNEXPECTED"),
    ("structure-cii-missing-element", "XSD-MISSING"),
    ("structure-cii-missing-choice", "XSD-MISSING"),
    ("structure-cii-duplicate-element", "XSD-TOO-MANY"),
    ("structure-cii-duplicate-choice", "XSD-TOO-MANY"),
    ("structure-cii-wrong-namespace", "XSD-NAMESPACE"),
    ("structure-cii-text-in-element", "XSD-UNEXPECTED"),
    ("structure-cii-element-in-value", "XSD-UNEXPECTED"),
    ("structure-cii-unknown-attribute", "XSD-ATTRIBUTE"),
    ("structure-cii-attribute-on-group", "XSD-ATTRIBUTE"),
    ("structure-cii-fixed-attribute", "XSD-VALUE"),
    ("structure-cii-bad-decimal", "XSD-VALUE"),
    ("structure-cii-bad-date", "XSD-VALUE"),
    ("structure-cii-bad-boolean", "XSD-VALUE"),
    ("structure-cii-schema-location", ""),
    ("structure-ubl-unknown-element", "XSD-UNEXPECTED"),
    ("structure-ubl-wrong-order", "XSD-UNEXPECTED"),
    ("structure-ubl-missing-element", "XSD-MISSING"),
    ("structure-ubl-duplicate-element", "XSD-TOO-MANY"),
    ("structure-ubl-wrong-namespace", "XSD-NAMESPACE"),
    ("structure-ubl-unknown-attribute", "XSD-ATTRIBUTE"),
    ("structure-ubl-missing-attribute", "XSD-ATTRIBUTE"),
    ("structure-ubl-bad-decimal", "XSD-VALUE"),
    ("structure-ubl-bad-date", "XSD-VALUE"),
    ("structure-ubl-bad-boolean", "XSD-VALUE"),
    ("structure-ubl-bad-language", "XSD-VALUE"),
    ("structure-ubl-bad-base64", "XSD-VALUE"),
    ("structure-ubl-attachment", ""),
    ("structure-ubl-extension", ""),
    ("structure-ubl-empty-extension", "XSD-MISSING"),
    ("structure-ubl-credit-note-order", "XSD-UNEXPECTED"),
    ("structure-ubl-time-zone-beyond-14", "XSD-VALUE"),
];

#[test]
fn reports_one_finding_per_mistake() {
    // A mistake gives one finding: an element out of order is not also
    // missing, and a wrong namespace is not also unexpected.
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/e-invoices/validation");
    let text = fs::read_to_string(directory.join("cases/structure.json")).expect("the cases");
    let cases: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let cases = cases.as_array().expect("a list of cases");
    assert_eq!(cases.len(), CASES.len());
    for (case, (name, rule)) in cases.iter().zip(CASES) {
        assert_eq!(case["name"], name);
        let base = case["base"].as_str().expect("a base");
        let mut xml = fs::read_to_string(directory.join(base)).expect("the base");
        for edit in case["edits"].as_array().expect("edits") {
            let find = edit[0].as_str().expect("the text to find");
            xml = xml.replacen(find, edit[1].as_str().expect("the replacement"), 1);
        }
        let findings = structure_findings(&xml);
        let rules: Vec<&str> = findings
            .iter()
            .filter_map(|finding| finding.split(' ').next())
            .collect();
        let expected: &[&str] = if rule.is_empty() { &[] } else { &[rule] };
        assert_eq!(rules, expected, "{name}: {findings:?}");
    }
}

#[test]
fn compares_dates_by_their_start() {
    let minutes = |text| date_minutes(text).expect(text);
    assert_eq!(minutes("1970-01-01"), 0);
    assert_eq!(minutes(" 1970-01-02Z "), 1440);
    assert_eq!(minutes("2000-03-01") - minutes("2000-02-28"), 2 * 1440);
    // The day starts at 10:00 and 12:00 UTC.
    assert!(minutes("2026-01-01+14:00") < minutes("2025-12-31-12:00"));
    // The year before 0001 is -0001.
    assert_eq!(minutes("0001-01-01") - minutes("-0001-12-31"), 1440);
    assert!(date_minutes("2026-02-30").is_none());
    assert!(date_minutes("20261231").is_none());
    assert!(date_minutes("2026-12-31+14:01").is_none());
}
