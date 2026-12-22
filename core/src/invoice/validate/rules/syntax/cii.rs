//! The rules of the CII syntax binding (CII-SR and CII-DT) and the warnings
//! of CII-SR that XRechnung raises to errors (CII-SR-452 to 454, 465 and
//! 466).
//!
//! In KoSIT's Schematron all of them form one pattern, so of the contexts
//! that select an element only the first applies. Three contexts lose that
//! way: the identifiers that CII-DT-001 to 007 check skip the rules for
//! other identifiers, the document type code takes the rules for every
//! `ram:TypeCode`, so CII-DT-010 to 012 never apply and are left out, and
//! since 1.3.17 the additional documents of the header have warnings of
//! their own (CII-SR-475 and 476), so CII-DT-015 to 030 check them for
//! XRechnung only.

use crate::invoice::cii::price_of_line;
use crate::invoice::query::has_value;
use crate::invoice::validate::finding::Severity;
use crate::xml::Node;

use super::Check::{Custom, Rules};
use super::Kind::{Absent, AbsentUnless, AtMostOnce, ExactlyOnce, Required, Same};
use super::Level::{Error, Since1_3_17, Warning, XRechnung};
use super::Select::{Paths, Root, Suffix};
use super::{Check, Group, Level, Run, attribute, has_text, is, nth};

/// The identifiers that CII-DT-001 to 007 check.
const IDENTIFIERS: &str = concat!(
    "GuidelineSpecifiedDocumentContextParameter/ID ",
    "rsm:ExchangedDocument/ID ",
    "AssociatedDocumentLineDocument/LineID ",
    "SpecifiedTradeProduct/SellerAssignedID",
);

const HEADER_ADDITIONAL: &str = "ApplicableHeaderTradeAgreement/AdditionalReferencedDocument";

/// The checks of a referenced document (CII-DT-015 to 030).
const fn referenced_document(level: Level) -> [Check; 5] {
    [
        Rules(
            Absent,
            level,
            concat!(
                "CII-DT-016 StatusCode ",
                "CII-DT-017 CopyIndicator ",
                "CII-DT-019 GlobalID ",
                "CII-DT-020 RevisionID ",
                "CII-DT-023 Information ",
                "CII-DT-025 SectionName ",
                "CII-DT-026 PreviousRevisionID ",
                "CII-DT-028 EffectiveSpecifiedPeriod ",
                "CII-DT-029 IssuerTradeParty ",
                "CII-DT-030 AttachedSpecifiedBinaryFile",
            ),
        ),
        Rules(
            AbsentUnless(is_attachment),
            level,
            concat!(
                "CII-DT-015 URIID ",
                "CII-DT-021 Name ",
                "CII-DT-022 AttachmentBinaryObject",
            ),
        ),
        Rules(
            AbsentUnless(is_typed_document),
            level,
            "CII-DT-018 TypeCode",
        ),
        Rules(
            AbsentUnless(is_invoiced_object),
            level,
            "CII-DT-024 ReferenceTypeCode",
        ),
        Rules(
            AbsentUnless(is_preceding_invoice),
            level,
            "CII-DT-027 FormattedIssueDateTime",
        ),
    ]
}

const REFERENCED_DOCUMENT: &[Check] = &referenced_document(Error);
const ADDITIONAL_DOCUMENT: &[Check] = &referenced_document(XRechnung);

pub(super) const GROUPS: &[Group] = &[
    Group::new(
        Root,
        &[
            Rules(
                Absent,
                Error,
                "CII-DT-013 @languageID CII-DT-014 @languageLocaleID",
            ),
            // The context of CII-SR-462 is the header, its test the whole document.
            Rules(
                Same { normalized: false },
                Error,
                "CII-SR-462 ApplicableTradeTax/DueDateTypeCode",
            ),
            Rules(
                Same { normalized: true },
                Error,
                concat!(
                    "CII-SR-467 SpecifiedTradeSettlementPaymentMeans/TypeCode ",
                    "CII-SR-468 SpecifiedTradeSettlementPaymentMeans/Information",
                ),
            ),
        ],
    ),
    Group::new(
        Paths("rsm:ExchangedDocumentContext"),
        &[Rules(
            ExactlyOnce,
            Error,
            concat!(
                "CII-SR-009 GuidelineSpecifiedDocumentContextParameter ",
                "CII-SR-010 GuidelineSpecifiedDocumentContextParameter/ID",
            ),
        )],
    ),
    Group::new(
        Paths("rsm:ExchangedDocument"),
        &[Rules(ExactlyOnce, Error, "CII-SR-014 TypeCode")],
    ),
    // The product has at most one of each (XSD), so the rules of the
    // product hold for its identifier and country.
    Group::new(
        Paths("SpecifiedTradeProduct/GlobalID"),
        &[Rules(Required, Error, "CII-SR-046 @schemeID")],
    ),
    Group::new(
        Paths("SpecifiedTradeProduct/OriginTradeCountry"),
        &[Rules(Required, Error, "CII-SR-090 ID")],
    ),
    Group::new(
        Paths("SpecifiedTradeProduct/ApplicableProductCharacteristic"),
        &[Rules(
            ExactlyOnce,
            Error,
            "CII-SR-069 Description CII-SR-072 Value",
        )],
    ),
    Group::new(Paths("SpecifiedLineTradeAgreement"), &[Custom(net_price)]),
    Group::new(
        Paths("SpecifiedLineTradeSettlement"),
        &[Rules(
            ExactlyOnce,
            XRechnung,
            "CII-SR-454 ApplicableTradeTax",
        )],
    ),
    Group::new(
        Paths("SpecifiedTradeAllowanceCharge"),
        &[
            Rules(Required, Error, "CII-SR-463 ChargeIndicator"),
            Rules(
                AtMostOnce,
                Error,
                "CII-SR-472 CategoryTradeTax CII-SR-473 ActualAmount",
            ),
            Rules(AtMostOnce, XRechnung, "CII-SR-471 RateApplicablePercent"),
        ],
    ),
    Group::new(
        Paths("GrossPriceProductTradePrice/AppliedTradeAllowanceCharge"),
        &[Rules(AtMostOnce, Error, "CII-SR-440 ActualAmount")],
    ),
    Group::new(
        Paths("ApplicableHeaderTradeAgreement"),
        &[Rules(
            AtMostOnce,
            Error,
            concat!(
                "CII-SR-455 SellerTradeParty/DefinedTradeContact ",
                "CII-SR-456 BuyerTradeParty/DefinedTradeContact ",
                "CII-SR-459 SellerTradeParty/URIUniversalCommunication ",
                "CII-SR-460 BuyerTradeParty/URIUniversalCommunication",
            ),
        )],
    ),
    // XRechnung: the contacts of a party with a person's name have no
    // department name.
    Group::new(
        Paths("SellerTradeParty"),
        &[Rules(
            AbsentUnless(lacks_person_name),
            XRechnung,
            "CII-SR-465 DefinedTradeContact/DepartmentName",
        )],
    ),
    Group::new(
        Paths("BuyerTradeParty"),
        &[Rules(
            AbsentUnless(lacks_person_name),
            XRechnung,
            "CII-SR-466 DefinedTradeContact/DepartmentName",
        )],
    ),
    Group::new(
        Paths("ApplicableHeaderTradeSettlement"),
        &[
            // CII-SR-469, 495 and 496 count across the document; the header
            // occurs once.
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "CII-SR-461 ApplicableTradeTax/TaxPointDate ",
                    "CII-SR-469 PaymentReference",
                ),
            ),
            Rules(
                AtMostOnce,
                Since1_3_17,
                concat!(
                    "CII-SR-495 SpecifiedTradeSettlementPaymentMeans/ApplicableTradeSettlementFinancialCard ",
                    "CII-SR-496 SpecifiedTradeSettlementPaymentMeans/PayerPartyDebtorFinancialAccount ",
                    "CII-SR-497 SpecifiedTradePaymentTerms/DirectDebitMandateID",
                ),
            ),
            Rules(
                AtMostOnce,
                XRechnung,
                concat!(
                    "CII-SR-452 SpecifiedTradePaymentTerms ",
                    "CII-SR-453 SpecifiedTradePaymentTerms/Description",
                ),
            ),
        ],
    ),
    Group::when(
        Paths("SpecifiedTradeSettlementPaymentMeans"),
        is_transfer_without_account,
        &[Custom(credit_transfer)],
    ),
    Group::new(
        Paths("SpecifiedTradeSettlementHeaderMonetarySummation"),
        &[Rules(
            AtMostOnce,
            Error,
            concat!(
                "CII-SR-477 LineTotalAmount ",
                "CII-SR-478 ChargeTotalAmount ",
                "CII-SR-479 AllowanceTotalAmount ",
                "CII-SR-480 TaxBasisTotalAmount ",
                "CII-SR-481 RoundingAmount ",
                "CII-SR-482 GrandTotalAmount ",
                "CII-SR-483 InformationAmount ",
                "CII-SR-484 TotalPrepaidAmount ",
                "CII-SR-485 TotalDiscountAmount ",
                "CII-SR-486 TotalAllowanceChargeAmount ",
                "CII-SR-487 DuePayableAmount ",
                "CII-SR-488 RetailValueExcludingTaxInformationAmount ",
                "CII-SR-489 TotalDepositFeeInformationAmount ",
                "CII-SR-490 ProductValueExcludingTobaccoTaxInformationAmount ",
                "CII-SR-491 TotalRetailValueInformationAmount ",
                "CII-SR-492 GrossLineTotalAmount ",
                "CII-SR-493 NetLineTotalAmount ",
                "CII-SR-494 NetIncludingTaxesLineTotalAmount",
            ),
        )],
    ),
    Group::new(
        Paths(IDENTIFIERS),
        &[Rules(
            Absent,
            Error,
            concat!(
                "CII-DT-001 @schemeName ",
                "CII-DT-002 @schemeAgencyName ",
                "CII-DT-003 @schemeDataURI ",
                "CII-DT-004 @schemeURI ",
                "CII-DT-005 @schemeID ",
                "CII-DT-006 @schemeAgencyID ",
                "CII-DT-007 @schemeVersionID",
            ),
        )],
    ),
    Group::when(
        Suffix("ram:ID"),
        is_other_identifier,
        &[Rules(
            Absent,
            Error,
            concat!(
                "CII-DT-101 @schemeName ",
                "CII-DT-102 @schemeAgencyName ",
                "CII-DT-103 @schemeDataURI ",
                "CII-DT-104 @schemeURI",
            ),
        )],
    ),
    Group::new(
        Paths("TypeCode"),
        &[Rules(Absent, Error, "CII-DT-008 @name CII-DT-009 @listURI")],
    ),
    Group::new(
        Paths("SpecifiedLineTradeSettlement/ApplicableTradeTax/CategoryCode"),
        &[Rules(
            Absent,
            Warning,
            concat!(
                "CII-DT-045 @listID ",
                "CII-DT-046 @listAgencyID ",
                "CII-DT-047 @listVersionID ",
                "CII-DT-048 @listURI",
            ),
        )],
    ),
    Group::when(
        Suffix("ram:ReferencedDocument"),
        is_not_header_additional,
        REFERENCED_DOCUMENT,
    ),
    Group::new(Paths(HEADER_ADDITIONAL), ADDITIONAL_DOCUMENT),
    Group::new(
        Paths("ApplicableHeaderTradeAgreement/AdditionalReferencedDocument/AttachmentBinaryObject"),
        &[Rules(
            Required,
            Since1_3_17,
            "CII-DT-105 @mimeCode CII-DT-106 @filename",
        )],
    ),
    Group::when(
        Suffix("ram:Amount"),
        is_not_tax_total,
        &[Rules(
            Absent,
            Error,
            "CII-DT-031 @currencyID CII-DT-032 @currencyCodeListVersionID",
        )],
    ),
    Group::new(
        Suffix("ram:Quantity"),
        &[
            Custom(unit),
            Rules(
                Absent,
                Error,
                concat!(
                    "CII-DT-034 @unitCodeListID ",
                    "CII-DT-035 @unitCodeListAgencyID ",
                    "CII-DT-036 @unitCodeListAgencyName",
                ),
            ),
        ],
    ),
    Group::new(
        Suffix("ram:TradeTax"),
        &[
            Custom(tax_type),
            Rules(
                Absent,
                Warning,
                concat!(
                    "CII-DT-038 CalculatedRate ",
                    "CII-DT-039 CalculationSequenceNumeric ",
                    "CII-DT-040 BasisQuantity ",
                    "CII-DT-042 UnitBasisAmount ",
                    "CII-DT-043 LineTotalBasisAmount ",
                    "CII-DT-044 AllowanceChargeBasisAmount ",
                    "CII-DT-049 CurrencyCode ",
                    "CII-DT-050 Jurisdiction ",
                    "CII-DT-051 CustomsDutyIndicator ",
                    "CII-DT-053 TaxBasisAllowanceRate ",
                    "CII-DT-055 Type ",
                    "CII-DT-056 InformationAmount ",
                    "CII-DT-057 CategoryName ",
                    "CII-DT-059 RateApplicablePercent/@format ",
                    "CII-DT-060 SpecifiedTradeAccountingAccount ",
                    "CII-DT-061 ServiceSupplyTradeCountry ",
                    "CII-DT-062 BuyerRepayableTaxSpecifiedTradeAccountingAccount ",
                    "CII-DT-063 SellerPayableTaxSpecifiedTradeAccountingAccount ",
                    "CII-DT-064 SellerRefundableTaxSpecifiedTradeAccountingAccount ",
                    "CII-DT-065 BuyerDeductibleTaxSpecifiedTradeAccountingAccount ",
                    "CII-DT-066 BuyerNonDeductibleTaxSpecifiedTradeAccountingAccount ",
                    "CII-DT-067 PlaceApplicableTradeLocation",
                ),
            ),
            Rules(
                AbsentUnless(is_in_header),
                Warning,
                concat!(
                    "CII-DT-041 BasisAmount ",
                    "CII-DT-054 TaxPointDate ",
                    "CII-DT-058 DueDateTypeCode",
                ),
            ),
            Rules(
                AbsentUnless(is_applicable_tax),
                Warning,
                concat!(
                    "CII-DT-052 ExemptionReasonCode ",
                    "CII-DT-098 ExemptionReason",
                ),
            ),
        ],
    ),
    Group::new(
        Paths("BillingSpecifiedPeriod"),
        &[Rules(
            Absent,
            Error,
            concat!(
                "CII-DT-068 StartDateTime/udt:DateTime ",
                "CII-DT-069 DurationMeasure ",
                "CII-DT-070 InclusiveIndicator ",
                "CII-DT-071 Description ",
                "CII-DT-072 EndDateTime/udt:DateTime ",
                "CII-DT-073 CompleteDateTime ",
                "CII-DT-074 OpenIndicator ",
                "CII-DT-075 SeasonCode ",
                "CII-DT-076 ID ",
                "CII-DT-077 Name ",
                "CII-DT-078 SequenceNumeric ",
                "CII-DT-079 StartDateFlexibilityCode ",
                "CII-DT-080 ContinuousIndicator ",
                "CII-DT-081 PurposeCode",
            ),
        )],
    ),
    Group::new(
        Paths("PostalTradeAddress"),
        &[Rules(
            Absent,
            Error,
            concat!(
                "CII-DT-082 ID ",
                "CII-DT-083 PostOfficeBox ",
                "CII-DT-084 BuildingName ",
                "CII-DT-086 LineFour ",
                "CII-DT-087 LineFive ",
                "CII-DT-088 StreetName ",
                "CII-DT-089 CitySubDivisionName ",
                "CII-DT-090 CountryName ",
                "CII-DT-091 CountrySubDivisionID ",
                "CII-DT-092 AttentionOf ",
                "CII-DT-093 CareOf ",
                "CII-DT-094 BuildingNumber ",
                "CII-DT-095 DepartmentName ",
                "CII-DT-096 AdditionalStreetName",
            ),
        )],
    ),
    Group::when(Paths("udt:DateTimeString"), has_format_102, &[Custom(date)]),
];

/// CII-SR-439 and 441: a line has one amount of its net price.
fn net_price(run: &mut Run<'_, '_, '_, '_>, agreement: Node<'_, '_>) {
    let (element, path) = match price_of_line(Some(agreement), "ram:NetPriceProductTradePrice") {
        Some(price) => (price, "ChargeAmount"),
        None => (agreement, "NetPriceProductTradePrice/ChargeAmount"),
    };
    run.rule(ExactlyOnce, Severity::Error, "CII-SR-439", element, path);
    run.rule(AtMostOnce, Severity::Error, "CII-SR-441", element, path);
}

/// CII-SR-470: a credit transfer needs the payee's account.
fn credit_transfer(run: &mut Run<'_, '_, '_, '_>, means: Node<'_, '_>) {
    run.error(
        "CII-SR-470",
        means,
        "A credit transfer needs the payee's IBAN or account identifier.",
    );
}

/// CII-DT-033: a quantity has a unit code only when an invoiced quantity of
/// a line has one.
fn unit(run: &mut Run<'_, '_, '_, '_>, quantity: Node<'_, '_>) {
    if attribute(quantity, "unitCode").is_none() {
        return;
    }
    let billed = match run.billed_units {
        Some(billed) => billed,
        None => {
            let billed = nth(
                run.root,
                "rsm:SupplyChainTradeTransaction/IncludedSupplyChainTradeLineItem/\
                 SpecifiedLineTradeDelivery/BilledQuantity/@unitCode",
                0,
            )
            .is_some();
            run.billed_units = Some(billed);
            billed
        }
    };
    if !billed {
        run.error(
            "CII-DT-033",
            quantity,
            "The attribute unitCode is not used while no invoiced quantity has one.",
        );
    }
}

/// CII-DT-037: the type of a tax is VAT.
fn tax_type(run: &mut Run<'_, '_, '_, '_>, tax: Node<'_, '_>) {
    if let Some(code) = nth(tax, "TypeCode", 0)
        && !has_text(tax, "TypeCode", &["VAT"])
    {
        run.error("CII-DT-037", code, "The tax type code must be VAT.");
    }
}

/// CII-DT-097: a date of format 102 has the digits of a year, month and
/// day. Like the pattern of the rule, it checks no calendar; unlike its
/// `\d`, it takes ASCII digits only.
fn date(run: &mut Run<'_, '_, '_, '_>, date: Node<'_, '_>) {
    let text = date.own_text();
    let digits = text.trim_ascii().as_bytes();
    let number = |tens: u8, ones: u8| (tens - b'0') * 10 + (ones - b'0');
    let valid = match *digits {
        [_, _, _, _, m1, m2, d1, d2] if digits.iter().all(u8::is_ascii_digit) => {
            (1..=12).contains(&number(m1, m2)) && (1..=31).contains(&number(d1, d2))
        }
        _ => false,
    };
    if !valid {
        run.error(
            "CII-DT-097",
            date,
            "A date of format 102 must be written as YYYYMMDD.",
        );
    }
}

fn is_other_identifier(element: Node<'_, '_>) -> bool {
    !Paths(IDENTIFIERS).matches(element)
}

fn is_not_header_additional(element: Node<'_, '_>) -> bool {
    !Paths(HEADER_ADDITIONAL).matches(element)
}

fn is_not_tax_total(element: Node<'_, '_>) -> bool {
    !is(element, "TaxTotalAmount")
}

/// True for an additional document of one of the type codes.
fn is_additional(element: Node<'_, '_>, codes: &[&str]) -> bool {
    is(element, "AdditionalReferencedDocument") && has_text(element, "TypeCode", codes)
}

fn is_attachment(element: Node<'_, '_>) -> bool {
    is_additional(element, &["916"])
}

fn is_typed_document(element: Node<'_, '_>) -> bool {
    is_additional(element, &["50", "130", "916"])
}

fn is_invoiced_object(element: Node<'_, '_>) -> bool {
    is_additional(element, &["130"])
}

fn is_preceding_invoice(element: Node<'_, '_>) -> bool {
    is(element, "InvoiceReferencedDocument")
}

fn is_in_header(element: Node<'_, '_>) -> bool {
    element
        .ancestors()
        .any(|ancestor| is(ancestor, "ApplicableHeaderTradeSettlement"))
}

fn is_transfer_without_account(means: Node<'_, '_>) -> bool {
    let account = |id| nth(means, id, 0).is_none();
    (has_value(means, "ram:TypeCode", "30") || has_value(means, "ram:TypeCode", "58"))
        && account("PayeePartyCreditorFinancialAccount/IBANID")
        && account("PayeePartyCreditorFinancialAccount/ProprietaryID")
}

fn lacks_person_name(party: Node<'_, '_>) -> bool {
    nth(party, "DefinedTradeContact/PersonName", 0).is_none()
}

fn is_applicable_tax(element: Node<'_, '_>) -> bool {
    is(element, "ApplicableTradeTax")
}

fn has_format_102(element: Node<'_, '_>) -> bool {
    attribute(element, "format") == Some("102")
}
