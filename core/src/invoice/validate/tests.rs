#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "asserts invariants of fixtures"
)]

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value as Json;

use super::decimal::{DIGITS, Decimal};
use super::finding::{Findings, MAX_FINDINGS};
use super::{Report, Severity, Unchecked, Validation, validate};
use crate::invoice::model::{Amount, Location};
use crate::invoice::{Limits, Reading, Source, read};
use crate::xml::{self, Detail, Locations, Node};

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
    assert!(parse("-1").cmp(&parse("-0.99")).is_lt());
    assert!(parse("-0.00").cmp(&parse("0")).is_eq());
    assert!(!parse("-0.00").is_negative());
    assert_eq!(parse("-2.51").round(0), parse("-3"));
    assert_eq!(parse("9.995").round(2).padded(2).to_string(), "10.00");
    assert_eq!(parse("0.05").to_string(), "0.05");
    assert_eq!(parse("5").padded(2).to_string(), "5.00");
}

#[test]
fn counts_decimals_on_the_text_as_written() {
    // As the Schematron's string-length(substring-after(., '.')): trailing
    // white space counts, leading white space does not.
    assert_eq!(Decimal::fraction_digits("100.00"), 2);
    assert_eq!(Decimal::fraction_digits("100.00 "), 3);
    assert_eq!(Decimal::fraction_digits("100.00\n"), 3);
    assert_eq!(Decimal::fraction_digits(" \n100.00"), 2);
    assert_eq!(Decimal::fraction_digits("100 "), 0);
}

#[test]
fn computes_with_many_digits() {
    fn parse(text: &str) -> Decimal {
        Decimal::parse(text).expect(text)
    }
    let huge = format!("1{}.00", "0".repeat(40));
    let sum = parse(&huge).checked_add(parse("100.00")).expect("a sum");
    assert_eq!(sum.to_string(), format!("1{}100", "0".repeat(37)));
    assert!(sum != parse(&huge));
    assert!(sum > parse("100.00"));
    assert_eq!(
        sum.checked_sub(parse(&huge)).expect("a difference"),
        parse("100")
    );
    let negative = format!("-{huge}");
    assert!(parse(&negative) < parse("-1"));
    assert!(parse(&negative) < parse(&huge));
    assert!(!parse("1234567890123456789012345678901234567").is_negative());
    // The digits besides leading and trailing zeros count.
    let longest = "9".repeat(DIGITS);
    assert!(Decimal::parse(&format!("00{longest}.000")).is_some());
    assert!(Decimal::parse(&format!("{longest}1")).is_none());
    assert!(Decimal::parse(&format!("0.{longest}1")).is_none());
    // A result that does not fit is None.
    let max = parse(&longest);
    assert!(max.checked_add(parse("1")).is_none());
    assert!(max.checked_sub(parse("-1")).is_none());
    assert_eq!(
        max.checked_sub(parse("1"))
            .expect("a difference")
            .to_string(),
        format!("{}8", "9".repeat(DIGITS - 1))
    );
    // Values of very different magnitudes compare without fitting.
    let tiny = parse(&format!("0.{}1", "0".repeat(DIGITS - 2)));
    assert!(max > tiny);
    assert!(tiny < max);
    assert!(max.checked_add(tiny).is_none());
}

#[test]
fn multiplies_exactly() {
    fn parse(text: &str) -> Decimal {
        Decimal::parse(text).expect(text)
    }
    fn product(left: &str, right: &str) -> Decimal {
        parse(left).checked_mul(parse(right)).expect("a product")
    }
    let quantity = "9.1234567890123456789";
    assert_eq!(
        product(quantity, quantity).to_string(),
        "83.23746378097546105695019051998750190521"
    );
    assert_eq!(
        product("-9.1234567890123456789", quantity).to_string(),
        "-83.23746378097546105695019051998750190521"
    );
    assert_eq!(
        product("-9.1234567890123456789", quantity).round(30),
        parse("-83.237463780975461056950190519988")
    );
    // Exactly a half at the 30th decimal: towards positive infinity.
    let half = product("1800.0000000000000005", "10000.000000000000001");
    assert_eq!(half.to_string(), "18000000.0000000000068000000000000000005");
    assert_eq!(
        half.round(30).to_string(),
        "18000000.000000000006800000000000000001"
    );
    let negative = product("-1800.0000000000000005", "10000.000000000000001");
    assert_eq!(negative.round(30), parse("-18000000.0000000000068"));
    assert!(!product("0.5", "-0").is_negative());
    let digits = "9".repeat(DIGITS / 2);
    assert_eq!(
        product(&digits, &digits).to_string(),
        format!(
            "{}8{}1",
            "9".repeat(DIGITS / 2 - 1),
            "0".repeat(DIGITS / 2 - 1)
        )
    );
    // Too large for the digits of a decimal.
    let digits = "9".repeat(DIGITS / 2 + 1);
    assert!(parse(&digits).checked_mul(parse(&digits)).is_none());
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
fn an_error_after_many_warnings_keeps_its_path() {
    // 20,000 dates with a time zone in an extension, whose content the
    // structure check leaves alone: BR-TMP-6 warnings whose paths take more
    // than the budget of the paths. An empty element after them breaks
    // PEPPOL-EN16931-R008; its path is longer than those of the dates, so it
    // would not fit into what they leave of the budget.
    let xml = fs::read_to_string(corpus().join("credit-note.xrechnung.ubl.xml")).expect("fixture");
    let dates = "<cbc:IssueDate>2026-12-01Z</cbc:IssueDate>".repeat(20_000);
    let empty = "AnEmptyElementWhoseNameMakesItsPathLongerThanThoseOfTheDates";
    let extension = format!(
        r#"<ext:UBLExtensions xmlns:ext="urn:oasis:names:specification:ubl:schema:xsd:CommonExtensionComponents-2"><ext:UBLExtension><ext:ExtensionContent><Dates>{dates}<{empty}/></Dates></ext:ExtensionContent></ext:UBLExtension></ext:UBLExtensions><cbc:CustomizationID>"#
    );
    let xml = xml.replacen("<cbc:CustomizationID>", &extension, 1);
    let Validation::Checked(report) = validate(Source::Text(&xml), &Limits::default()) else {
        panic!("not checked");
    };
    assert!(report.truncated);
    assert!(!report.is_valid());
    let last = report.findings.last().expect("findings");
    assert_eq!(last.rule, "PEPPOL-EN16931-R008");
    assert!(last.location.path.ends_with(&format!("/{empty}[1]")));
    for finding in &report.findings {
        assert!(
            finding.location.path.starts_with('/'),
            "{} at {:?}",
            finding.rule,
            finding.location
        );
    }
}

#[test]
fn computes_the_location_only_of_a_kept_finding() {
    let limits = xml::Limits {
        nodes: 16,
        elements: 16,
        attributes: 16,
        depth: 16,
    };
    let document = xml::parse("<a><b/></a>", limits, Detail::Content).expect("XML");
    let locations = Locations::new(&document);
    let root = document.root_element().expect("a root element");
    let element = root.children().next().expect("an element");
    let mut findings = Findings::new(&locations, root);
    // Warnings far beyond the list: their paths would take 2 MiB.
    for _ in 0..(2 << 20) / "/a[1]/b[1]".len() {
        findings.push_at("W", Severity::Warning, &[], element, None, "A warning.");
    }
    assert!(!findings.keeps(Severity::Warning));
    assert!(findings.keeps(Severity::Error));
    findings.push_at("E", Severity::Error, &[], element, Some("id"), "An error.");
    assert!(!findings.keeps(Severity::Error));
    let (list, truncated) = findings.into_parts();
    assert!(truncated);
    let last = list.last().expect("findings");
    assert_eq!(last.rule, "E");
    assert_eq!(last.location.path, "/a[1]/b[1]/@id");
}

#[test]
fn findings_have_the_whole_path_of_their_position() {
    let mut attributes = 0;
    let limits = xml::Limits {
        nodes: 100_000,
        elements: 100_000,
        attributes: 100_000,
        depth: 64,
    };
    for case in cases() {
        // The declaration gone, the root element starts the XML.
        let root = case.xml.find("<rsm:").or_else(|| case.xml.find("<Inv"));
        for xml in [&case.xml, &case.xml[root.unwrap_or(0)..]] {
            let Validation::Checked(report) = validate(Source::Text(xml), &Limits::default())
            else {
                continue;
            };
            let document = xml::parse(xml, limits, Detail::Content).expect("XML");
            let locations = Locations::new(&document);
            let paths: HashMap<_, _> = document
                .descendants()
                .filter(Node::is_element)
                .map(|node| (locations.line_column(node), locations.path(node)))
                .collect();
            for finding in &report.findings {
                let Location { line, column, path } = &finding.location;
                let element = &paths[&(*line, *column)];
                let rest = path.strip_prefix(element.as_str());
                assert!(
                    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with("/@")),
                    "{}: {} at {path} instead of {element}",
                    case.name,
                    finding.rule
                );
                attributes += usize::from(path.contains("/@"));
            }
        }
    }
    assert!(attributes > 0, "findings at attributes");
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
    let root = document.root_element().expect("a root element");
    let locations = Locations::new(&document);
    let at = Location::default();
    let mut findings = Findings::new(&locations, root);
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

    let mut findings = Findings::new(&locations, root);
    for _ in 0..MAX_FINDINGS {
        findings.push("W", Severity::Warning, &[], &at, "A warning.");
    }
    let (list, truncated) = findings.into_parts();
    assert!(!truncated);
    assert_eq!(list.len(), MAX_FINDINGS);
}

#[test]
fn messages_say_what_a_number_lacks() {
    let xml =
        fs::read_to_string(corpus().join("multiple-vat-rates.xrechnung.ubl.xml")).expect("fixture");
    let message = |from: &str, to: &str, rule: &str| {
        let xml = xml.replacen(from, to, 1);
        let Validation::Checked(report) = validate(Source::Text(&xml), &Limits::default()) else {
            panic!("not checked");
        };
        report
            .findings
            .iter()
            .find(|finding| finding.rule == rule)
            .map(|finding| finding.message.clone())
            .unwrap_or_else(|| panic!("no {rule}"))
    };
    let price = r#"<cbc:PriceAmount currencyID="EUR">117</cbc:PriceAmount>"#;
    let text = message(
        price,
        r#"<cbc:PriceAmount currencyID="EUR">a</cbc:PriceAmount>"#,
        "XSD-VALUE",
    );
    assert!(text.contains("is not a decimal number: \"a\""), "{text}");
    let long = format!(
        r#"<cbc:PriceAmount currencyID="EUR">{}</cbc:PriceAmount>"#,
        "9".repeat(101)
    );
    let text = message(price, &long, "XSD-VALUE");
    assert!(
        text.contains("is not a decimal number of up to 100 digits"),
        "{text}"
    );

    // 19 % of an amount of 99 digits has 101 digits.
    let basis = format!(
        r#"<cbc:TaxableAmount currencyID="EUR">{}</cbc:TaxableAmount>"#,
        "9".repeat(99)
    );
    let taxable = r#"<cbc:TaxableAmount currencyID="EUR">103.13</cbc:TaxableAmount>"#;
    let text = message(taxable, &basis, "BR-S-09");
    assert!(text.ends_with("rounds to unknown."), "{text}");
}

/// The XML of a case of the corpus.
fn case(name: &str) -> String {
    let case = cases().into_iter().find(|case| case.name == name);
    case.expect(name).xml
}

fn report(xml: &str) -> Box<Report> {
    let Validation::Checked(report) = validate(Source::Text(xml), &Limits::default()) else {
        panic!("not checked");
    };
    report
}

fn rules_of(report: &Report) -> BTreeSet<&str> {
    report.findings.iter().map(|finding| finding.rule).collect()
}

#[test]
fn names_elements_of_newer_cii_versions_instead_of_rejecting_them() {
    let xml = case("cen-newer-cii-extended");
    let extended = report(&xml);
    assert_eq!(extended.findings, []);
    let unchecked = extended.unchecked[0];
    assert_eq!(unchecked.code(), "newer-elements");
    assert_eq!(
        unchecked.message(),
        "These elements of newer CII versions than D16B were not checked: \
         ram:IndustryAssignedID in SpecifiedTradeProduct, \
         ram:ModelID in SpecifiedTradeProduct, \
         ram:BatchID in SpecifiedTradeProduct, \
         ram:ModelName in SpecifiedTradeProduct, \
         ram:EffectiveNetProductTradePrice in SpecifiedLineTradeAgreement, \
         ram:InvoiceSpecifiedReferencedDocument in SpecifiedAdvancePayment."
    );

    // BASIC has the same schema version, but none of the new elements.
    let basic = report(&case("cen-newer-cii-basic"));
    assert_eq!(basic.findings, []);
    assert!(
        !basic
            .unchecked
            .iter()
            .any(|part| matches!(part, Unchecked::NewerElements(_)))
    );

    // EN 16931 keeps the schema of the KoSIT configuration.
    let plain = report(&xml.replace("#conformant#urn:factur-x.eu:1p0:extended", ""));
    assert_eq!(
        rules_of(&plain),
        BTreeSet::from(["XSD-MISSING", "XSD-TOO-MANY", "XSD-UNEXPECTED"])
    );
}

#[test]
fn still_rejects_unknown_elements_of_extended() {
    let xml = case("cen-newer-cii-extended");
    // A typing error, a new element in the wrong group and a repeated
    // element that no version repeats.
    for (find, replace, rule) in [
        (
            "<ram:ModelID>M-1</ram:ModelID>",
            "<ram:ModelIDs>M-1</ram:ModelIDs>",
            "XSD-UNEXPECTED",
        ),
        (
            "<ram:LineID>1</ram:LineID>",
            "<ram:LineID>1</ram:LineID><ram:ModelID>M-1</ram:ModelID>",
            "XSD-UNEXPECTED",
        ),
        (
            "<ram:ModelName>Model</ram:ModelName>",
            "<ram:BrandName>A</ram:BrandName><ram:BrandName>B</ram:BrandName>",
            "XSD-TOO-MANY",
        ),
    ] {
        let xml = xml.replacen(find, replace, 1);
        assert_eq!(rules_of(&report(&xml)), BTreeSet::from([rule]), "{replace}");
    }
}

#[test]
fn checks_the_price_of_the_item_among_several() {
    let xml = case("cen-newer-cii-extended");
    let price = "<ram:NetPriceProductTradePrice><ram:ChargeAmount>82.5</ram:ChargeAmount>";
    let Reading::Ready(invoice) = read(Source::Text(&xml), &Limits::default()) else {
        panic!("an invoice");
    };
    let read = &invoice.lines[0].price;
    let value = |amount: &Option<Amount>| amount.as_ref().map(|amount| amount.value.value.clone());
    assert_eq!(value(&read.net_price).as_deref(), Some("82.5"));
    assert_eq!(value(&read.gross_price).as_deref(), Some("85"));
    assert_eq!(value(&read.discount).as_deref(), Some("2.5"));
    // The other prices do not stand in for a missing amount.
    let without = xml.replacen(price, "<ram:NetPriceProductTradePrice>", 1);
    let rules = report(&without);
    assert!(rules_of(&rules).contains("CII-SR-439"), "{rules:?}");
    let twice = xml.replacen(
        price,
        &format!("{price}<ram:ChargeAmount>82.5</ram:ChargeAmount>"),
        1,
    );
    assert!(rules_of(&report(&twice)).contains("CII-SR-441"));
    // Nor do they hide a negative price.
    let negative = xml
        .replacen(price, &price.replace("82.5", "-82.5"), 1)
        .replacen(">85</ram:ChargeAmount>", ">-85</ram:ChargeAmount>", 1);
    let rules = report(&negative);
    for rule in ["BR-27", "BR-28"] {
        assert!(rules_of(&rules).contains(rule), "{rule}");
    }
}

#[test]
fn picks_the_release_by_the_specification() {
    // The address scheme 0219 is withdrawn in 1.3.17 and valid in 1.3.16.
    let plain = "urn:cen.eu:en16931:2017";
    for name in ["document-allowance", "credit-note"] {
        for syntax in ["cii", "ubl"] {
            let xml = fs::read_to_string(corpus().join(format!("{name}.en16931.{syntax}.xml")))
                .expect("fixture")
                .replace(r#"schemeID="EM">buyer"#, r#"schemeID="0219">buyer"#);
            assert_eq!(xml.matches(plain).count(), 1);
            for (id, withdrawn) in [
                (plain, true),
                ("URN:CEN.EU:EN16931:2017", true),
                ("", true),
                ("urn:example:unknown", true),
                (
                    "urn:cen.eu:en16931:2017#compliant#urn:fdc:peppol.eu:2017:poacc:billing:3.0",
                    true,
                ),
                (
                    "urn:cen.eu:en16931:2017#conformant#urn:factur-x.eu:1p0:extended",
                    true,
                ),
                (
                    "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0",
                    false,
                ),
                (
                    "urn:cen.eu:en16931:2017#compliant#urn:xoev-de:kosit:standard:xrechnung_2.3",
                    false,
                ),
                (
                    "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0#conformant#urn:xeinkauf.de:kosit:extension:xrechnung_3.0",
                    false,
                ),
            ] {
                let report = report(&xml.replace(plain, id));
                assert_eq!(
                    rules_of(&report).contains("BR-CL-25"),
                    withdrawn,
                    "{name} {syntax} {id:?}"
                );
            }
        }
    }
}

#[test]
fn allows_one_legal_entity_of_seller_and_buyer() {
    // The official artefacts stop with an error here, so the corpus covers
    // only the payee and the tax representative.
    let entity = "<cac:PartyLegalEntity><cbc:CompanyID>1</cbc:CompanyID></cac:PartyLegalEntity>";
    for (profile, expected) in [("en16931", true), ("xrechnung", false)] {
        let file = format!("document-allowance.{profile}.ubl.xml");
        let xml = fs::read_to_string(corpus().join(file)).expect("fixture");
        for name in ["Example Seller", "Example Buyer"] {
            let own = format!(
                "<cac:PartyLegalEntity><cbc:RegistrationName>{name}</cbc:RegistrationName></cac:PartyLegalEntity>"
            );
            assert_eq!(xml.matches(&own).count(), 1, "{name}");
            let report = report(&xml.replace(&own, &format!("{own}{entity}")));
            assert_eq!(rules_of(&report).contains("UBL-SR-57"), expected, "{name}");
        }
    }
}
