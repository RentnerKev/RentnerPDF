#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "asserts invariants of fixtures"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use super::decimal::Decimal;
use super::finding::{Findings, MAX_FINDINGS};
use super::{Severity, Validation, validate};
use crate::invoice::model::Location;
use crate::invoice::{Limits, Source};
use crate::xml::{self, Detail, Locations};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures/e-invoices/validation")
}

/// A case of the corpus: its XML and the rules that KoSIT reported, or
/// that the validation reports instead where it deviates on purpose.
struct Case {
    name: String,
    xml: String,
    errors: BTreeSet<String>,
    warnings: BTreeSet<String>,
}

fn rules(list: &Json) -> BTreeSet<String> {
    list.as_array()
        .expect("a list of rules")
        .iter()
        .map(|rule| rule.as_str().expect("a rule").to_owned())
        .collect()
}

/// The valid invoices and the recorded cases of
/// scripts/standards/invoice-corpus.ts.
fn cases() -> Vec<Case> {
    let directory = corpus();
    let mut files: Vec<_> = fs::read_dir(&directory)
        .expect("the corpus")
        .map(|entry| entry.expect("an entry").path())
        .collect();
    files.sort();
    let mut cases: Vec<Case> = files
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "xml"))
        .map(|path| Case {
            name: path.file_stem().expect("a name").to_string_lossy().into(),
            xml: fs::read_to_string(path).expect("the XML"),
            errors: BTreeSet::new(),
            warnings: BTreeSet::new(),
        })
        .collect();
    let mut case_files: Vec<_> = fs::read_dir(directory.join("cases"))
        .expect("the cases")
        .map(|entry| entry.expect("an entry").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    case_files.sort();
    for file in case_files {
        let list: Json =
            serde_json::from_str(&fs::read_to_string(&file).expect("the cases")).expect("JSON");
        for case in list.as_array().expect("a list of cases") {
            let name = case["name"].as_str().expect("a name").to_owned();
            let base = case["base"].as_str().expect("a base");
            let mut xml = fs::read_to_string(directory.join(base)).expect("the base");
            for edit in case["edits"].as_array().expect("edits") {
                let find = edit[0].as_str().expect("the text to find");
                let replace = edit[1].as_str().expect("the replacement");
                assert_eq!(xml.matches(find).count(), 1, "{name}: {find}");
                xml = xml.replacen(find, replace, 1);
            }
            let deviation = &case["deviation"];
            let findings = if deviation.is_null() {
                &case["expected"]
            } else {
                assert!(deviation["reason"].is_string(), "{name}: a reason");
                &deviation["findings"]
            };
            cases.push(Case {
                name,
                xml,
                errors: rules(&findings["errors"]),
                warnings: rules(&findings["warnings"]),
            });
        }
    }
    cases
}

/// The warnings about elements that EN 16931 does not use, which the
/// validation does not report.
fn is_deviation(rule: &str) -> bool {
    rule.starts_with("UBL-CR-") || rule.starts_with("CII-SR-")
}

fn found(validation: &Validation, severity: Severity) -> BTreeSet<String> {
    let Validation::Checked(report) = validation else {
        return BTreeSet::from(["not checked".to_owned()]);
    };
    report
        .findings
        .iter()
        .filter(|finding| finding.severity == severity)
        .map(|finding| {
            if finding.rule.starts_with("XSD-") {
                "XSD".to_owned()
            } else {
                finding.rule.to_owned()
            }
        })
        .collect()
}

/// The rules without the deviations, which concern only warnings: the
/// errors among UBL-CR and CII-SR count.
fn comparable(rules: &BTreeSet<String>, warnings: bool) -> BTreeSet<&str> {
    rules
        .iter()
        .map(String::as_str)
        .filter(|rule| !(warnings && is_deviation(rule)))
        .collect()
}

#[test]
fn agrees_with_the_recorded_findings_of_kosit() {
    let mut problems = Vec::new();
    for case in cases() {
        let validation = validate(Source::Text(&case.xml), &Limits::default());
        let errors = found(&validation, Severity::Error);
        if case.errors.contains("XSD") {
            // KoSIT does not check the rules of an invoice with schema errors.
            if !errors.contains("XSD") {
                problems.push(format!("{}: expected schema errors", case.name));
            }
            continue;
        }
        let warnings = found(&validation, Severity::Warning);
        for (kind, expected, actual) in [
            ("errors", &case.errors, &errors),
            ("warnings", &case.warnings, &warnings),
        ] {
            let expected = comparable(expected, kind == "warnings");
            let actual = comparable(actual, kind == "warnings");
            if expected != actual {
                problems.push(format!(
                    "{}: {kind} missing {:?}, extra {:?}",
                    case.name,
                    expected.difference(&actual).collect::<Vec<_>>(),
                    actual.difference(&expected).collect::<Vec<_>>(),
                ));
            }
        }
    }
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn findings_have_positions_and_messages() {
    for case in cases() {
        let Validation::Checked(report) = validate(Source::Text(&case.xml), &Limits::default())
        else {
            continue;
        };
        for finding in &report.findings {
            assert!(
                !finding.message.is_empty(),
                "{}: {}",
                case.name,
                finding.rule
            );
            assert!(
                finding.location.line >= 1,
                "{}: {}",
                case.name,
                finding.rule
            );
            assert!(
                finding.location.path.starts_with('/'),
                "{}: {} at {:?}",
                case.name,
                finding.rule,
                finding.location
            );
        }
    }
}

#[test]
fn reports_minimum_and_basic_wl_as_not_validatable() {
    for profile in ["minimum", "basicwl"] {
        let xml = format!(
            r#"<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100"
                xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
                <rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter>
                <ram:ID>urn:factur-x.eu:1p0:{profile}</ram:ID>
                </ram:GuidelineSpecifiedDocumentContextParameter></rsm:ExchangedDocumentContext>
            </rsm:CrossIndustryInvoice>"#
        );
        let validation = validate(Source::Text(&xml), &Limits::default());
        assert!(
            matches!(validation, Validation::NotValidatable(_)),
            "{profile}: {validation:?}"
        );
        let json: Json = serde_json::from_str(&validation.to_json()).expect("JSON");
        assert_eq!(json["status"], "not-validatable");
    }
}

#[test]
fn passes_on_unsupported_and_unreadable_xml() {
    let unsupported = validate(Source::Text("<Order/>"), &Limits::default());
    assert_eq!(unsupported, Validation::Unsupported);
    let unreadable = validate(Source::Text("<Invoice"), &Limits::default());
    assert!(matches!(unreadable, Validation::Unreadable(_)));
    let json: Json = serde_json::from_str(&unreadable.to_json()).expect("JSON");
    assert_eq!(json["status"], "unreadable");
}

#[test]
fn computes_decimals_exactly() {
    let parse = |text| Decimal::parse(text).expect(text);
    assert_eq!(parse(" 12.50 "), parse("12.5"));
    assert_eq!(
        parse("0.1").checked_add(parse("0.2")).expect("a sum"),
        parse("0.3")
    );
    assert_eq!(parse("2.5").round(0), parse("3"));
    assert_eq!(parse("-2.5").round(0), parse("-2"));
    assert_eq!(parse("1.005").round(2), parse("1.01"));
    assert_eq!(
        parse("82.50")
            .checked_mul(parse("1.25"))
            .expect("a product")
            .round(2),
        parse("103.13")
    );
    assert_eq!(parse("19").shifted_right(2), parse("0.19"));
    assert_eq!(parse("-0.5").to_string(), "-0.5");
    assert_eq!(parse("100.10").to_string(), "100.1");
    assert!(Decimal::parse("1e3").is_none());
    assert!(Decimal::parse("").is_none());
    assert!(Decimal::parse(".").is_none());
    assert_eq!(Decimal::fraction_digits("1.000"), 3);
    assert!(parse("1").cmp(&parse("0.99")).is_gt());
}

#[test]
fn multiplies_beyond_128_bits() {
    fn parse(text: &str) -> Decimal {
        Decimal::parse(text).expect(text)
    }
    fn product(left: &str, right: &str) -> Decimal {
        parse(left).checked_mul(parse(right)).expect("a product")
    }
    // 38 decimals that round to 30, the last dropped digit a 5 with more
    // after it.
    let quantity = "9.1234567890123456789";
    assert_eq!(
        product(quantity, quantity).to_string(),
        "83.237463780975461056950190519988"
    );
    assert_eq!(
        product("-9.1234567890123456789", quantity).to_string(),
        "-83.237463780975461056950190519988"
    );
    // Exactly a half: towards positive infinity, as round() rounds. The
    // result has more digits than parse() reads.
    assert_eq!(
        product("1800.0000000000000005", "10000.000000000000001").to_string(),
        "18000000.000000000006800000000000000001"
    );
    assert_eq!(
        product("-1800.0000000000000005", "10000.000000000000001").to_string(),
        "-18000000.0000000000068"
    );
    // Too large even without the decimals.
    assert!(
        parse("99999999999999999999999999999999")
            .checked_mul(parse("99999999999999999999999999999999"))
            .is_none()
    );
}

#[test]
fn warnings_that_fill_the_findings_keep_an_error() {
    // 250 lines with four attributes that EN 16931 does not use: 1,000
    // warnings of the syntax before the totals, which then do not add up.
    let xml = fs::read_to_string(corpus().join("credit-note.en16931.cii.xml")).expect("fixture");
    let (open, close) = (
        "<ram:IncludedSupplyChainTradeLineItem>",
        "</ram:IncludedSupplyChainTradeLineItem>",
    );
    let start = xml.find(open).expect("a line");
    let end = xml.find(close).expect("the end of the line") + close.len();
    let line = xml[start..end].replacen(
        "<ram:CategoryCode>",
        r#"<ram:CategoryCode listID="5305" listAgencyID="6" listVersionID="1" listURI="urn:test">"#,
        1,
    );
    let xml = format!("{}{}{}", &xml[..start], line.repeat(250), &xml[end..]);
    let Validation::Checked(report) = validate(Source::Text(&xml), &Limits::default()) else {
        panic!("not checked");
    };
    assert_eq!(report.findings.len(), MAX_FINDINGS);
    assert!(report.truncated);
    assert!(!report.is_valid());
    assert!(
        report
            .findings
            .iter()
            .any(|finding| finding.rule == "BR-CO-10" && finding.severity == Severity::Error)
    );
    let json: Json = serde_json::from_str(&Validation::Checked(report).to_json()).expect("JSON");
    assert_eq!(json["status"], "invalid");
}

#[test]
fn truncates_only_when_a_finding_is_left_out() {
    let limits = xml::Limits {
        nodes: 16,
        elements: 16,
        attributes: 16,
        depth: 16,
    };
    let document = xml::parse("<a/>", limits, Detail::Content).expect("XML");
    let locations = Locations::new(&document);
    let at = Location::default();
    let mut findings = Findings::new(&locations);
    for _ in 0..MAX_FINDINGS {
        findings.push("W", Severity::Warning, &[], &at, "A warning.");
    }
    // Exactly the limit: nothing left out, the checks go on.
    assert!(!findings.full());
    findings.push("W", Severity::Warning, &[], &at, "A warning.");
    // A warning left out, but no error yet: the checks still go on.
    assert!(!findings.full());
    findings.error("E", &[], &at, "An error.");
    assert!(findings.full());
    let (list, truncated) = findings.into_parts();
    assert!(truncated);
    assert_eq!(list.len(), MAX_FINDINGS);
    assert_eq!(list.last().map(|finding| finding.rule), Some("E"));

    let mut findings = Findings::new(&locations);
    for _ in 0..MAX_FINDINGS {
        findings.push("W", Severity::Warning, &[], &at, "A warning.");
    }
    let (list, truncated) = findings.into_parts();
    assert!(!truncated);
    assert_eq!(list.len(), MAX_FINDINGS);
}
