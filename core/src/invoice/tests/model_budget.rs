//! The budget of the model: its paths and its repeated parts take at most
//! sixteen bytes per byte of the XML. Empty elements such as
//! `<cac:InvoiceLine/>` would take far more; they are refused before the
//! parts are read, the same way on every target, and large invoices still
//! read. Each part is allocated once at the size that it counts, and the
//! budget follows the size of the input, not of the decoded text.

use std::mem::size_of;

use serde_json::json;

use super::super::model::{
    AllowanceCharge, Classification, Identifier, Invoice, ItemAttribute, Line, Note, PaymentMeans,
    PrecedingInvoice, SupportingDocument, Syntax, TaxSubtotal,
};
use super::super::query::{CII, Paths, Reader, Repeated, UBL_CREDIT_NOTE, UBL_INVOICE};
use super::super::{Limits, Reading, Reason, Source, Validation, cii, read, ubl, validate};
use super::json_of;
use crate::xml::{self, Detail};

const CAC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2";
const CBC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2";
const RAM: &str =
    "urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100";
const UDT: &str = "urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100";

/// A document of `syntax` with `count` copies of `element` in place of the
/// `{}` of `around`, which is the content of the root element.
fn document(syntax: Syntax, around: &str, element: &str, count: usize) -> String {
    let content = around.replace("{}", &element.repeat(count));
    let (root, namespace) = match syntax {
        Syntax::Cii => {
            return format!(
                r#"<rsm:CrossIndustryInvoice xmlns:rsm="{CII}" xmlns:ram="{RAM}">{content}</rsm:CrossIndustryInvoice>"#
            );
        }
        Syntax::UblInvoice => ("Invoice", UBL_INVOICE),
        Syntax::UblCreditNote => ("CreditNote", UBL_CREDIT_NOTE),
    };
    format!(r#"<{root} xmlns="{namespace}" xmlns:cac="{CAC}" xmlns:cbc="{CBC}">{content}</{root}>"#)
}

/// Where each repeated part of the model is in the XML, and its size.
const PARTS: [(Syntax, &str, &str, usize); 23] = [
    (Syntax::UblInvoice, "{}", "<cac:InvoiceLine/>", Line::BYTES),
    (
        Syntax::UblCreditNote,
        "{}",
        "<cac:CreditNoteLine/>",
        Line::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "{}",
        "<cac:AllowanceCharge/>",
        AllowanceCharge::BYTES,
    ),
    (
        Syntax::UblCreditNote,
        "<cac:CreditNoteLine>{}</cac:CreditNoteLine>",
        "<cac:AllowanceCharge/>",
        AllowanceCharge::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "<cac:TaxTotal>{}</cac:TaxTotal>",
        "<cac:TaxSubtotal/>",
        TaxSubtotal::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "{}",
        "<cac:PaymentMeans/>",
        PaymentMeans::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "{}",
        "<cac:AdditionalDocumentReference/>",
        SupportingDocument::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "{}",
        "<cac:BillingReference/>",
        PrecedingInvoice::BYTES,
    ),
    (Syntax::UblInvoice, "{}", "<cbc:Note/>", Note::BYTES),
    (
        Syntax::UblInvoice,
        "<cac:AccountingSupplierParty><cac:Party><cac:PartyIdentification>{}</cac:PartyIdentification></cac:Party></cac:AccountingSupplierParty>",
        "<cbc:ID/>",
        Identifier::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "<cac:InvoiceLine><cac:Item>{}</cac:Item></cac:InvoiceLine>",
        "<cac:CommodityClassification><cbc:ItemClassificationCode/></cac:CommodityClassification>",
        Classification::BYTES,
    ),
    (
        Syntax::UblInvoice,
        "<cac:InvoiceLine><cac:Item>{}</cac:Item></cac:InvoiceLine>",
        "<cac:AdditionalItemProperty/>",
        ItemAttribute::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction>{}</rsm:SupplyChainTradeTransaction>",
        "<ram:IncludedSupplyChainTradeLineItem/>",
        Line::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeSettlement>{}</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction>",
        "<ram:SpecifiedTradeAllowanceCharge/>",
        AllowanceCharge::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:IncludedSupplyChainTradeLineItem><ram:SpecifiedLineTradeSettlement>{}</ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem></rsm:SupplyChainTradeTransaction>",
        "<ram:SpecifiedTradeAllowanceCharge/>",
        AllowanceCharge::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeSettlement>{}</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction>",
        "<ram:ApplicableTradeTax/>",
        TaxSubtotal::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeSettlement>{}</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction>",
        "<ram:SpecifiedTradeSettlementPaymentMeans/>",
        PaymentMeans::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeAgreement>{}</ram:ApplicableHeaderTradeAgreement></rsm:SupplyChainTradeTransaction>",
        "<ram:AdditionalReferencedDocument><ram:TypeCode>916</ram:TypeCode></ram:AdditionalReferencedDocument>",
        SupportingDocument::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeSettlement>{}</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction>",
        "<ram:InvoiceReferencedDocument/>",
        PrecedingInvoice::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:ExchangedDocument>{}</rsm:ExchangedDocument>",
        "<ram:IncludedNote/>",
        Note::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:ApplicableHeaderTradeAgreement><ram:SellerTradeParty>{}</ram:SellerTradeParty></ram:ApplicableHeaderTradeAgreement></rsm:SupplyChainTradeTransaction>",
        "<ram:ID/><ram:GlobalID/>",
        2 * Identifier::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:IncludedSupplyChainTradeLineItem><ram:SpecifiedTradeProduct>{}</ram:SpecifiedTradeProduct></ram:IncludedSupplyChainTradeLineItem></rsm:SupplyChainTradeTransaction>",
        "<ram:DesignatedProductClassification><ram:ClassCode/></ram:DesignatedProductClassification>",
        Classification::BYTES,
    ),
    (
        Syntax::Cii,
        "<rsm:SupplyChainTradeTransaction><ram:IncludedSupplyChainTradeLineItem><ram:SpecifiedTradeProduct>{}</ram:SpecifiedTradeProduct></ram:IncludedSupplyChainTradeLineItem></rsm:SupplyChainTradeTransaction>",
        "<ram:ApplicableProductCharacteristic/>",
        ItemAttribute::BYTES,
    ),
];

/// The smallest budget in which the reader reads the whole model.
fn needed_budget(xml: &str, syntax: Syntax) -> usize {
    let limits = xml::Limits {
        nodes: usize::MAX,
        elements: usize::MAX,
        attributes: usize::MAX,
        depth: 64,
    };
    let document = xml::parse(xml, limits, Detail::Content).expect("well-formed XML");
    let root = document.root_element().expect("a root element");
    let fits = |budget| {
        let reader = Reader::new(&document, budget, Paths::Full);
        let _invoice = match syntax {
            Syntax::Cii => cii::read(&reader, root),
            Syntax::UblInvoice | Syntax::UblCreditNote => ubl::read(&reader, root, syntax),
        };
        !reader.exhausted()
    };
    let (mut low, mut high) = (0, 1 << 30);
    while low < high {
        let middle = low + (high - low) / 2;
        if fits(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    low
}

#[test]
fn repeated_parts_count_with_their_size_on_64_bit_targets() {
    // On 32-bit targets such as WebAssembly the parts are smaller; they
    // count the same, so that both refuse the same documents.
    if cfg!(target_pointer_width = "64") {
        assert_eq!(Line::BYTES, size_of::<Line>());
        assert_eq!(AllowanceCharge::BYTES, size_of::<AllowanceCharge>());
        assert_eq!(TaxSubtotal::BYTES, size_of::<TaxSubtotal>());
        assert_eq!(PaymentMeans::BYTES, size_of::<PaymentMeans>());
        assert_eq!(SupportingDocument::BYTES, size_of::<SupportingDocument>());
        assert_eq!(PrecedingInvoice::BYTES, size_of::<PrecedingInvoice>());
        assert_eq!(Classification::BYTES, size_of::<Classification>());
        assert_eq!(Note::BYTES, size_of::<Note>());
        assert_eq!(ItemAttribute::BYTES, size_of::<ItemAttribute>());
        assert_eq!(Identifier::BYTES, size_of::<Identifier>());
    }
}

#[test]
fn every_repeated_part_counts_against_the_budget() {
    for (syntax, around, element, bytes) in PARTS {
        let one = needed_budget(&document(syntax, around, element, 1), syntax);
        let two = needed_budget(&document(syntax, around, element, 2), syntax);
        // The second element adds its part and the paths of its values.
        assert!(two - one >= bytes, "{element} in {around}: {one} and {two}");
    }
}

#[test]
fn empty_parts_beyond_the_budget_are_refused() {
    // A part has a field for each of its values: an empty line of 18 bytes
    // takes 2,944. Parts that fit their empty elements, such as item
    // attributes, still count, but cannot exceed the budget alone.
    for (syntax, around, element, _) in PARTS
        .into_iter()
        .filter(|(_, _, element, bytes)| *bytes > 16 * element.len())
    {
        let xml = document(syntax, around, element, 10_000);
        let message = format!(
            "The model of the invoice is larger than {} bytes",
            16 * xml.len()
        );
        let Reading::Unreadable(unreadable) = read(Source::Text(&xml), &Limits::default()) else {
            panic!("{element} in {around}: a reading beyond the budget");
        };
        assert_eq!(
            (unreadable.reason, unreadable.position),
            (Reason::Limit, None),
            "{element} in {around}"
        );
        assert_eq!(unreadable.message, message, "{element} in {around}");
        let Validation::Unreadable(unreadable) = validate(Source::Text(&xml), &Limits::default())
        else {
            panic!("{element} in {around}: a validation beyond the budget");
        };
        assert_eq!(unreadable.message, message, "{element} in {around}");
    }
    let xml = document(Syntax::UblInvoice, "{}", "<cac:InvoiceLine/>", 10_000);
    assert_eq!(
        json_of(&read(Source::Bytes(xml.as_bytes()), &Limits::default())),
        json!({
            "status": "unreadable",
            "reason": "limit",
            "message": format!("The model of the invoice is larger than {} bytes", 16 * xml.len()),
        })
    );
}

#[test]
fn long_paths_beyond_the_budget_are_refused() {
    let notes = "<cbc:Note>x</cbc:Note>".repeat(100);
    // Each note repeats the long name of the root in its two paths.
    let prefix = "p".repeat(4096);
    let xml = format!(
        r#"<{prefix}:Invoice xmlns:{prefix}="{UBL_INVOICE}" xmlns:cbc="{CBC}">{notes}</{prefix}:Invoice>"#
    );
    let Reading::Unreadable(unreadable) = read(Source::Text(&xml), &Limits::default()) else {
        panic!("a reading beyond the budget");
    };
    assert_eq!(unreadable.reason, Reason::Limit);
    let xml = document(Syntax::UblInvoice, "{}", "<cbc:Note>x</cbc:Note>", 100);
    let Reading::Ready(invoice) = read(Source::Text(&xml), &Limits::default()) else {
        panic!("a reading within the budget");
    };
    assert_eq!(invoice.notes.len(), 100);
}

/// The XML with its lines replaced by `count` copies of the first.
fn with_lines(xml: &str, name: &str, count: usize) -> String {
    let start = xml.find(&format!("<{name}>")).expect("a line");
    let end_tag = format!("</{name}>");
    let first_end = start + xml[start..].find(&end_tag).expect("an end tag") + end_tag.len();
    let last_end = xml.rfind(&end_tag).expect("an end tag") + end_tag.len();
    let line = &xml[start..first_end];
    format!(
        "{}{}{}",
        &xml[..start],
        line.repeat(count),
        &xml[last_end..]
    )
}

#[test]
fn large_invoices_read() {
    let cases = [
        // Lines with the values that EN 16931 requires, without white space:
        // the most compact invoices take about eight bytes per byte.
        (
            include_str!(
                "../../../../fixtures/e-invoices/validation/multiple-vat-rates.en16931.ubl.xml"
            ),
            "cac:InvoiceLine",
            10_000,
        ),
        (
            include_str!(
                "../../../../fixtures/e-invoices/validation/multiple-vat-rates.en16931.cii.xml"
            ),
            "ram:IncludedSupplyChainTradeLineItem",
            10_000,
        ),
        // Lines with every field.
        (
            include_str!("../../../../fixtures/e-invoices/all-fields-credit-note.ubl.xml"),
            "cac:CreditNoteLine",
            1_000,
        ),
        (
            include_str!("../../../../fixtures/e-invoices/all-fields-credit-note.cii.xml"),
            "ram:IncludedSupplyChainTradeLineItem",
            1_000,
        ),
    ];
    for (xml, name, count) in cases {
        let xml = with_lines(xml, name, count);
        let Reading::Ready(invoice) = read(Source::Text(&xml), &Limits::default()) else {
            panic!("{name}: a large invoice");
        };
        assert_eq!(invoice.lines.len(), count, "{name}");
    }
}

/// The name, length and capacity of each repeated part of the model.
fn repeated_parts(invoice: &Invoice) -> Vec<(&'static str, usize, usize)> {
    fn part<T>(name: &'static str, parts: &Vec<T>) -> (&'static str, usize, usize) {
        (name, parts.len(), parts.capacity())
    }
    let mut parts = vec![
        part("lines", &invoice.lines),
        part("notes", &invoice.notes),
        part("preceding invoices", &invoice.preceding_invoices),
        part("payment means", &invoice.payment.means),
        part("allowances", &invoice.allowances),
        part("charges", &invoice.charges),
        part("tax breakdown", &invoice.tax_breakdown),
        part("supporting documents", &invoice.supporting_documents),
    ];
    let parties = [
        &invoice.seller,
        &invoice.buyer,
        &invoice.payee,
        &invoice.tax_representative,
    ];
    for party in parties.into_iter().flatten() {
        parts.push(part("party ids", &party.ids));
    }
    for line in &invoice.lines {
        parts.push(part("line allowances", &line.allowances));
        parts.push(part("line charges", &line.charges));
        if let Some(item) = &line.item {
            parts.push(part("classifications", &item.classifications));
            parts.push(part("item attributes", &item.attributes));
        }
    }
    parts
}

/// Allowances and charges in turns: five of each, as xs:boolean writes
/// their indicators, in an element that `indicator` wraps around the value.
fn allowances_and_charges(element: &str, indicator: &str) -> String {
    [
        "false", "true", "0", "1", "false", "true", "false", "1", "0", "true",
    ]
    .map(|value| format!("<{element}>{}</{element}>", indicator.replace("{}", value)))
    .concat()
}

/// An invoice of `syntax` with five of each repeated part, among elements
/// that the reader leaves out, such as the SEPA creditor identifier.
fn five_of_each(syntax: Syntax) -> String {
    let five = |element: &str| element.repeat(5);
    if syntax == Syntax::Cii {
        let line = format!(
            "<ram:IncludedSupplyChainTradeLineItem><ram:SpecifiedTradeProduct>{}{}{}</ram:SpecifiedTradeProduct><ram:SpecifiedLineTradeSettlement>{}</ram:SpecifiedLineTradeSettlement></ram:IncludedSupplyChainTradeLineItem>",
            five(
                "<ram:DesignatedProductClassification><ram:ClassCode>1</ram:ClassCode></ram:DesignatedProductClassification>"
            ),
            "<ram:DesignatedProductClassification/>".repeat(2),
            five("<ram:ApplicableProductCharacteristic/>"),
            allowances_and_charges(
                "ram:SpecifiedTradeAllowanceCharge",
                "<ram:ChargeIndicator><udt:Indicator>{}</udt:Indicator></ram:ChargeIndicator>",
            ),
        );
        let content = format!(
            r#"<rsm:ExchangedDocument>{}</rsm:ExchangedDocument><rsm:SupplyChainTradeTransaction xmlns:udt="{UDT}">{}<ram:ApplicableHeaderTradeAgreement><ram:SellerTradeParty>{}{}</ram:SellerTradeParty>{}{}</ram:ApplicableHeaderTradeAgreement><ram:ApplicableHeaderTradeSettlement>{}{}{}{}</ram:ApplicableHeaderTradeSettlement></rsm:SupplyChainTradeTransaction>"#,
            five("<ram:IncludedNote/>"),
            five(&line),
            "<ram:ID>1</ram:ID>".repeat(3),
            "<ram:GlobalID>1</ram:GlobalID>".repeat(2),
            five(
                "<ram:AdditionalReferencedDocument><ram:TypeCode>916</ram:TypeCode></ram:AdditionalReferencedDocument>"
            ),
            "<ram:AdditionalReferencedDocument><ram:TypeCode>50</ram:TypeCode></ram:AdditionalReferencedDocument><ram:AdditionalReferencedDocument><ram:TypeCode>130</ram:TypeCode></ram:AdditionalReferencedDocument>",
            five("<ram:SpecifiedTradeSettlementPaymentMeans/>"),
            five("<ram:ApplicableTradeTax/>"),
            allowances_and_charges(
                "ram:SpecifiedTradeAllowanceCharge",
                "<ram:ChargeIndicator><udt:Indicator>{}</udt:Indicator></ram:ChargeIndicator>",
            ),
            five("<ram:InvoiceReferencedDocument/>"),
        );
        return document(syntax, "{}", &content, 1);
    }
    let (line, project) = if syntax == Syntax::UblCreditNote {
        (
            "cac:CreditNoteLine",
            "<cac:AdditionalDocumentReference><cbc:ID>1</cbc:ID><cbc:DocumentTypeCode>50</cbc:DocumentTypeCode></cac:AdditionalDocumentReference>",
        )
    } else {
        ("cac:InvoiceLine", "")
    };
    let charges = allowances_and_charges(
        "cac:AllowanceCharge",
        "<cbc:ChargeIndicator>{}</cbc:ChargeIndicator>",
    );
    let line = format!(
        "<{line}>{charges}<cac:Item>{}{}{}</cac:Item></{line}>",
        five(
            "<cac:CommodityClassification><cbc:ItemClassificationCode>1</cbc:ItemClassificationCode></cac:CommodityClassification>"
        ),
        "<cac:CommodityClassification/>".repeat(2),
        five("<cac:AdditionalItemProperty/>"),
    );
    let content = format!(
        r#"{}{}{}<cac:AdditionalDocumentReference><cbc:ID>1</cbc:ID><cbc:DocumentTypeCode>130</cbc:DocumentTypeCode></cac:AdditionalDocumentReference>{project}<cac:AccountingSupplierParty><cac:Party>{}{}</cac:Party></cac:AccountingSupplierParty>{}{charges}<cac:TaxTotal>{}</cac:TaxTotal>{}"#,
        five("<cbc:Note/>"),
        five("<cac:BillingReference/>"),
        five("<cac:AdditionalDocumentReference/>"),
        five("<cac:PartyIdentification><cbc:ID>1</cbc:ID></cac:PartyIdentification>"),
        r#"<cac:PartyIdentification><cbc:ID schemeID="SEPA">1</cbc:ID></cac:PartyIdentification>"#
            .repeat(2),
        five("<cac:PaymentMeans/>"),
        five("<cac:TaxSubtotal/>"),
        five(&line),
    );
    document(syntax, "{}", &content, 1)
}

#[test]
fn repeated_parts_are_allocated_at_the_size_that_they_count() {
    // Vectors that grow as they collect would take up to twice the size
    // that the budget counts: five parts would take room for eight.
    for syntax in [Syntax::UblInvoice, Syntax::UblCreditNote, Syntax::Cii] {
        let xml = five_of_each(syntax);
        let Reading::Ready(invoice) = read(Source::Text(&xml), &Limits::default()) else {
            panic!("{syntax:?}: an invoice");
        };
        let parts = repeated_parts(&invoice);
        assert_eq!(parts.len(), 8 + 1 + 5 * 4, "{syntax:?}");
        for (name, len, capacity) in parts {
            assert_eq!((len, capacity), (5, 5), "{syntax:?}: {name}");
        }
    }
}

#[test]
fn the_parts_of_the_fixtures_are_allocated_at_their_size() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures");
    let mut folders = vec![std::path::PathBuf::from(root).join("e-invoices")];
    let mut files = vec![std::path::PathBuf::from(root).join("zugferd/factur-x.xml")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a fixture folder") {
            let path = entry.expect("a fixture").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "xml") {
                files.push(path);
            }
        }
    }
    assert!(files.len() > 20);
    for file in files {
        let bytes = std::fs::read(&file).expect("a fixture");
        let Reading::Ready(invoice) = read(Source::Bytes(&bytes), &Limits::default()) else {
            panic!("{}: an invoice", file.display());
        };
        for (name, len, capacity) in repeated_parts(&invoice) {
            assert_eq!(len, capacity, "{}: {name}", file.display());
        }
    }
}

#[test]
fn bytes_that_decode_to_more_add_no_budget() {
    // In windows-1252 the byte 0x80 is the euro sign, three bytes of
    // UTF-8, and in a string one UTF-16 code unit: a comment of them would
    // triple the budget, and the empty lines would fit in the decoded text.
    let filler = format!("<!--{}-->{{}}", "~".repeat(100_000));
    let xml = document(Syntax::UblInvoice, &filler, "<cac:InvoiceLine/>", 1_000);
    let declared = format!(r#"<?xml version="1.0" encoding="windows-1252"?>{xml}"#);
    let bytes: Vec<u8> = declared
        .bytes()
        .map(|byte| if byte == b'~' { 0x80 } else { byte })
        .collect();
    let text = xml.replace('~', "\u{20AC}");
    let needed = needed_budget(&text, Syntax::UblInvoice);
    assert!(16 * xml.len() < needed && needed <= 16 * text.len());
    let readings = [
        (read(Source::Bytes(&bytes), &Limits::default()), bytes.len()),
        (read(Source::Text(&text), &Limits::default()), xml.len()),
    ];
    for (reading, size) in readings {
        assert_eq!(
            json_of(&reading),
            json!({
                "status": "unreadable",
                "reason": "limit",
                "message": format!("The model of the invoice is larger than {} bytes", 16 * size),
            })
        );
    }
}

#[test]
fn utf16_of_ascii_has_the_budget_of_utf8() {
    let xml = document(Syntax::UblInvoice, "{}", "<cac:InvoiceLine/>", 10_000);
    let bytes: Vec<u8> = "\u{FEFF}"
        .encode_utf16()
        .chain(xml.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let Reading::Unreadable(unreadable) = read(Source::Bytes(&bytes), &Limits::default()) else {
        panic!("a reading beyond the budget");
    };
    assert_eq!(
        unreadable.message,
        format!(
            "The model of the invoice is larger than {} bytes",
            16 * xml.len()
        )
    );
}
