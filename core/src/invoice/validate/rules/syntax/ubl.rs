//! The rules of the UBL syntax binding (UBL-SR and UBL-DT), its errors
//! among the UBL-CR rules, and UBL-CR-646, which XRechnung raises to an
//! error.

use crate::invoice::query::has_value;
use crate::invoice::validate::finding::Severity;
use crate::xml::Node;

use super::Check::{Custom, Rules};
use super::Kind::{AbsentUnless, AtMostOnce, AtMostOnceWhere, ExactlyOnce, Required, Same};
use super::Level::{Error, Since1_3_17, XRechnung};
use super::Select::{Paths, Root, Suffix};
use super::{Group, Run, attribute, each, ends_with, has_text, is, nth, nth_where, pairs, text};

/// The attributes that EN 16931 does not use anywhere (UBL-DT-08 to 28).
const UNUSED_ATTRIBUTES: &str = concat!(
    "UBL-DT-08 schemeName ",
    "UBL-DT-09 schemeAgencyName ",
    "UBL-DT-10 schemeDataURI ",
    "UBL-DT-11 schemeURI ",
    "UBL-DT-12 format ",
    "UBL-DT-13 unitCodeListIdentifier ",
    "UBL-DT-14 unitCodeListAgencyIdentifier ",
    "UBL-DT-15 unitCodeListAgencyName ",
    "UBL-DT-16 listAgencyName ",
    "UBL-DT-17 listName ",
    "UBL-DT-18 name ",
    "UBL-DT-19 languageID ",
    "UBL-DT-20 listURI ",
    "UBL-DT-21 listSchemeURI ",
    "UBL-DT-22 languageLocaleID ",
    "UBL-DT-23 uri ",
    "UBL-DT-24 currencyCodeListVersionID ",
    "UBL-DT-25 characterSetCode ",
    "UBL-DT-26 encodingCode ",
    "UBL-DT-27 schemeAgencyID ",
    "UBL-DT-28 listAgencyID",
);

pub(super) const GROUPS: &[Group] = &[
    Group::new(
        Root,
        &[
            // The rules of the syntax binding count across the document; the
            // parties occur once, so their rules sit with them below.
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "UBL-SR-01 ContractDocumentReference/ID ",
                    "UBL-SR-02 ReceiptDocumentReference/ID ",
                    "UBL-SR-03 DespatchDocumentReference/ID ",
                    "UBL-SR-05 PaymentTerms/Note ",
                    "UBL-SR-08 InvoicePeriod ",
                    "UBL-SR-24 Delivery ",
                    "UBL-SR-39 ProjectReference/ID ",
                    "UBL-SR-45 PaymentMeans/PaymentDueDate ",
                    "UBL-SR-46 PaymentMeans/PaymentMeansCode/@name ",
                    "UBL-SR-49 InvoicePeriod/DescriptionCode ",
                    "UBL-SR-54 PaymentMeans/CardAccount ",
                    "UBL-SR-55 PaymentMeans/PaymentMandate ",
                    "UBL-SR-56 OriginatorDocumentReference/ID",
                ),
            ),
            Rules(
                Same { normalized: false },
                Error,
                concat!("UBL-SR-44 PaymentID ", "UBL-SR-47 PaymentMeansCode",),
            ),
            Rules(
                AtMostOnce,
                Since1_3_17,
                concat!(
                    "UBL-SR-57 AccountingSupplierParty/Party/PartyLegalEntity ",
                    "UBL-SR-57 AccountingCustomerParty/Party/PartyLegalEntity ",
                    "UBL-SR-57 PayeeParty/PartyLegalEntity ",
                    "UBL-SR-57 TaxRepresentativeParty/PartyLegalEntity",
                ),
            ),
            Rules(
                AtMostOnceWhere(in_invoiced_object),
                Error,
                "UBL-SR-04 AdditionalDocumentReference/ID",
            ),
            Custom(document),
        ],
    ),
    Group::new(
        Paths("AccountingSupplierParty/Party"),
        &[
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "UBL-SR-09 PartyLegalEntity/RegistrationName ",
                    "UBL-SR-10 PartyName/Name ",
                    "UBL-SR-11 PartyLegalEntity/CompanyID ",
                    "UBL-SR-14 PartyLegalEntity/CompanyLegalForm",
                ),
            ),
            Rules(
                AtMostOnceWhere(in_vat_scheme),
                Error,
                "UBL-SR-12 PartyTaxScheme/CompanyID",
            ),
            Rules(
                AtMostOnceWhere(in_other_scheme),
                Error,
                "UBL-SR-13 PartyTaxScheme/CompanyID",
            ),
            Custom(supplier),
        ],
    ),
    Group::new(
        Paths("AccountingCustomerParty/Party"),
        &[
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "UBL-SR-15 PartyLegalEntity/RegistrationName ",
                    "UBL-SR-16 PartyIdentification/ID ",
                    "UBL-SR-17 PartyLegalEntity/CompanyID ",
                    "UBL-SR-40 PartyName/Name",
                ),
            ),
            Rules(
                AtMostOnceWhere(in_vat_scheme),
                Error,
                "UBL-SR-18 PartyTaxScheme/CompanyID",
            ),
        ],
    ),
    Group::new(
        Paths("PostalAddress Address"),
        &[Rules(AtMostOnce, Error, "UBL-SR-51 AddressLine")],
    ),
    Group::new(
        Paths("AdditionalDocumentReference"),
        &[
            Rules(AtMostOnce, Error, "UBL-SR-33 DocumentDescription"),
            Rules(
                AbsentUnless(is_other_document),
                Error,
                "UBL-CR-666 Attachment UBL-CR-673 DocumentDescription",
            ),
            Custom(document_type),
        ],
    ),
    Group::when(Suffix("*:Amount"), is_plain_amount, &[Custom(decimals)]),
    Group::new(
        Suffix("*:BinaryObject"),
        &[Rules(
            Required,
            Error,
            "UBL-DT-06 @mimeCode UBL-DT-07 @filename",
        )],
    ),
    Group::new(
        Paths("Delivery/DeliveryParty"),
        &[
            Rules(AtMostOnce, XRechnung, "UBL-SR-25 PartyName/Name"),
            Rules(ExactlyOnce, Since1_3_17, "UBL-SR-25 PartyName/Name"),
        ],
    ),
    Group::when(
        Paths("AllowanceCharge"),
        is_allowance,
        &[Rules(AtMostOnce, Error, "UBL-SR-30 AllowanceChargeReason")],
    ),
    Group::when(
        Paths("AllowanceCharge"),
        is_charge,
        &[Rules(AtMostOnce, Error, "UBL-SR-31 AllowanceChargeReason")],
    ),
    Group::new(
        Paths("PartyTaxScheme"),
        &[Rules(
            Required,
            Error,
            "UBL-SR-53 CompanyID UBL-SR-53 TaxScheme/ID",
        )],
    ),
    Group::new(
        Paths("InvoiceLine CreditNoteLine"),
        &[
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "UBL-SR-34 Note ",
                    "UBL-SR-35 OrderLineReference/LineID ",
                    "UBL-SR-36 InvoicePeriod ",
                    "UBL-SR-37 Price/AllowanceCharge/Amount ",
                    "UBL-SR-50 Item/Description ",
                    "UBL-SR-52 DocumentReference",
                ),
            ),
            Rules(ExactlyOnce, Error, "UBL-SR-48 Item/ClassifiedTaxCategory"),
        ],
    ),
    Group::new(
        Paths("PayeeParty"),
        &[
            Rules(
                AtMostOnce,
                Error,
                concat!(
                    "UBL-SR-19 PartyName/Name ",
                    "UBL-SR-21 PartyLegalEntity/CompanyID",
                ),
            ),
            // A bank assigned creditor identifier does not count.
            Rules(
                AtMostOnceWhere(is_not_sepa),
                Error,
                "UBL-SR-20 PartyIdentification/ID",
            ),
            Custom(payee),
        ],
    ),
    Group::new(
        Paths("PaymentMeans"),
        &[Rules(
            AtMostOnce,
            Error,
            concat!(
                "UBL-SR-26 PaymentID ",
                "UBL-SR-27 PaymentMeansCode ",
                "UBL-SR-28 PaymentMandate/ID",
            ),
        )],
    ),
    // Both elements have at most one identifier (XSD).
    Group::new(
        Paths("PayeeFinancialAccount/FinancialInstitutionBranch"),
        &[Rules(Required, Since1_3_17, "UBL-SR-58 ID")],
    ),
    Group::new(
        Paths("PaymentMeans/PayeeFinancialAccount"),
        &[Rules(Required, Since1_3_17, "UBL-SR-59 ID")],
    ),
    Group::new(
        Paths("BillingReference"),
        &[
            Rules(AtMostOnce, Error, "UBL-SR-06 InvoiceDocumentReference"),
            Rules(Required, Error, "UBL-SR-07 InvoiceDocumentReference/ID"),
        ],
    ),
    Group::new(
        Paths("TaxRepresentativeParty"),
        &[Rules(
            AtMostOnce,
            Error,
            concat!(
                "UBL-SR-22 PartyName/Name ",
                "UBL-SR-23 PartyTaxScheme/CompanyID",
            ),
        )],
    ),
    Group::new(
        Paths("TaxSubtotal"),
        &[Rules(
            AtMostOnce,
            Error,
            "UBL-SR-32 TaxCategory/TaxExemptionReason",
        )],
    ),
];

/// The rules of the whole document: UBL-SR-29, UBL-CR-646 of XRechnung,
/// and UBL-DT-08 to 28 once per attribute.
fn document(run: &mut Run<'_, '_, '_, '_>, root: Node<'_, '_>) {
    let second_creditor = root
        .descendants()
        .filter(|node| ends_with(*node, "PartyIdentification/ID") && is_sepa(*node))
        .nth(1);
    if let Some(id) = second_creditor {
        run.error(
            "UBL-SR-29",
            id,
            "Only one bank assigned creditor identifier (SEPA) is allowed.",
        );
    }
    // The extension of XRechnung allows sub-invoice lines.
    if run.xrechnung
        && !run.extension
        && let Some(line) = nth(root, "InvoiceLine/SubInvoiceLine", 0)
    {
        run.error(
            "UBL-CR-646",
            line,
            "XRechnung does not allow sub-invoice lines.",
        );
    }
    let mut reported = Vec::new();
    for element in root.descendants() {
        for attribute in element.attributes() {
            // The name of a payment means is the payment means text (BT-82).
            if attribute.namespace().is_some()
                || (attribute.name() == "name" && is(element, "PaymentMeansCode"))
            {
                continue;
            }
            if let Some((rule, name)) =
                pairs(UNUSED_ATTRIBUTES).find(|(_, name)| *name == attribute.name())
                && !reported.contains(&rule)
            {
                reported.push(rule);
                let message = text(&["The attribute ", name, " is not used in EN 16931."]);
                run.report(rule, Severity::Warning, element, message);
            }
        }
    }
}

/// UBL-SR-42: the seller has at most two tax schemes.
fn supplier(run: &mut Run<'_, '_, '_, '_>, party: Node<'_, '_>) {
    if let Some(third) = nth(party, "PartyTaxScheme", 2) {
        run.error(
            "UBL-SR-42",
            third,
            "PartyTaxScheme may occur at most twice here.",
        );
    }
}

/// True for a tax scheme of VAT, its case ignored as the rules ignore it.
fn is_vat(scheme: Node<'_, '_>) -> bool {
    nth_where(scheme, "TaxScheme/ID", 0, is_vat_code).is_some()
}

fn is_vat_code(id: Node<'_, '_>) -> bool {
    id.own_text().eq_ignore_ascii_case("VAT")
}

/// UBL-SR-43: only an invoiced object, or a tender or lot reference of a
/// credit note, has a document type code or an identifier scheme.
fn document_type(run: &mut Run<'_, '_, '_, '_>, reference: Node<'_, '_>) {
    let credit_note = run.root.tag_name().name() == "CreditNote";
    let typed = nth(reference, "DocumentTypeCode", 0).is_some()
        || nth(reference, "ID/@schemeID", 0).is_some();
    if typed
        && !is_invoiced_object(reference)
        && !(credit_note && has_text(reference, "DocumentTypeCode", &["50"]))
    {
        run.error(
            "UBL-SR-43",
            reference,
            "Only an invoiced object (130) or a credit note's tender reference (50) has a type code or scheme.",
        );
    }
}

/// UBL-DT-01: an amount has at most two decimals.
fn decimals(run: &mut Run<'_, '_, '_, '_>, amount: Node<'_, '_>) {
    let text = amount.own_text();
    if text
        .split_once('.')
        .is_some_and(|(_, fraction)| fraction.chars().nth(2).is_some())
    {
        run.error(
            "UBL-DT-01",
            amount,
            "An amount may have at most two decimals.",
        );
    }
}

/// UBL-SR-19 to 21: the payee has a name other than the seller's legal
/// name.
fn payee(run: &mut Run<'_, '_, '_, '_>, payee: Node<'_, '_>) {
    // XPath compares the sequences of names: some pair has to differ. Each
    // sequence is read once: with two different legal names any payee name
    // differs from one, with one it has to differ from that.
    let legal = "AccountingSupplierParty/Party/PartyLegalEntity/RegistrationName";
    let mut distinct = false;
    if let Some(parent) = payee.parent() {
        let mut first = None;
        let mut several = false;
        each(parent, legal, &mut |seller| {
            let name = seller.own_text();
            match &first {
                None => first = Some(name),
                Some(first) => several = *first != name,
            }
            several
        });
        if let Some(first) = first {
            each(payee, "PartyName/Name", &mut |name| {
                distinct = several || name.own_text() != first;
                distinct
            });
        }
    }
    if !distinct {
        for rule in ["UBL-SR-19", "UBL-SR-20", "UBL-SR-21"] {
            run.error(
                rule,
                payee,
                "The payee needs a name other than the seller's legal name.",
            );
        }
    }
}

/// True for a bank assigned creditor identifier, the case of its scheme
/// ignored as the rules ignore it.
fn is_sepa(id: Node<'_, '_>) -> bool {
    attribute(id, "schemeID").is_some_and(|scheme| scheme.eq_ignore_ascii_case("SEPA"))
}

fn is_not_sepa(id: Node<'_, '_>) -> bool {
    !is_sepa(id)
}

fn is_invoiced_object(reference: Node<'_, '_>) -> bool {
    has_text(reference, "DocumentTypeCode", &["130"])
}

fn in_invoiced_object(id: Node<'_, '_>) -> bool {
    id.parent().is_some_and(is_invoiced_object)
}

fn in_vat_scheme(id: Node<'_, '_>) -> bool {
    id.parent().is_some_and(is_vat)
}

fn in_other_scheme(id: Node<'_, '_>) -> bool {
    !in_vat_scheme(id)
}

fn is_other_document(reference: Node<'_, '_>) -> bool {
    !is_invoiced_object(reference)
}

/// True for an amount whose decimals UBL-DT-01 limits: not a price, nor
/// in a price with an allowance.
fn is_plain_amount(amount: Node<'_, '_>) -> bool {
    !amount.tag_name().name().ends_with("PriceAmount")
        && !amount
            .ancestors()
            .any(|ancestor| is(ancestor, "Price") && nth(ancestor, "AllowanceCharge", 0).is_some())
}

fn is_allowance(charge: Node<'_, '_>) -> bool {
    has_value(charge, "cbc:ChargeIndicator", "false")
        || has_value(charge, "cbc:ChargeIndicator", "0")
}

fn is_charge(charge: Node<'_, '_>) -> bool {
    has_value(charge, "cbc:ChargeIndicator", "true")
        || has_value(charge, "cbc:ChargeIndicator", "1")
}
