//! The core business rules of EN 16931 (BR-01 to BR-65) and the rules of
//! BR-CO that do not calculate. They check the XML, because the bindings
//! differ in detail: CII asks for a seller country code (BR-09) even
//! without an address, UBL only in one; some rules want an element, others
//! text in it. Each rule follows its binding as the CEN validation
//! artefacts 1.3.16 check it, including where they apply it: most rules
//! apply to an element wherever it occurs.
//!
//! BR-CO-05 to BR-CO-08 (reason codes and texts that mean the same) cannot
//! be checked by machine; the validation artefacts accept every invoice.

use crate::invoice::cii::price_of_line;
use crate::invoice::model::Syntax;
use crate::invoice::query::{Query, local_name, matches};
use crate::xml::Node;

use super::super::decimal::Decimal;
use super::super::finding::{Findings, Severity};
use super::{Context, compare_dates};

/// Where a rule finds the elements it applies to. Paths are qualified
/// names separated by `/`; `|` separates alternatives of a step.
#[derive(Clone, Copy)]
enum Place {
    /// The root element.
    Root,
    /// The elements along a path from the root.
    Rooted(&'static str),
    /// Every element whose ancestors end in the path.
    Anywhere(&'static str),
    /// Like `Anywhere`, but not in a line: UBL applies the rules of the
    /// invoicing period to the periods of lines first.
    OutsideLines(&'static str),
}

/// Which of the elements of a place a rule applies to.
#[derive(Clone, Copy)]
enum Only {
    All,
    Allowances,
    Charges,
}

/// What each element of a rule must have.
#[derive(Clone, Copy)]
enum Test {
    /// An element along the path.
    Exists(&'static str),
    /// Text other than white space in an element along the path.
    Text(&'static str),
    /// The attribute in an element along the path; an empty path stands
    /// for the element itself.
    Attribute(&'static str, &'static str),
    /// An element along one of the paths.
    Any(&'static [&'static str]),
    /// An element along each of the paths.
    All(&'static [&'static str]),
}

/// A rule that requires something of every element it applies to.
struct Required {
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    only: Only,
    test: Test,
    /// What is missing, for the message.
    what: &'static str,
}

const fn required(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        rule,
        fields,
        place,
        only: Only::All,
        test,
        what,
    }
}

const fn allowance(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        only: Only::Allowances,
        ..required(rule, fields, place, test, what)
    }
}

const fn charge(
    rule: &'static str,
    fields: &'static [&'static str],
    place: Place,
    test: Test,
    what: &'static str,
) -> Required {
    Required {
        only: Only::Charges,
        ..required(rule, fields, place, test, what)
    }
}

use Place::{Anywhere, OutsideLines, Root, Rooted};
use Test::{All, Any, Attribute, Exists, Text};

const CII_LINE: &str = "ram:IncludedSupplyChainTradeLineItem";
const CII_SETTLEMENT: &str = "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement";
const CII_AGREEMENT: &str = "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeAgreement";
const CII_SELLER_IDS: &[&str] = &[
    "ram:ID",
    "ram:GlobalID",
    "ram:SpecifiedLegalOrganization/ram:ID",
];
const UBL_LINE: &str = "cac:InvoiceLine|cac:CreditNoteLine";
const SELLER_ID_FIELDS: &[&str] = &["BT-29", "BT-30", "BT-31"];
const SELLER_ID_MESSAGE: &str = "Add a seller identifier (BT-29), legal registration identifier (BT-30) or VAT identifier (BT-31).";

static CII: &[Required] = &[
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

static UBL: &[Required] = &[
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

/// True if the element has the qualified name of a step, or of one of its
/// alternatives.
fn is(node: Node<'_, '_>, step: &str) -> bool {
    match step.split_once('|') {
        Some((name, rest)) => matches(node, name) || is(node, rest),
        None => matches(node, step),
    }
}

/// The children named by a step of a path.
fn children<'a, 'input>(
    parent: Node<'a, 'input>,
    step: &str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    // Most steps have no alternatives: look for them once.
    let single = !step.contains('|');
    parent.children().filter(move |child| {
        if single {
            matches(*child, step)
        } else {
            is(*child, step)
        }
    })
}

/// The elements along a path from `start`, through every branch; the
/// start itself for an empty path. Inlined into its many callers, it would
/// make the WebAssembly module larger.
#[inline(never)]
fn reach<'a, 'input>(start: Node<'a, 'input>, path: &str) -> Vec<Node<'a, 'input>> {
    let mut found = Vec::new();
    any(start, path, &mut |node| {
        found.push(node);
        false
    });
    found
}

/// True if the ancestors of the element end in the path.
fn ends_in(node: Node<'_, '_>, path: &str) -> bool {
    let mut current = Some(node);
    for step in path.rsplit('/') {
        match current {
            Some(element) if is(element, step) => current = element.parent(),
            _ => return false,
        }
    }
    true
}

/// Every element of the document whose ancestors end in the path.
fn anywhere<'a, 'input>(root: Node<'a, 'input>, path: &str) -> Vec<Node<'a, 'input>> {
    let last = path.rsplit('/').next().unwrap_or(path);
    root.candidates(&mut last.split('|').map(local_name))
        .filter(|node| ends_in(*node, path))
        .collect()
}

/// The white space of XML, which `normalize-space` collapses.
fn is_space(character: char) -> bool {
    std::matches!(character, ' ' | '\t' | '\n' | '\r')
}

/// The text as `normalize-space` of XPath returns it.
fn normalized(text: &str) -> String {
    text.split(is_space)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn has_text(element: Node<'_, '_>) -> bool {
    !element.own_text().chars().all(is_space)
}

/// The value of an attribute without a prefix, as written.
fn attribute<'a>(element: Node<'a, '_>, name: &str) -> Option<&'a str> {
    element
        .attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value())
}

/// True if an element along a path from `start` passes the test: like
/// [`reach`], but it stops at the first one.
fn any<'a, 'input>(
    start: Node<'a, 'input>,
    path: &str,
    test: &mut dyn FnMut(Node<'a, 'input>) -> bool,
) -> bool {
    if path.is_empty() {
        return test(start);
    }
    let (step, rest) = path.split_once('/').unwrap_or((path, ""));
    children(start, step).any(|child| any(child, rest, test))
}

fn passes(element: Node<'_, '_>, test: Test) -> bool {
    let exists = |path: &str| any(element, path, &mut |_| true);
    match test {
        Test::Exists(path) => exists(path),
        Test::Text(path) => any(element, path, &mut |found| has_text(found)),
        Test::Attribute(path, name) => {
            any(element, path, &mut |found| attribute(found, name).is_some())
        }
        Test::Any(paths) => paths.iter().any(|path| exists(path)),
        Test::All(paths) => paths.iter().all(|path| exists(path)),
    }
}

/// The lines of the invoice.
fn lines<'a, 'input>(context: &Context<'a, 'input>) -> Vec<Node<'a, 'input>> {
    match context.invoice.syntax {
        Syntax::Cii => anywhere(context.root, CII_LINE),
        Syntax::UblInvoice | Syntax::UblCreditNote => anywhere(context.root, UBL_LINE),
    }
}

fn is_line(node: Node<'_, '_>) -> bool {
    is(node, UBL_LINE)
}

/// True for an allowance (`false`) or charge (`true`) as the binding reads
/// the indicator: CII compares the text, UBL reads an `xs:boolean`.
fn has_indicator(syntax: Syntax, element: Node<'_, '_>, charge: bool) -> bool {
    match syntax {
        Syntax::Cii => reach(element, "ram:ChargeIndicator/udt:Indicator")
            .into_iter()
            .any(|indicator| indicator.own_text() == if charge { "true" } else { "false" }),
        Syntax::UblInvoice | Syntax::UblCreditNote => reach(element, "cbc:ChargeIndicator")
            .into_iter()
            .any(
                |indicator| match normalized(&indicator.own_text()).as_str() {
                    "true" | "1" => charge,
                    "false" | "0" => !charge,
                    _ => false,
                },
            ),
    }
}

fn elements<'a, 'input>(context: &Context<'a, 'input>, rule: &Required) -> Vec<Node<'a, 'input>> {
    let root = context.root;
    let found = match rule.place {
        Place::Root => vec![root],
        Place::Rooted(path) => reach(root, path),
        Place::Anywhere(path) => anywhere(root, path),
        Place::OutsideLines(path) => anywhere(root, path)
            .into_iter()
            .filter(|element| !element.parent().is_some_and(is_line))
            .collect(),
    };
    let syntax = context.invoice.syntax;
    match rule.only {
        Only::All => found,
        Only::Allowances | Only::Charges => {
            let charge = std::matches!(rule.only, Only::Charges);
            found
                .into_iter()
                .filter(|element| has_indicator(syntax, *element, charge))
                .collect()
        }
    }
}

fn check_required(context: &Context<'_, '_>, findings: &mut Findings<'_>, rules: &[Required]) {
    for rule in rules {
        for element in elements(context, rule) {
            if !passes(element, rule.test) {
                let message = format!("Add {}.", rule.what);
                report(
                    findings,
                    rule.rule,
                    Severity::Error,
                    rule.fields,
                    element,
                    &message,
                );
            }
        }
    }
}

/// Reports `rule` at `element` with `message`.
fn report(
    findings: &mut Findings<'_>,
    rule: &'static str,
    severity: Severity,
    fields: &'static [&'static str],
    element: Node<'_, '_>,
    message: &str,
) {
    findings.push_at(rule, severity, fields, element, None, message);
}

/// The texts of the elements along a path, as written.
fn texts(start: Option<Node<'_, '_>>, path: &str) -> Vec<String> {
    start.map_or_else(Vec::new, |start| {
        reach(start, path)
            .into_iter()
            .map(|element| element.own_text().into_owned())
            .collect()
    })
}

/// True if the lists share a text, as XPath compares sequences.
fn share(left: &[String], right: &[String]) -> bool {
    left.iter().any(|text| right.contains(text))
}

fn is_not_negative(price: &Node<'_, '_>) -> bool {
    Decimal::parse(&price.own_text()).is_some_and(|value| !value.is_negative())
}

/// BR-27 and BR-28: prices that are not negative. A missing net price
/// breaks BR-27 as well, as the comparison of nothing is false. Further
/// prices of a CII line with a type code do not count.
fn prices(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    for line in lines(context) {
        let (net, gross) = match context.invoice.syntax {
            Syntax::Cii => {
                let agreement = line.first("ram:SpecifiedLineTradeAgreement");
                let amounts = |name| {
                    price_of_line(agreement, name)
                        .map_or_else(Vec::new, |price| reach(price, "ram:ChargeAmount"))
                };
                (
                    amounts("ram:NetPriceProductTradePrice"),
                    amounts("ram:GrossPriceProductTradePrice"),
                )
            }
            Syntax::UblInvoice | Syntax::UblCreditNote => (
                reach(line, "cac:Price/cbc:PriceAmount"),
                reach(line, "cac:Price/cac:AllowanceCharge/cbc:BaseAmount"),
            ),
        };
        let prices = net;
        if !prices.iter().any(is_not_negative) {
            let message = "Give an item net price (BT-146) that is not negative.";
            let at = prices.first().copied().unwrap_or(line);
            report(findings, "BR-27", Severity::Error, &["BT-146"], at, message);
        }
        let prices = gross;
        if let Some(first) = prices.first()
            && !prices.iter().any(is_not_negative)
        {
            let message = "The item gross price (BT-148) must not be negative.";
            report(
                findings,
                "BR-28",
                Severity::Error,
                &["BT-148"],
                *first,
                message,
            );
        }
    }
}

/// The dates of format 102 along a path, as written.
fn dates_of_format_102(period: Node<'_, '_>, path: &str) -> Vec<String> {
    reach(period, path)
        .into_iter()
        .filter(|date| attribute(*date, "format") == Some("102"))
        .map(|date| date.own_text().into_owned())
        .collect()
}

/// True if a period ends before it starts, or if CII cannot tell because a
/// date is not of format 102. Without both dates nothing is wrong.
fn ends_before_start(syntax: Syntax, period: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => {
            if reach(period, "ram:StartDateTime").is_empty()
                || reach(period, "ram:EndDateTime").is_empty()
            {
                return false;
            }
            let starts = dates_of_format_102(period, "ram:StartDateTime/udt:DateTimeString");
            let ends = dates_of_format_102(period, "ram:EndDateTime/udt:DateTimeString");
            !ends
                .iter()
                .any(|end| starts.iter().any(|start| end >= start))
        }
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            let date = |path: &str| {
                reach(period, path)
                    .first()
                    .map(|date| normalized(&date.own_text()))
            };
            match (date("cbc:StartDate"), date("cbc:EndDate")) {
                (Some(start), Some(end)) => compare_dates(&end, &start).is_lt(),
                _ => false,
            }
        }
    }
}

/// BR-29 and BR-30: periods that do not end before they start.
fn periods(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let syntax = context.invoice.syntax;
    let root = context.root;
    let (document, line) = match syntax {
        Syntax::Cii => (
            anywhere(
                root,
                "ram:ApplicableHeaderTradeSettlement/ram:BillingSpecifiedPeriod",
            ),
            anywhere(
                root,
                "ram:SpecifiedLineTradeSettlement/ram:BillingSpecifiedPeriod",
            ),
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            let (line, document) = anywhere(root, "cac:InvoicePeriod")
                .into_iter()
                .partition(|period| period.parent().is_some_and(is_line));
            (document, line)
        }
    };
    for period in document {
        if ends_before_start(syntax, period) {
            let message = "The invoicing period ends (BT-74) before it starts (BT-73).";
            report(
                findings,
                "BR-29",
                Severity::Error,
                &["BT-73", "BT-74"],
                period,
                message,
            );
        }
    }
    for period in line {
        if ends_before_start(syntax, period) {
            let message = "The invoice line period ends (BT-135) before it starts (BT-134).";
            report(
                findings,
                "BR-30",
                Severity::Error,
                &["BT-134", "BT-135"],
                period,
                message,
            );
        }
    }
}

/// True if the payee shares no text of the paths with the seller.
fn differs(payee: Node<'_, '_>, seller: Option<Node<'_, '_>>, paths: &[&str]) -> bool {
    paths
        .iter()
        .all(|path| !share(&texts(Some(payee), path), &texts(seller, path)))
}

/// BR-17: a payee other than the seller has a name.
fn payee(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let message = "Add the payee name (BT-59), and name a payee only when it is not the seller.";
    let (payees, name, paths): (_, &str, &[&str]) = match context.invoice.syntax {
        Syntax::Cii => (
            anywhere(context.root, "ram:PayeeTradeParty"),
            "ram:Name",
            &[
                "ram:Name",
                "ram:ID",
                "ram:SpecifiedLegalOrganization/ram:ID",
            ],
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => (
            anywhere(context.root, "cac:PayeeParty"),
            "cac:PartyName/cbc:Name",
            &["cac:PartyName/cbc:Name", "cac:PartyIdentification/cbc:ID"],
        ),
    };
    for payee in payees {
        let seller = match context.invoice.syntax {
            Syntax::Cii => payee
                .parent()
                .and_then(|settlement| settlement.parent())
                .first("ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty"),
            Syntax::UblInvoice | Syntax::UblCreditNote => payee
                .parent()
                .first("cac:AccountingSupplierParty/cac:Party"),
        };
        let named = !reach(payee, name).is_empty();
        if !named || !differs(payee, seller, paths) {
            report(
                findings,
                "BR-17",
                Severity::Error,
                &["BT-59"],
                payee,
                message,
            );
        }
    }
}

/// True if a tax of the binding is VAT: CII by its type code, UBL by its
/// tax scheme, case ignored. Only ASCII letters turn into `VAT` in upper
/// case, so ASCII case folding compares as `upper-case` does.
fn is_vat(syntax: Syntax, tax: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => reach(tax, "ram:TypeCode")
            .first()
            .is_some_and(|code| code.own_text().eq_ignore_ascii_case("VAT")),
        Syntax::UblInvoice | Syntax::UblCreditNote => reach(tax, "cac:TaxScheme/cbc:ID")
            .into_iter()
            .any(|id| normalized(&id.own_text()).eq_ignore_ascii_case("VAT")),
    }
}

/// The VAT taxes along a path from `element`.
fn vat_taxes<'a, 'input>(
    syntax: Syntax,
    element: Node<'a, 'input>,
    path: &str,
) -> Vec<Node<'a, 'input>> {
    reach(element, path)
        .into_iter()
        .filter(|tax| is_vat(syntax, *tax))
        .collect()
}

/// The element of the VAT category code in a tax of the binding.
fn category_code(syntax: Syntax) -> &'static str {
    match syntax {
        Syntax::Cii => "ram:CategoryCode",
        Syntax::UblInvoice | Syntax::UblCreditNote => "cbc:ID",
    }
}

fn has_category(syntax: Syntax, taxes: &[Node<'_, '_>]) -> bool {
    taxes
        .iter()
        .any(|tax| !reach(*tax, category_code(syntax)).is_empty())
}

/// True if a VAT tax is of the category O, not subject to VAT.
fn is_not_subject(syntax: Syntax, tax: Node<'_, '_>) -> bool {
    match syntax {
        Syntax::Cii => texts(Some(tax), "ram:CategoryCode")
            .iter()
            .any(|code| code == "O"),
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            normalized(&texts(Some(tax), "cbc:ID").concat()) == "O"
        }
    }
}

/// BR-32, BR-37, BR-47, BR-48 and BR-CO-04: VAT categories and rates.
fn categories(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let syntax = context.invoice.syntax;
    let root = context.root;
    let (allowances, charge_tax, line_tax, breakdown, breakdown_tax, rate) = match syntax {
        Syntax::Cii => (
            anywhere(
                root,
                "ram:ApplicableHeaderTradeSettlement/ram:SpecifiedTradeAllowanceCharge",
            ),
            "ram:CategoryTradeTax",
            "ram:SpecifiedLineTradeSettlement/ram:ApplicableTradeTax",
            "ram:ApplicableHeaderTradeSettlement/ram:ApplicableTradeTax",
            "",
            "ram:RateApplicablePercent",
        ),
        Syntax::UblInvoice | Syntax::UblCreditNote => (
            reach(root, "cac:AllowanceCharge"),
            "cac:TaxCategory",
            "cac:Item/cac:ClassifiedTaxCategory",
            "cac:TaxTotal/cac:TaxSubtotal",
            "cac:TaxCategory",
            "cbc:Percent",
        ),
    };
    for element in allowances {
        if has_category(syntax, &vat_taxes(syntax, element, charge_tax)) {
            continue;
        }
        if has_indicator(syntax, element, false) {
            let message = "Add the VAT category code (BT-95) of the document level allowance.";
            report(
                findings,
                "BR-32",
                Severity::Error,
                &["BT-95"],
                element,
                message,
            );
        } else if has_indicator(syntax, element, true) {
            let message = "Add the VAT category code (BT-102) of the document level charge.";
            report(
                findings,
                "BR-37",
                Severity::Error,
                &["BT-102"],
                element,
                message,
            );
        }
    }
    for line in lines(context) {
        if !has_category(syntax, &vat_taxes(syntax, line, line_tax)) {
            let message = "Add the VAT category code (BT-151) of the invoiced item.";
            report(
                findings,
                "BR-CO-04",
                Severity::Error,
                &["BT-151"],
                line,
                message,
            );
        }
    }
    for subtotal in anywhere(root, breakdown) {
        let taxes = vat_taxes(syntax, subtotal, breakdown_tax);
        if !has_category(syntax, &taxes) {
            let message = "Add the VAT category code (BT-118) of the VAT breakdown.";
            report(
                findings,
                "BR-47",
                Severity::Error,
                &["BT-118"],
                subtotal,
                message,
            );
        }
        let has_rate = taxes.iter().any(|tax| !reach(*tax, rate).is_empty());
        if !has_rate && !taxes.iter().any(|tax| is_not_subject(syntax, *tax)) {
            let message = "Add the VAT category rate (BT-119) of the VAT breakdown; only the category O (not subject to VAT) has none.";
            report(
                findings,
                "BR-48",
                Severity::Error,
                &["BT-119"],
                subtotal,
                message,
            );
        }
    }
}

/// BR-51: at most the last digits of a card number, ten characters.
fn card_number(findings: &mut Findings<'_>, number: Node<'_, '_>, severity: Severity) {
    if normalized(&number.own_text()).chars().count() > 10 {
        let message = "Give only the last four to six digits of the card number (BT-87), never the full number.";
        report(findings, "BR-51", severity, &["BT-87"], number, message);
    }
}

/// True if the element has a child along `path` whose text is one of
/// `values`, as written.
fn has_code(element: Node<'_, '_>, path: &str, values: &[&str]) -> bool {
    texts(Some(element), path)
        .iter()
        .any(|text| values.contains(&text.as_str()))
}

fn tax_point(findings: &mut Findings<'_>, element: Node<'_, '_>) {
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

/// True if the scheme identifier of the attribute is missing or blank.
fn lacks_scheme(element: Node<'_, '_>, name: &str) -> bool {
    attribute(element, name).is_none_or(|scheme| normalized(scheme).is_empty())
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
fn cii(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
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
fn ubl(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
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

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    match context.invoice.syntax {
        Syntax::Cii => {
            check_required(context, findings, CII);
            cii(context, findings);
        }
        Syntax::UblInvoice | Syntax::UblCreditNote => {
            check_required(context, findings, UBL);
            ubl(context, findings);
        }
    }
    prices(context, findings);
    periods(context, findings);
    payee(context, findings);
    categories(context, findings);
}
