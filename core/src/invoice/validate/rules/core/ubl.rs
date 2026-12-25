//! The rules for invoices in the UBL syntax.

use super::Place::{Anywhere, OutsideLines, Root, Rooted};
use super::Test::{All, Attribute, Exists, Text};
use super::cii::tax_point;
use super::nodes::{anywhere, attribute, has_text, normalized, reach};
use super::{
    Required, SELLER_ID_FIELDS, SELLER_ID_MESSAGE, allowance, card_number, charge, has_code,
    is_vat, report, required, texts,
};
use crate::invoice::model::Syntax;
use crate::invoice::query::Query;
use crate::invoice::validate::finding::{Findings, Severity};
use crate::invoice::validate::rules::Context;
use crate::xml::Node;

pub(super) const UBL_LINE: &str = "cac:InvoiceLine|cac:CreditNoteLine";

pub(super) static UBL: &[Required] = &[
    required(
        "BR-01",
        &["BT-24"],
        Root,
        Text("cbc:CustomizationID"),
        "the specification identifier (BT-24)",
    ),
    required(
        "BR-02",
        &["BT-1"],
        Root,
        Text("cbc:ID"),
        "the invoice number (BT-1)",
    ),
    required(
        "BR-03",
        &["BT-2"],
        Root,
        Text("cbc:IssueDate"),
        "the invoice issue date (BT-2)",
    ),
    required(
        "BR-04",
        &["BT-3"],
        Root,
        Text("cbc:InvoiceTypeCode|cbc:CreditNoteTypeCode"),
        "the invoice type code (BT-3)",
    ),
    required(
        "BR-05",
        &["BT-5"],
        Root,
        Text("cbc:DocumentCurrencyCode"),
        "the invoice currency code (BT-5)",
    ),
    required(
        "BR-06",
        &["BT-27"],
        Root,
        Text("cac:AccountingSupplierParty/cac:Party/cac:PartyLegalEntity/cbc:RegistrationName"),
        "the seller name (BT-27)",
    ),
    required(
        "BR-07",
        &["BT-44"],
        Root,
        Text("cac:AccountingCustomerParty/cac:Party/cac:PartyLegalEntity/cbc:RegistrationName"),
        "the buyer name (BT-44)",
    ),
    required(
        "BR-08",
        &["BG-5"],
        Root,
        Exists("cac:AccountingSupplierParty/cac:Party/cac:PostalAddress"),
        "the seller postal address (BG-5)",
    ),
    required(
        "BR-09",
        &["BT-40"],
        Anywhere("cac:AccountingSupplierParty/cac:Party/cac:PostalAddress"),
        Text("cac:Country/cbc:IdentificationCode"),
        "the seller country code (BT-40)",
    ),
    required(
        "BR-10",
        &["BG-8"],
        Root,
        Exists("cac:AccountingCustomerParty/cac:Party/cac:PostalAddress"),
        "the buyer postal address (BG-8)",
    ),
    required(
        "BR-11",
        &["BT-55"],
        Anywhere("cac:AccountingCustomerParty/cac:Party/cac:PostalAddress"),
        Text("cac:Country/cbc:IdentificationCode"),
        "the buyer country code (BT-55)",
    ),
    required(
        "BR-12",
        &["BT-106"],
        Anywhere("cac:LegalMonetaryTotal"),
        Exists("cbc:LineExtensionAmount"),
        "the sum of the invoice line net amounts (BT-106)",
    ),
    required(
        "BR-13",
        &["BT-109"],
        Anywhere("cac:LegalMonetaryTotal"),
        Exists("cbc:TaxExclusiveAmount"),
        "the invoice total amount without VAT (BT-109)",
    ),
    required(
        "BR-14",
        &["BT-112"],
        Anywhere("cac:LegalMonetaryTotal"),
        Exists("cbc:TaxInclusiveAmount"),
        "the invoice total amount with VAT (BT-112)",
    ),
    required(
        "BR-15",
        &["BT-115"],
        Anywhere("cac:LegalMonetaryTotal"),
        Exists("cbc:PayableAmount"),
        "the amount due for payment (BT-115)",
    ),
    required(
        "BR-16",
        &["BG-25"],
        Root,
        Exists(UBL_LINE),
        "at least one invoice line (BG-25)",
    ),
    required(
        "BR-18",
        &["BT-62"],
        Anywhere("cac:TaxRepresentativeParty"),
        Text("cac:PartyName/cbc:Name"),
        "the name of the seller's tax representative (BT-62)",
    ),
    required(
        "BR-19",
        &["BG-12"],
        Anywhere("cac:TaxRepresentativeParty"),
        Exists("cac:PostalAddress"),
        "the postal address of the seller's tax representative (BG-12)",
    ),
    required(
        "BR-20",
        &["BT-69"],
        Anywhere("cac:TaxRepresentativeParty/cac:PostalAddress"),
        Text("cac:Country/cbc:IdentificationCode"),
        "the country code of the seller's tax representative (BT-69)",
    ),
    required(
        "BR-21",
        &["BT-126"],
        Anywhere(UBL_LINE),
        Text("cbc:ID"),
        "the invoice line identifier (BT-126)",
    ),
    required(
        "BR-22",
        &["BT-129"],
        Anywhere(UBL_LINE),
        Exists("cbc:InvoicedQuantity|cbc:CreditedQuantity"),
        "the invoiced quantity (BT-129)",
    ),
    required(
        "BR-23",
        &["BT-130"],
        Anywhere(UBL_LINE),
        Attribute("cbc:InvoicedQuantity|cbc:CreditedQuantity", "unitCode"),
        "the unit of measure code (unitCode) of the invoiced quantity (BT-130)",
    ),
    required(
        "BR-24",
        &["BT-131"],
        Anywhere(UBL_LINE),
        Exists("cbc:LineExtensionAmount"),
        "the invoice line net amount (BT-131)",
    ),
    required(
        "BR-25",
        &["BT-153"],
        Anywhere(UBL_LINE),
        Text("cac:Item/cbc:Name"),
        "the item name (BT-153)",
    ),
    required(
        "BR-26",
        &["BT-146"],
        Anywhere(UBL_LINE),
        Exists("cac:Price/cbc:PriceAmount"),
        "the item net price (BT-146)",
    ),
    allowance(
        "BR-31",
        &["BT-92"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:Amount"),
        "the amount of the document level allowance (BT-92)",
    ),
    allowance(
        "BR-33",
        &["BT-97", "BT-98"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-97) or reason code (BT-98) of the document level allowance",
    ),
    allowance(
        "BR-CO-21",
        &["BT-97", "BT-98"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-97) or reason code (BT-98) of the document level allowance",
    ),
    charge(
        "BR-36",
        &["BT-99"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:Amount"),
        "the amount of the document level charge (BT-99)",
    ),
    charge(
        "BR-38",
        &["BT-104", "BT-105"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-104) or reason code (BT-105) of the document level charge",
    ),
    charge(
        "BR-CO-22",
        &["BT-104", "BT-105"],
        Rooted("cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-104) or reason code (BT-105) of the document level charge",
    ),
    allowance(
        "BR-41",
        &["BT-136"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:Amount"),
        "the amount of the invoice line allowance (BT-136)",
    ),
    allowance(
        "BR-42",
        &["BT-139", "BT-140"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-139) or reason code (BT-140) of the invoice line allowance",
    ),
    allowance(
        "BR-CO-23",
        &["BT-139", "BT-140"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-139) or reason code (BT-140) of the invoice line allowance",
    ),
    charge(
        "BR-43",
        &["BT-141"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:Amount"),
        "the amount of the invoice line charge (BT-141)",
    ),
    charge(
        "BR-44",
        &["BT-144", "BT-145"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-144) or reason code (BT-145) of the invoice line charge",
    ),
    charge(
        "BR-CO-24",
        &["BT-144", "BT-145"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:AllowanceCharge"),
        Exists("cbc:AllowanceChargeReason|cbc:AllowanceChargeReasonCode"),
        "a reason (BT-144) or reason code (BT-145) of the invoice line charge",
    ),
    required(
        "BR-CO-18",
        &["BG-23"],
        Root,
        Exists("cac:TaxTotal/cac:TaxSubtotal"),
        "at least one VAT breakdown (BG-23)",
    ),
    required(
        "BR-CO-19",
        &["BT-73", "BT-74"],
        OutsideLines("cac:InvoicePeriod"),
        Exists("cbc:StartDate|cbc:EndDate|cbc:DescriptionCode"),
        "a start date (BT-73), end date (BT-74) or VAT point date code (BT-8) of the invoicing period",
    ),
    required(
        "BR-CO-20",
        &["BT-134", "BT-135"],
        Anywhere("cac:InvoiceLine|cac:CreditNoteLine/cac:InvoicePeriod"),
        Exists("cbc:StartDate|cbc:EndDate"),
        "a start date (BT-134) or end date (BT-135) of the invoice line period",
    ),
    required(
        "BR-45",
        &["BT-116"],
        Anywhere("cac:TaxTotal/cac:TaxSubtotal"),
        Exists("cbc:TaxableAmount"),
        "the VAT category taxable amount (BT-116)",
    ),
    required(
        "BR-46",
        &["BT-117"],
        Anywhere("cac:TaxTotal/cac:TaxSubtotal"),
        Exists("cbc:TaxAmount"),
        "the VAT category tax amount (BT-117)",
    ),
    required(
        "BR-49",
        &["BT-81"],
        Anywhere("cac:PaymentMeans"),
        Exists("cbc:PaymentMeansCode"),
        "the payment means type code (BT-81)",
    ),
    required(
        "BR-52",
        &["BT-122"],
        Anywhere("cac:AdditionalDocumentReference"),
        Text("cbc:ID"),
        "the supporting document reference (BT-122)",
    ),
    required(
        "BR-54",
        &["BT-160", "BT-161"],
        Anywhere("cac:AdditionalItemProperty"),
        All(&["cbc:Name", "cbc:Value"]),
        "both the name (BT-160) and the value (BT-161) of the item attribute",
    ),
    required(
        "BR-55",
        &["BT-25"],
        Anywhere("cac:BillingReference"),
        Exists("cac:InvoiceDocumentReference/cbc:ID"),
        "the preceding invoice reference (BT-25)",
    ),
    required(
        "BR-57",
        &["BT-80"],
        Anywhere("cac:Delivery/cac:DeliveryLocation/cac:Address"),
        Exists("cac:Country/cbc:IdentificationCode"),
        "the deliver-to country code (BT-80)",
    ),
    required(
        "BR-62",
        &["BT-34"],
        Anywhere("cac:AccountingSupplierParty/cac:Party/cbc:EndpointID"),
        Attribute("", "schemeID"),
        "the scheme identifier (schemeID) of the seller's electronic address (BT-34)",
    ),
    required(
        "BR-63",
        &["BT-49"],
        Anywhere("cac:AccountingCustomerParty/cac:Party/cbc:EndpointID"),
        Attribute("", "schemeID"),
        "the scheme identifier (schemeID) of the buyer's electronic address (BT-49)",
    ),
    required(
        "BR-64",
        &["BT-157"],
        Anywhere(
            "cac:InvoiceLine|cac:CreditNoteLine/cac:Item/cac:StandardItemIdentification/cbc:ID",
        ),
        Attribute("", "schemeID"),
        "the scheme identifier (schemeID) of the item standard identifier (BT-157)",
    ),
    required(
        "BR-65",
        &["BT-158"],
        Anywhere(
            "cac:InvoiceLine|cac:CreditNoteLine/cac:Item/cac:CommodityClassification/cbc:ItemClassificationCode",
        ),
        Attribute("", "listID"),
        "the scheme identifier (listID) of the item classification identifier (BT-158)",
    ),
];

/// True if the party has a VAT identifier: a company identifier of the
/// tax scheme VAT.
fn has_vat_identifier(party: Node<'_, '_>) -> bool {
    reach(party, "cac:PartyTaxScheme")
        .into_iter()
        .filter(|scheme| is_vat(Syntax::UblInvoice, *scheme))
        .any(|scheme| !reach(scheme, "cbc:CompanyID").is_empty())
}

/// BR-50, BR-51 and BR-61 of UBL.
fn ubl_payment(root: Node<'_, '_>, findings: &mut Findings<'_>) {
    for means in anywhere(root, "cac:PaymentMeans") {
        let code = texts(Some(means), "cbc:PaymentMeansCode")
            .first()
            .map(|code| normalized(code))
            .unwrap_or_default();
        let transfer = code == "30" || code == "58";
        if transfer && reach(means, "cac:PayeeFinancialAccount/cbc:ID").is_empty() {
            let message = "Add the payment account identifier (BT-84): credit transfers need one.";
            report(
                findings,
                "BR-61",
                Severity::Error,
                &["BT-84"],
                means,
                message,
            );
        }
        if has_code(means, "cbc:PaymentMeansCode", &["30", "58"]) {
            for account in reach(means, "cac:PayeeFinancialAccount") {
                if !account.first("cbc:ID").is_some_and(has_text) {
                    let message =
                        "Add the payment account identifier (BT-84) of the credit transfer.";
                    report(
                        findings,
                        "BR-50",
                        Severity::Error,
                        &["BT-84"],
                        account,
                        message,
                    );
                }
            }
        }
        for number in reach(means, "cac:CardAccount/cbc:PrimaryAccountNumberID") {
            card_number(findings, number, Severity::Warning);
        }
    }
}

/// The UBL rules that the table does not express.
pub(super) fn ubl(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let root = context.root;
    ubl_payment(root, findings);
    let tax_currencies = texts(Some(root), "cbc:TaxCurrencyCode");
    if !tax_currencies.is_empty() {
        let totals: Vec<String> = anywhere(root, "cac:TaxTotal/cbc:TaxAmount")
            .into_iter()
            .filter_map(|amount| attribute(amount, "currencyID").map(str::to_owned))
            .collect();
        if !tax_currencies
            .iter()
            .all(|currency| totals.contains(currency))
        {
            let message =
                "Add the invoice total VAT amount in the VAT accounting currency (BT-111).";
            report(
                findings,
                "BR-53",
                Severity::Error,
                &["BT-6", "BT-111"],
                root,
                message,
            );
        }
    }
    for representative in anywhere(root, "cac:TaxRepresentativeParty") {
        if !has_vat_identifier(representative) {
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
    for supplier in anywhere(root, "cac:AccountingSupplierParty") {
        let parties = reach(supplier, "cac:Party");
        let has_vat_id = parties.iter().any(|party| has_vat_identifier(*party));
        let has_party_id = parties
            .iter()
            .flat_map(|party| reach(*party, "cac:PartyIdentification/cbc:ID"))
            .any(|id| attribute(id, "schemeID") != Some("SEPA"));
        let has_legal_id = parties
            .iter()
            .any(|party| !reach(*party, "cac:PartyLegalEntity/cbc:CompanyID").is_empty());
        if !has_vat_id && !has_party_id && !has_legal_id {
            let fields = SELLER_ID_FIELDS;
            report(
                findings,
                "BR-CO-26",
                Severity::Error,
                fields,
                supplier,
                SELLER_ID_MESSAGE,
            );
        }
    }
    let has_date = !reach(root, "cbc:TaxPointDate").is_empty();
    let has_code = !reach(root, "cac:InvoicePeriod/cbc:DescriptionCode").is_empty();
    if has_date && has_code {
        tax_point(findings, root);
    }
}
