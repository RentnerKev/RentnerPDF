#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "asserts invariants of fixtures"
)]

mod model_budget;

use std::collections::BTreeSet;

use serde_json::{Value as Json, json};

use super::{Limits, Reading, Source, read};
use crate::xml::{self, Detail, Locations, Node};

const FACTUR_X: &[u8] = include_bytes!("../../../fixtures/zugferd/factur-x.xml");
const CII: &[u8] = include_bytes!("../../../fixtures/e-invoices/all-fields-credit-note.cii.xml");
const UBL: &[u8] = include_bytes!("../../../fixtures/e-invoices/all-fields-credit-note.ubl.xml");

fn reading(source: Source<'_>) -> Reading {
    read(source, &Limits::default())
}

fn json_of(reading: &Reading) -> Json {
    serde_json::from_str(&reading.to_json()).expect("valid JSON")
}

fn invoice_of(bytes: &[u8]) -> Json {
    let json = json_of(&reading(Source::Bytes(bytes)));
    assert_eq!(json["status"], "ready", "{json}");
    json["invoice"].clone()
}

fn is_value(node: &Json) -> bool {
    node.get("text").is_some_and(Json::is_string)
}

/// The paths of every value of the model.
fn value_paths(node: &Json, paths: &mut BTreeSet<String>) {
    match node {
        Json::Array(items) => items.iter().for_each(|item| value_paths(item, paths)),
        Json::Object(fields) => {
            if is_value(node) {
                paths.insert(node["path"].as_str().expect("path").to_owned());
            }
            fields.values().for_each(|child| value_paths(child, paths));
        }
        _ => {}
    }
}

/// The paths of the elements without element children and of the
/// attributes, without positions.
fn leaves(source: &str) -> Vec<(String, String)> {
    let document = xml::parse(
        source,
        xml::Limits {
            nodes: usize::MAX,
            elements: usize::MAX,
            attributes: usize::MAX,
            depth: 64,
        },
        Detail::Content,
    )
    .expect("well-formed fixture");
    let locations = Locations::new(&document);
    let mut leaves = Vec::new();
    for node in document.descendants().filter(Node::is_element) {
        let path = locations.path(node);
        for attribute in node.attributes() {
            assert!(attribute.namespace().is_none(), "{path}");
            leaves.push(format!("{path}/@{}", attribute.name()));
        }
        if !node.children().any(|child| child.is_element()) {
            leaves.push(path);
        }
    }
    leaves
        .into_iter()
        .map(|path| {
            let mut plain = String::new();
            let mut skipping = false;
            for character in path.chars() {
                match character {
                    '[' => skipping = true,
                    ']' => skipping = false,
                    character if !skipping => plain.push(character),
                    _ => {}
                }
            }
            (path, plain)
        })
        .collect()
}

/// The paths of leaves that no value of the model has, without positions.
fn unread(bytes: &[u8]) -> Vec<String> {
    let mut located = BTreeSet::new();
    value_paths(&invoice_of(bytes), &mut located);
    let source = std::str::from_utf8(bytes).expect("UTF-8 fixture");
    let mut unread: Vec<String> = Vec::new();
    for (path, plain) in leaves(source) {
        if !located.contains(&path) && !unread.contains(&plain) {
            unread.push(plain);
        }
    }
    unread
}

/// The fields of the model, as `Type.field`, that are absent or empty
/// wherever their type occurs: `Party.vat_id` for the VAT ID of any party.
fn absent_fields(reading: &Reading) -> BTreeSet<String> {
    let Reading::Ready(invoice) = reading else {
        panic!("a ready reading");
    };
    let mut types: Vec<&str> = Vec::new();
    let mut absent = BTreeSet::new();
    let mut defined = BTreeSet::new();
    let debug = format!("{invoice:#?}");
    for line in debug.lines().map(str::trim) {
        if let Some((name, value)) = line.split_once(": ") {
            let field = format!("{}.{name}", types.last().copied().unwrap_or_default());
            if matches!(value, "None," | "[],") {
                absent.insert(field);
            } else {
                defined.insert(field);
            }
        }
        if let Some(head) = line.strip_suffix(" {") {
            types.push(head.rsplit(' ').next().unwrap_or_default());
        } else if line.starts_with('}') {
            types.pop();
        }
    }
    absent.difference(&defined).cloned().collect()
}

/// The values of the model without what differs between the syntaxes.
fn comparable(node: &Json) -> Json {
    match node {
        Json::Array(items) => Json::Array(items.iter().map(comparable).collect()),
        Json::Object(fields) => Json::Object(
            fields
                .iter()
                .filter(|(key, _)| {
                    ![
                        "syntax",
                        "text",
                        "line",
                        "column",
                        "path",
                        "format",
                        "currency",
                        "subjectCode",
                    ]
                    .contains(&key.as_str())
                })
                .map(|(key, child)| (key.clone(), comparable(child)))
                .collect(),
        ),
        other => other.clone(),
    }
}

#[test]
fn values_have_their_text_and_location() {
    let invoice = invoice_of(FACTUR_X);
    assert_eq!(invoice["syntax"], "cii");
    assert_eq!(invoice["profile"], "EN 16931");
    assert_eq!(
        invoice["number"],
        json!({
            "value": "RE-2026-0042",
            "text": "RE-2026-0042",
            "line": 10,
            "column": 9,
            "path": "/rsm:CrossIndustryInvoice[1]/rsm:ExchangedDocument[1]/ram:ID[1]",
        })
    );
    assert_eq!(invoice["issueDate"]["value"], "2026-12-01");
    assert_eq!(invoice["issueDate"]["text"], "20261201");
    assert_eq!(invoice["issueDate"]["format"]["value"], "102");
    assert!(
        invoice["issueDate"]["format"]["path"]
            .as_str()
            .is_some_and(|path| path.ends_with("/udt:DateTimeString[1]/@format"))
    );
}

#[test]
fn credit_notes_with_every_field_have_every_value() {
    assert_eq!(absent_fields(&reading(Source::Bytes(CII))), BTreeSet::new());
    assert_eq!(
        absent_fields(&reading(Source::Bytes(UBL))),
        // UBL has neither subject codes of notes nor formats of dates.
        BTreeSet::from(["Date.format".to_owned(), "Note.subject_code".to_owned()])
    );
}

#[test]
fn credit_notes_with_every_field_read_every_element_and_attribute() {
    // Codes that choose the field of a value, and data that EN 16931 does not have.
    assert_eq!(
        unread(CII),
        [
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem/ram:SpecifiedLineTradeAgreement/ram:GrossPriceProductTradePrice/ram:AppliedTradeAllowanceCharge/ram:ChargeIndicator/udt:Indicator",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem/ram:SpecifiedLineTradeSettlement/ram:AdditionalReferencedDocument/ram:TypeCode",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTaxRepresentativeTradeParty/ram:SpecifiedTaxRegistration/ram:ID/@schemeID",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:AdditionalReferencedDocument/ram:TypeCode",
            "/rsm:CrossIndustryInvoice/rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SpecifiedProcuringProject/ram:Name",
        ]
    );
    assert_eq!(
        unread(UBL),
        [
            "/CreditNote/cac:AdditionalDocumentReference/cbc:DocumentTypeCode",
            "/CreditNote/cac:AccountingSupplierParty/cac:Party/cac:PartyIdentification/cbc:ID/@schemeID",
            "/CreditNote/cac:AccountingSupplierParty/cac:Party/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID",
            "/CreditNote/cac:AccountingCustomerParty/cac:Party/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID",
            "/CreditNote/cac:TaxRepresentativeParty/cac:PartyTaxScheme/cac:TaxScheme/cbc:ID",
            "/CreditNote/cac:PaymentMeans/cac:CardAccount/cbc:NetworkID",
            "/CreditNote/cac:CreditNoteLine/cac:DocumentReference/cbc:DocumentTypeCode",
            "/CreditNote/cac:CreditNoteLine/cac:Price/cac:AllowanceCharge/cbc:ChargeIndicator",
        ]
    );
}

#[test]
fn credit_notes_with_every_field_are_the_same_in_cii_and_ubl() {
    let cii = invoice_of(CII);
    let ubl = invoice_of(UBL);
    // BT-8 uses the code lists of each syntax: 29 and 35 for the date of the invoice.
    assert_eq!(cii["taxPointDateCode"]["value"], "29");
    assert_eq!(ubl["taxPointDateCode"]["value"], "35");
    let mut expected = comparable(&cii);
    expected["taxPointDateCode"] = comparable(&ubl["taxPointDateCode"]);
    assert_eq!(comparable(&ubl), expected);
}

#[test]
fn profiles_follow_the_specification_identifier() {
    let cases = [
        ("urn:cen.eu:en16931:2017", Some("EN 16931")),
        ("URN:CEN.EU:EN16931:2017", Some("EN 16931")),
        (
            "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0",
            Some("XRECHNUNG"),
        ),
        (
            "urn:cen.eu:en16931:2017#conformant#urn:factur-x.eu:1p0:extended",
            Some("EXTENDED"),
        ),
        ("urn:factur-x.eu:1p0:minimum", Some("MINIMUM")),
        ("urn:factur-x.eu:1p0:basicwl", Some("BASIC WL")),
        (
            "urn:cen.eu:en16931:2017#compliant#urn:factur-x.eu:1p0:basic",
            Some("BASIC"),
        ),
        (
            "urn:cen.eu:en16931:2017#conformant#urn:zugferd.de:2p0:extended",
            Some("EXTENDED"),
        ),
        (
            "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0#conformant#urn:xeinkauf.de:kosit:extension:xrechnung_3.0",
            Some("XRECHNUNG"),
        ),
        ("urn:example:other", None),
        // Only the identifiers of the specifications, not similar ones.
        ("urn:custom:basic", None),
        ("urn:custom:extended", None),
        ("urn:custom:not-xrechnung", None),
        ("urn:xeinkauf.de:kosit:xrechnung_not-a-version", None),
        ("urn:xeinkauf.de:kosit:xrechnung_3", None),
        ("urn:xeinkauf.de:kosit:xrechnung_3.", None),
        (
            "urn:xoev-de:kosit:standard:xrechnung_2.3.1",
            Some("XRECHNUNG"),
        ),
        ("urn:factur-x.eu:1p0:other", None),
        ("urn:factur-x.eu:1p0:basic#urn:custom:basic", None),
    ];
    for (id, profile) in cases {
        let xml = format!(
            concat!(
                r#"<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100" "#,
                r#"xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">"#,
                "<rsm:ExchangedDocumentContext><ram:GuidelineSpecifiedDocumentContextParameter>",
                "<ram:ID> {} </ram:ID></ram:GuidelineSpecifiedDocumentContextParameter>",
                "</rsm:ExchangedDocumentContext></rsm:CrossIndustryInvoice>"
            ),
            id
        );
        let json = json_of(&reading(Source::Text(&xml)));
        assert_eq!(
            json["invoice"].get("profile").and_then(Json::as_str),
            profile,
            "{id}"
        );
    }
}

#[test]
fn other_xml_is_unsupported() {
    for xml in [
        "<Invoice/>",
        r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2"/>"#,
        r#"<rsm:CrossIndustryDocument xmlns:rsm="urn:ferd:CrossIndustryDocument:invoice:1p0"/>"#,
    ] {
        assert_eq!(reading(Source::Text(xml)), Reading::Unsupported);
        assert_eq!(
            json_of(&reading(Source::Text(xml))),
            json!({ "status": "unsupported" })
        );
    }
}

#[test]
fn refused_xml_is_unreadable_with_its_reason() {
    let empty_ubl = r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>"#;
    let cases: [(Source<'_>, Limits, Json); 9] = [
        (
            Source::Text(""),
            Limits::default(),
            json!({"reason": "syntax", "message": "The document has no root element", "line": 1, "column": 1}),
        ),
        (
            Source::Text("\u{FEFF}<a>"),
            Limits::default(),
            json!({"reason": "syntax", "message": "The element a is not closed", "line": 1, "column": 4}),
        ),
        (
            Source::Text("<!DOCTYPE a><a/>"),
            Limits::default(),
            json!({"reason": "doctype", "message": "Document type declarations are not allowed", "line": 1, "column": 1}),
        ),
        (
            Source::Bytes(b"<?xml version=\"1.0\" encoding=\"x-unknown\"?><a/>"),
            Limits::default(),
            json!({"reason": "encoding", "message": "The encoding x-unknown is not supported", "encoding": "x-unknown"}),
        ),
        // Another label of UTF-16, without its byte order mark.
        (
            Source::Bytes(b"<?xml version=\"1.0\" encoding=\"unicode\"?><a/>"),
            Limits::default(),
            json!({"reason": "encoding", "message": "The XML declares unicode but has no byte order mark of it"}),
        ),
        // A multi-byte encoding of Chinese, Japanese or Korean: 請求 in Shift_JIS.
        (
            Source::Bytes(b"<?xml version=\"1.0\" encoding=\"Shift_JIS\"?><a>\x90\xbf\x8b\x81</a>"),
            Limits::default(),
            json!({"reason": "encoding", "message": "The encoding Shift_JIS is not supported", "encoding": "Shift_JIS"}),
        ),
        // Bytes invalid in a supported encoding name none.
        (
            Source::Bytes(b"<a>\xE4</a>"),
            Limits::default(),
            json!({"reason": "encoding", "message": "The XML is not valid utf-8"}),
        ),
        (
            Source::Text(empty_ubl),
            Limits {
                input_bytes: 10,
                ..Limits::default()
            },
            json!({"reason": "limit", "message": "The XML is larger than 10 bytes"}),
        ),
        (
            Source::Text("<a>\u{1}</a>"),
            Limits::default(),
            json!({"reason": "syntax", "message": "The character U+0001 is not allowed in XML", "line": 1, "column": 4}),
        ),
    ];
    for (source, limits, mut expected) in cases {
        expected["status"] = json!("unreadable");
        assert_eq!(json_of(&read(source, &limits)), expected);
    }
    // Text counts UTF-16 code units, its byte order mark included.
    let text = "\u{FEFF}<a>\u{1F600}</a>";
    let limits = |input_bytes| Limits {
        input_bytes,
        ..Limits::default()
    };
    assert!(matches!(
        read(Source::Text(text), &limits(10)),
        Reading::Unsupported
    ));
    assert!(matches!(
        read(Source::Text(text), &limits(9)),
        Reading::Unreadable(_)
    ));
}

#[test]
fn absent_values_are_null() {
    let xml = r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"/>"#;
    let json = json_of(&reading(Source::Text(xml)));
    let invoice = &json["invoice"];
    assert_eq!(invoice["syntax"], "ubl-invoice");
    assert_eq!(invoice.get("profile"), Some(&Json::Null));
    assert_eq!(invoice.get("number"), Some(&Json::Null));
    assert_eq!(
        invoice["payment"],
        json!({"means": [], "remittanceInformation": null, "directDebit": null})
    );
    assert_eq!(invoice["lines"], json!([]));
    assert_eq!(
        [&invoice["line"], &invoice["column"], &invoice["path"]],
        [&json!(1), &json!(1), &json!("/Invoice[1]")]
    );
}

#[test]
fn a_delivery_without_values_is_absent() {
    let cac = "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2";
    for (root, namespace) in [
        ("Invoice", super::query::UBL_INVOICE),
        ("CreditNote", super::query::UBL_CREDIT_NOTE),
    ] {
        let xml =
            format!(r#"<{root} xmlns="{namespace}" xmlns:cac="{cac}"><cac:Delivery/></{root}>"#);
        let json = json_of(&reading(Source::Text(&xml)));
        assert_eq!(json["invoice"].get("delivery"), Some(&Json::Null), "{root}");
    }
    let xml = r#"<rsm:CrossIndustryInvoice xmlns:rsm="urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100"
        xmlns:ram="urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100">
        <rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeDelivery/></rsm:SupplyChainTradeTransaction>
        </rsm:CrossIndustryInvoice>"#;
    let json = json_of(&reading(Source::Text(xml)));
    assert_eq!(json["invoice"].get("delivery"), Some(&Json::Null));
}

#[test]
fn the_ubl_tax_total_with_the_breakdown_is_the_vat_of_the_invoice() {
    let total = |currency: &str, amount: &str, breakdown: bool| {
        let subtotal = if breakdown {
            format!(
                r#"<cac:TaxSubtotal><cbc:TaxAmount currencyID="{currency}">{amount}</cbc:TaxAmount></cac:TaxSubtotal>"#
            )
        } else {
            String::new()
        };
        format!(
            r#"<cac:TaxTotal><cbc:TaxAmount currencyID="{currency}">{amount}</cbc:TaxAmount>{subtotal}</cac:TaxTotal>"#
        )
    };
    // The VAT of the invoice (BT-110), the one in the VAT accounting
    // currency (BT-111) and the number of VAT breakdowns (BG-23).
    let totals = |currency: &str, tax_currency: &str, totals: [String; 2]| {
        let xml = format!(
            r#"<Invoice xmlns="{}" xmlns:cac="urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2"
                xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
                <cbc:DocumentCurrencyCode>{currency}</cbc:DocumentCurrencyCode>
                <cbc:TaxCurrencyCode>{tax_currency}</cbc:TaxCurrencyCode>{}</Invoice>"#,
            super::query::UBL_INVOICE,
            totals.concat()
        );
        let Reading::Ready(invoice) = reading(Source::Text(&xml)) else {
            panic!("a UBL invoice");
        };
        let amount = |amount: Option<super::Amount>| amount.map(|amount| amount.value.value);
        (
            amount(invoice.totals.tax_total),
            amount(invoice.totals.tax_total_in_tax_currency),
            invoice.tax_breakdown.len(),
        )
    };
    let some = |amount: &str| Some(amount.to_owned());
    // With the VAT accounting currency, BR-53 asks for a second total,
    // here in the invoice currency too and before the breakdown.
    assert_eq!(
        totals(
            "EUR",
            "EUR",
            [total("EUR", "19.01", false), total("EUR", "19.00", true)]
        ),
        (some("19.00"), some("19.01"), 1)
    );
    // Two totals alike: the currency tells them apart.
    for breakdown in [false, true] {
        assert_eq!(
            totals(
                "EUR",
                "USD",
                [
                    total("USD", "20.00", breakdown),
                    total("EUR", "19.00", breakdown)
                ]
            ),
            (some("19.00"), some("20.00"), usize::from(breakdown)),
            "{breakdown}"
        );
    }
}

#[test]
fn json_escapes_text() {
    let xml = concat!(
        r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2" "#,
        r#"xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">"#,
        "<cbc:ID>\"q\" \\ &#9;&#x7F;\u{2028}&#x1F600;\r\n</cbc:ID></Invoice>"
    );
    let invoice = json_of(&reading(Source::Text(xml)));
    assert_eq!(
        invoice["invoice"]["number"]["text"],
        "\"q\" \\ \t\u{7F}\u{2028}\u{1F600}\n"
    );
}
