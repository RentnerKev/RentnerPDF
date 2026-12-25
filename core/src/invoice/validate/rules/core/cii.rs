//! The rules for invoices in the CII syntax.

use super::Place::{Anywhere, Root, Rooted};
use super::Test::{All, Any, Attribute, Exists, Text};
use super::nodes::{anywhere, attribute, has_text, reach};
use super::{
    Required, SELLER_ID_FIELDS, SELLER_ID_MESSAGE, allowance, card_number, charge, has_code,
    lacks_scheme, lines, passes, report, required, share, texts,
};
use crate::invoice::query::Query;
use crate::invoice::validate::finding::{Findings, Severity};
use crate::invoice::validate::rules::Context;
use crate::xml::Node;

pub(super) const CII_LINE: &str = "ram:IncludedSupplyChainTradeLineItem";
const CII_SETTLEMENT: &str = "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement";
const CII_AGREEMENT: &str = "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement";
const CII_SELLER_IDS: &[&str] = &[
    "ram:ID",
    "ram:GlobalID",
    "ram:SpecifiedLegalOrganization/ram:ID",
];

pub(super) static CII: &[Required] = &[
    required(
        "BR-01",
        &["BT-24"],
        Root,
        Text("rsm:ExchangedDocumentContext/ram:GuidelineSpecifiedDocumentContextParameter/ram:ID"),
        "the specification identifier (BT-24)",
    ),
    required(
        "BR-02",
        &["BT-1"],
        Root,
        Text("rsm:ExchangedDocument/ram:ID"),
        "the invoice number (BT-1)",
    ),
    required(
        "BR-04",
        &["BT-3"],
        Root,
        Text("rsm:ExchangedDocument/ram:TypeCode"),
        "the invoice type code (BT-3)",
    ),
    required(
        "BR-05",
        &["BT-5"],
        Root,
        Text(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement/ram:InvoiceCurrencyCode",
        ),
        "the invoice currency code (BT-5)",
    ),
    required(
        "BR-06",
        &["BT-27"],
        Root,
        Text(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:Name",
        ),
        "the seller name (BT-27)",
    ),
    required(
        "BR-07",
        &["BT-44"],
        Root,
        Text(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:Name",
        ),
        "the buyer name (BT-44)",
    ),
    required(
        "BR-08",
        &["BG-5"],
        Root,
        Exists(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:PostalTradeAddress",
        ),
        "the seller postal address (BG-5)",
    ),
    required(
        "BR-09",
        &["BT-40"],
        Root,
        Text(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:PostalTradeAddress/ram:CountryID",
        ),
        "the seller country code (BT-40)",
    ),
    required(
        "BR-10",
        &["BG-8"],
        Root,
        Exists(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:PostalTradeAddress",
        ),
        "the buyer postal address (BG-8)",
    ),
    required(
        "BR-11",
        &["BT-55"],
        Root,
        Text(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:PostalTradeAddress/ram:CountryID",
        ),
        "the buyer country code (BT-55)",
    ),
    required(
        "BR-12",
        &["BT-106"],
        Anywhere("ram:SpecifiedTradeSettlementHeaderMonetarySummation"),
        Exists("ram:LineTotalAmount"),
        "the sum of the invoice line net amounts (BT-106)",
    ),
    required(
        "BR-13",
        &["BT-109"],
        Anywhere("ram:SpecifiedTradeSettlementHeaderMonetarySummation"),
        Exists("ram:TaxBasisTotalAmount"),
        "the invoice total amount without VAT (BT-109)",
    ),
    required(
        "BR-14",
        &["BT-112"],
        Anywhere("ram:SpecifiedTradeSettlementHeaderMonetarySummation"),
        Exists("ram:GrandTotalAmount"),
        "the invoice total amount with VAT (BT-112)",
    ),
    required(
        "BR-15",
        &["BT-115"],
        Anywhere("ram:SpecifiedTradeSettlementHeaderMonetarySummation"),
        Exists("ram:DuePayableAmount"),
        "the amount due for payment (BT-115)",
    ),
    required(
        "BR-16",
        &["BG-25"],
        Root,
        Exists("rsm:SupplyChainTradeTransaction/ram:IncludedSupplyChainTradeLineItem"),
        "at least one invoice line (BG-25)",
    ),
    required(
        "BR-18",
        &["BT-62"],
        Anywhere("ram:SellerTaxRepresentativeTradeParty"),
        Text("ram:Name"),
        "the name of the seller's tax representative (BT-62)",
    ),
    required(
        "BR-19",
        &["BG-12"],
        Anywhere("ram:SellerTaxRepresentativeTradeParty"),
        Exists("ram:PostalTradeAddress"),
        "the postal address of the seller's tax representative (BG-12)",
    ),
    required(
        "BR-20",
        &["BT-69"],
        Anywhere("ram:SellerTaxRepresentativeTradeParty"),
        Text("ram:PostalTradeAddress/ram:CountryID"),
        "the country code of the seller's tax representative (BT-69)",
    ),
    required(
        "BR-21",
        &["BT-126"],
        Anywhere(CII_LINE),
        Text("ram:AssociatedDocumentLineDocument/ram:LineID"),
        "the invoice line identifier (BT-126)",
    ),
    required(
        "BR-22",
        &["BT-129"],
        Anywhere(CII_LINE),
        Exists("ram:SpecifiedLineTradeDelivery/ram:BilledQuantity"),
        "the invoiced quantity (BT-129)",
    ),
    required(
        "BR-23",
        &["BT-130"],
        Anywhere(CII_LINE),
        Attribute(
            "ram:SpecifiedLineTradeDelivery/ram:BilledQuantity",
            "unitCode",
        ),
        "the unit of measure code (unitCode) of the invoiced quantity (BT-130)",
    ),
    required(
        "BR-24",
        &["BT-131"],
        Anywhere(CII_LINE),
        Exists(
            "ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeSettlementLineMonetarySummation/ram:LineTotalAmount",
        ),
        "the invoice line net amount (BT-131)",
    ),
    required(
        "BR-25",
        &["BT-153"],
        Anywhere(CII_LINE),
        Text("ram:SpecifiedTradeProduct/ram:Name"),
        "the item name (BT-153)",
    ),
    required(
        "BR-26",
        &["BT-146"],
        Anywhere(CII_LINE),
        Exists("ram:SpecifiedLineTradeAgreement/ram:NetPriceProductTradePrice/ram:ChargeAmount"),
        "the item net price (BT-146)",
    ),
    allowance(
        "BR-31",
        &["BT-92"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:ActualAmount"),
        "the amount of the document level allowance (BT-92)",
    ),
    allowance(
        "BR-33",
        &["BT-97", "BT-98"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-97) or reason code (BT-98) of the document level allowance",
    ),
    allowance(
        "BR-CO-21",
        &["BT-97", "BT-98"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-97) or reason code (BT-98) of the document level allowance",
    ),
    charge(
        "BR-36",
        &["BT-99"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:ActualAmount"),
        "the amount of the document level charge (BT-99)",
    ),
    charge(
        "BR-38",
        &["BT-104", "BT-105"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-104) or reason code (BT-105) of the document level charge",
    ),
    charge(
        "BR-CO-22",
        &["BT-104", "BT-105"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-104) or reason code (BT-105) of the document level charge",
    ),
    allowance(
        "BR-41",
        &["BT-136"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:ActualAmount"),
        "the amount of the invoice line allowance (BT-136)",
    ),
    allowance(
        "BR-42",
        &["BT-139", "BT-140"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-139) or reason code (BT-140) of the invoice line allowance",
    ),
    allowance(
        "BR-CO-23",
        &["BT-139", "BT-140"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-139) or reason code (BT-140) of the invoice line allowance",
    ),
    charge(
        "BR-43",
        &["BT-141"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:ActualAmount"),
        "the amount of the invoice line charge (BT-141)",
    ),
    charge(
        "BR-44",
        &["BT-144", "BT-145"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-144) or reason code (BT-145) of the invoice line charge",
    ),
    charge(
        "BR-CO-24",
        &["BT-144", "BT-145"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:SpecifiedTradeAllowanceCharge"),
        Exists("ram:Reason|ram:ReasonCode"),
        "a reason (BT-144) or reason code (BT-145) of the invoice line charge",
    ),
    required(
        "BR-CO-19",
        &["BT-73", "BT-74"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:BillingSpecifiedPeriod"),
        Exists("ram:StartDateTime|ram:EndDateTime"),
        "a start date (BT-73) or end date (BT-74) of the invoicing period",
    ),
    required(
        "BR-CO-20",
        &["BT-134", "BT-135"],
        Anywhere("ram:SpecifiedLineTradeSettlement/ram:BillingSpecifiedPeriod"),
        Exists("ram:StartDateTime|ram:EndDateTime"),
        "a start date (BT-134) or end date (BT-135) of the invoice line period",
    ),
    required(
        "BR-45",
        &["BT-116"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:ApplicableTradeTax"),
        Exists("ram:BasisAmount"),
        "the VAT category taxable amount (BT-116)",
    ),
    required(
        "BR-46",
        &["BT-117"],
        Anywhere("ram:ApplicableHeaderTradeSettlement/ram:ApplicableTradeTax"),
        Exists("ram:CalculatedAmount"),
        "the VAT category tax amount (BT-117)",
    ),
    required(
        "BR-49",
        &["BT-81"],
        Anywhere("ram:SpecifiedTradeSettlementPaymentMeans"),
        Exists("ram:TypeCode"),
        "the payment means type code (BT-81)",
    ),
    required(
        "BR-52",
        &["BT-122"],
        Anywhere("ram:AdditionalReferencedDocument"),
        Text("ram:IssuerAssignedID"),
        "the supporting document reference (BT-122)",
    ),
    required(
        "BR-54",
        &["BT-160", "BT-161"],
        Anywhere("ram:ApplicableProductCharacteristic"),
        All(&["ram:Description", "ram:Value"]),
        "both the name (BT-160) and the value (BT-161) of the item attribute",
    ),
    required(
        "BR-55",
        &["BT-25"],
        Rooted(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement/ram:InvoiceReferencedDocument",
        ),
        Text("ram:IssuerAssignedID"),
        "the preceding invoice reference (BT-25)",
    ),
];

pub(super) fn tax_point(findings: &mut Findings<'_>, element: Node<'_, '_>) {
    let message = "Give either the VAT point date (BT-7) or its code (BT-8), not both.";
    report(
        findings,
        "BR-CO-03",
        Severity::Error,
        &["BT-7", "BT-8"],
        element,
        message,
    );
}

/// BR-03, BR-CO-18, BR-62 to BR-65 of CII.
fn cii_identifiers(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let root = context.root;
    let has_issue_date = reach(
        root,
        "rsm:ExchangedDocument/ram:IssueDateTime/udt:DateTimeString",
    )
    .into_iter()
    .any(|date| attribute(date, "format") == Some("102") && has_text(date));
    if !has_issue_date {
        let message = "Add the invoice issue date (BT-2) as a date of format 102 (YYYYMMDD).";
        report(findings, "BR-03", Severity::Error, &["BT-2"], root, message);
    }
    let has_breakdown = root
        .first(CII_SETTLEMENT)
        .is_some_and(|settlement| !reach(settlement, "ram:ApplicableTradeTax").is_empty());
    if !has_breakdown && !lines(context).is_empty() {
        let message = "Add at least one VAT breakdown (BG-23).";
        report(
            findings,
            "BR-CO-18",
            Severity::Error,
            &["BG-23"],
            root,
            message,
        );
    }
    let addresses: [(&str, &'static str, &'static [&'static str], &str); 2] = [
        (
            "ram:SellerTradeParty",
            "BR-62",
            &["BT-34"],
            "Add the scheme identifier (schemeID) of the seller's electronic address (BT-34).",
        ),
        (
            "ram:BuyerTradeParty",
            "BR-63",
            &["BT-49"],
            "Add the scheme identifier (schemeID) of the buyer's electronic address (BT-49).",
        ),
    ];
    for (party, rule, fields, message) in addresses {
        let communication = root
            .first(CII_AGREEMENT)
            .first(party)
            .first("ram:URIUniversalCommunication");
        if let Some(communication) = communication {
            let blank = communication
                .first("ram:URIID")
                .is_none_or(|id| lacks_scheme(id, "schemeID"));
            if blank {
                report(
                    findings,
                    rule,
                    Severity::Error,
                    fields,
                    communication,
                    message,
                );
            }
        }
    }
    for line in lines(context) {
        if let Some(id) = line.first("ram:SpecifiedTradeProduct/ram:GlobalID")
            && lacks_scheme(id, "schemeID")
        {
            let message =
                "Add the scheme identifier (schemeID) of the item standard identifier (BT-157).";
            report(findings, "BR-64", Severity::Error, &["BT-157"], id, message);
        }
    }
    for classification in anywhere(root, "ram:DesignatedProductClassification") {
        if let Some(code) = classification.first("ram:ClassCode")
            && lacks_scheme(code, "listID")
        {
            let message = "Add the scheme identifier (listID) of the item classification identifier (BT-158).";
            report(
                findings,
                "BR-65",
                Severity::Error,
                &["BT-158"],
                code,
                message,
            );
        }
    }
}

/// BR-50, BR-51 and BR-61 of CII: the accounts of credit transfers and
/// the numbers of cards.
fn cii_payment(root: Node<'_, '_>, findings: &mut Findings<'_>) {
    for means in anywhere(root, "ram:SpecifiedTradeSettlementPaymentMeans") {
        if !has_code(means, "ram:TypeCode", &["30", "58"]) {
            continue;
        }
        for account in reach(means, "ram:PayeePartyCreditorFinancialAccount") {
            let iban = reach(account, "ram:IBANID");
            let proprietary = reach(account, "ram:ProprietaryID");
            let has_identifier = iban.first().is_some_and(|id| has_text(*id))
                || proprietary.first().is_some_and(|id| has_text(*id));
            if !has_identifier {
                let message = "Add the payment account identifier (BT-84) of the credit transfer.";
                report(
                    findings,
                    "BR-50",
                    Severity::Error,
                    &["BT-84"],
                    account,
                    message,
                );
            }
            if iban.is_empty() && proprietary.is_empty() {
                let message =
                    "Add the payment account identifier (BT-84): credit transfers need one.";
                report(
                    findings,
                    "BR-61",
                    Severity::Error,
                    &["BT-84"],
                    account,
                    message,
                );
            }
        }
    }
    for card in anywhere(root, "ram:ApplicableTradeSettlementFinancialCard") {
        if let Some(number) = card.first("ram:ID") {
            card_number(findings, number, Severity::Error);
        }
    }
}

/// The CII rules that the table does not express.
pub(super) fn cii(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let root = context.root;
    cii_identifiers(context, findings);
    cii_payment(root, findings);
    let settlement = root.first(CII_SETTLEMENT);
    let tax_currencies = texts(settlement, "ram:TaxCurrencyCode");
    if !tax_currencies.is_empty() {
        let invoice_currencies = texts(settlement, "ram:InvoiceCurrencyCode");
        for summation in anywhere(root, "ram:SpecifiedTradeSettlementHeaderMonetarySummation") {
            let totals: Vec<String> = reach(summation, "ram:TaxTotalAmount")
                .into_iter()
                .filter_map(|total| attribute(total, "currencyID").map(str::to_owned))
                .collect();
            if !share(&totals, &tax_currencies) || share(&tax_currencies, &invoice_currencies) {
                let message = "Add the invoice total VAT amount in the VAT accounting currency (BT-111), a currency other than the invoice currency.";
                report(
                    findings,
                    "BR-53",
                    Severity::Error,
                    &["BT-6", "BT-111"],
                    summation,
                    message,
                );
            }
        }
    }
    for representative in anywhere(root, "ram:SellerTaxRepresentativeTradeParty") {
        let has_vat_id = reach(representative, "ram:SpecifiedTaxRegistration/ram:ID")
            .into_iter()
            .any(|id| attribute(id, "schemeID") == Some("VA") && has_text(id));
        if !has_vat_id {
            let message = "Add the VAT identifier (BT-63) of the seller's tax representative.";
            report(
                findings,
                "BR-56",
                Severity::Error,
                &["BT-63"],
                representative,
                message,
            );
        }
    }
    for delivery in reach(
        root,
        "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeDelivery",
    ) {
        let address = reach(delivery, "ram:ShipToTradeParty/ram:PostalTradeAddress");
        let has_country = address
            .first()
            .and_then(|address| address.first("ram:CountryID"))
            .is_some_and(has_text);
        if let Some(address) = address.first()
            && !has_country
        {
            let message = "Add the deliver-to country code (BT-80).";
            report(
                findings,
                "BR-57",
                Severity::Error,
                &["BT-80"],
                *address,
                message,
            );
        }
    }
    for seller in anywhere(root, "ram:SellerTradeParty") {
        let has_vat_id = reach(seller, "ram:SpecifiedTaxRegistration/ram:ID")
            .into_iter()
            .any(|id| attribute(id, "schemeID") == Some("VA"));
        if !has_vat_id && !passes(seller, Any(CII_SELLER_IDS)) {
            let fields = SELLER_ID_FIELDS;
            report(
                findings,
                "BR-CO-26",
                Severity::Error,
                fields,
                seller,
                SELLER_ID_MESSAGE,
            );
        }
    }
    let has_date = !anywhere(root, "ram:TaxPointDate").is_empty();
    let has_code = !anywhere(root, "ram:DueDateTypeCode").is_empty();
    if has_date && has_code {
        for tax in anywhere(
            root,
            "ram:ApplicableHeaderTradeSettlement/ram:ApplicableTradeTax",
        ) {
            tax_point(findings, tax);
        }
    }
}
