//! The code lists of EN 16931 (BR-CL) and the country prefix of VAT
//! identifiers (BR-CO-09). KoSIT checks a code wherever its element occurs
//! in the XML, and each element only by the first rule of the code lists
//! whose context matches it, so these rules walk the XML: the model keeps
//! one trimmed value per business term.

use std::borrow::Cow;

use super::Context;
use crate::invoice::model::Syntax;
use crate::invoice::validate::codes::{self, CodeList};
use crate::invoice::validate::finding::{Findings, Severity};
use crate::invoice::validate::scope::{Cen, RuleSet};
use crate::xml::Node;

const RSM: &str = "urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100";
const RAM: &str =
    "urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100";
const UDT: &str = "urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100";
const CAC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2";
const CBC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2";

/// The white space of XPath's `normalize-space()`.
const SPACE: [char; 4] = [' ', '\t', '\n', '\r'];

/// A rule of the code lists: its identifier, its fields and what the code
/// is, for the message.
struct Rule {
    id: &'static str,
    fields: &'static [&'static str],
    subject: &'static str,
}

const fn rule(id: &'static str, fields: &'static [&'static str], subject: &'static str) -> Rule {
    Rule {
        id,
        fields,
        subject,
    }
}

const INVOICE_TYPE: Rule = rule("BR-CL-01", &["BT-3"], "The invoice type code");
const CREDIT_NOTE_TYPE: Rule = rule("BR-CL-01", &["BT-3"], "The credit note type code");
const CII_AMOUNT_CURRENCY: Rule = rule("BR-CL-03", &["BT-110", "BT-111"], "The currency");
const UBL_AMOUNT_CURRENCY: Rule = rule("BR-CL-03", &[], "The currency of the amount");
const CURRENCY: Rule = rule("BR-CL-04", &["BT-5"], "The invoice currency code");
const TAX_CURRENCY: Rule = rule("BR-CL-05", &["BT-6"], "The VAT accounting currency code");
const TAX_POINT_DATE: Rule = rule("BR-CL-06", &["BT-8"], "The VAT point date code");
const OBJECT_SCHEME: Rule = rule(
    "BR-CL-07",
    &["BT-18-1"],
    "The scheme of the invoiced object identifier",
);
const NOTE_SUBJECT: Rule = rule("BR-CL-08", &["BT-21"], "The invoice note subject code");
const PARTY_SCHEME: Rule = rule(
    "BR-CL-10",
    &["BT-29-1", "BT-46-1", "BT-60-1"],
    "The scheme of the party identifier",
);
const REGISTRATION_SCHEME: Rule = rule(
    "BR-CL-11",
    &["BT-30-1", "BT-47-1", "BT-61-1"],
    "The scheme of the legal registration identifier",
);
const CLASSIFICATION_SCHEME: Rule = rule(
    "BR-CL-13",
    &["BT-158-1"],
    "The scheme of the item classification identifier",
);
const COUNTRY: Rule = rule(
    "BR-CL-14",
    &["BT-40", "BT-55", "BT-69", "BT-80"],
    "The country code",
);
const ORIGIN: Rule = rule("BR-CL-15", &["BT-159"], "The item country of origin");
const PAYMENT_MEANS: Rule = rule("BR-CL-16", &["BT-81"], "The payment means code");
const CII_CATEGORY: Rule = rule("BR-CL-17", &["BT-95", "BT-102"], "The VAT category code");
const UBL_CATEGORY: Rule = rule(
    "BR-CL-17",
    &["BT-95", "BT-102", "BT-118"],
    "The VAT category code",
);
const CII_TRADE_CATEGORY: Rule = rule("BR-CL-18", &["BT-118", "BT-151"], "The VAT category code");
const UBL_LINE_CATEGORY: Rule = rule("BR-CL-18", &["BT-151"], "The VAT category code");
const ALLOWANCE_REASON: Rule = rule(
    "BR-CL-19",
    &["BT-98", "BT-140"],
    "The allowance reason code",
);
const CHARGE_REASON: Rule = rule("BR-CL-20", &["BT-105", "BT-145"], "The charge reason code");
const STANDARD_SCHEME: Rule = rule(
    "BR-CL-21",
    &["BT-157-1"],
    "The scheme of the item standard identifier",
);
const EXEMPTION: Rule = rule("BR-CL-22", &["BT-121"], "The VAT exemption reason code");
const UNIT: Rule = rule("BR-CL-23", &["BT-130", "BT-150"], "The unit code");
const MIME: Rule = rule("BR-CL-24", &["BT-125-1"], "The MIME code of the attachment");
const ENDPOINT_SCHEME: Rule = rule(
    "BR-CL-25",
    &["BT-34-1", "BT-49-1"],
    "The scheme of the electronic address",
);
const LOCATION_SCHEME: Rule = rule(
    "BR-CL-26",
    &["BT-71-1"],
    "The scheme of the deliver-to location identifier",
);

/// How a rule tests its code.
#[derive(Clone, Copy)]
enum Test {
    /// A code of the list, after `normalize-space()`.
    Code(CodeList),
    /// A type code of a UBL invoice: no credit note code but 81, which
    /// KoSIT accepts in invoices too.
    InvoiceType,
    /// A scheme of a UBL party identifier: an ICD, or SEPA in the seller
    /// and the payee.
    PartyScheme { sepa: bool },
    /// A VATEX code in any case. Non-ASCII letters that XPath's
    /// `upper-case()` turns into ASCII ones, such as ı, are not supported.
    Exemption,
    /// A MIME type compared as written.
    Mime,
}

impl Test {
    fn accepts(self, value: &str, cen: Cen) -> bool {
        let code = || value.trim_matches(SPACE);
        // normalize-space() leaves a space in a code with white space inside,
        // and no list has one.
        if !matches!(self, Self::Mime) && code().contains(SPACE) {
            return false;
        }
        let contains = |list, code: &str| codes::contains(list, code, cen);
        match self {
            Self::Code(list) => contains(list, code()),
            Self::InvoiceType => {
                code() == "81"
                    || contains(CodeList::DocumentType, code())
                        && !contains(CodeList::CreditNoteType, code())
            }
            Self::PartyScheme { sepa } => {
                contains(CodeList::Icd, code()) || sepa && code() == "SEPA"
            }
            Self::Exemption => contains(CodeList::Vatex, &code().to_ascii_uppercase()),
            Self::Mime => contains(CodeList::Mime, value),
        }
    }

    /// The list for the message.
    fn list(self) -> CodeList {
        match self {
            Self::Code(list) => list,
            Self::InvoiceType => CodeList::DocumentType,
            Self::PartyScheme { .. } => CodeList::Icd,
            Self::Exemption => CodeList::Vatex,
            Self::Mime => CodeList::Mime,
        }
    }
}

/// What to check on an element.
#[derive(Clone, Copy)]
struct Check {
    rule: &'static Rule,
    test: Test,
    /// The attribute with the code, None for the text of the element.
    attribute: Option<&'static str>,
}

impl Check {
    const fn text(rule: &'static Rule, test: Test) -> Self {
        Self {
            rule,
            test,
            attribute: None,
        }
    }

    const fn attribute(rule: &'static Rule, test: Test, name: &'static str) -> Self {
        Self {
            rule,
            test,
            attribute: Some(name),
        }
    }
}

/// The check of the elements of a local name whose parent has the name in
/// the namespace, or wherever they are for None.
struct Entry {
    name: &'static str,
    parent: Option<(&'static str, &'static str)>,
    check: Check,
}

const fn on(
    name: &'static str,
    parent: Option<(&'static str, &'static str)>,
    check: Check,
) -> Entry {
    Entry {
        name,
        parent,
        check,
    }
}

const fn code(list: CodeList) -> Test {
    Test::Code(list)
}

/// The checks of CII in the order of the CEN rules, after the elements
/// that [`cii`] checks itself.
const CII: &[Entry] = &[
    on(
        "TypeCode",
        Some((RSM, "ExchangedDocument")),
        Check::text(&INVOICE_TYPE, code(CodeList::DocumentType)),
    ),
    on(
        "TaxTotalAmount",
        None,
        Check::attribute(&CII_AMOUNT_CURRENCY, code(CodeList::Currency), "currencyID"),
    ),
    on(
        "InvoiceCurrencyCode",
        None,
        Check::text(&CURRENCY, code(CodeList::Currency)),
    ),
    on(
        "TaxCurrencyCode",
        None,
        Check::text(&TAX_CURRENCY, code(CodeList::Currency)),
    ),
    on(
        "DueDateTypeCode",
        None,
        Check::text(&TAX_POINT_DATE, code(CodeList::DueDate)),
    ),
    on(
        "ReferenceTypeCode",
        None,
        Check::text(&OBJECT_SCHEME, code(CodeList::Reference)),
    ),
    on(
        "SubjectCode",
        None,
        Check::text(&NOTE_SUBJECT, code(CodeList::TextSubject)),
    ),
    on(
        "ClassCode",
        None,
        Check::attribute(&CLASSIFICATION_SCHEME, code(CodeList::ItemType), "listID"),
    ),
    on(
        "CountryID",
        None,
        Check::text(&COUNTRY, code(CodeList::CiiCountry)),
    ),
    on(
        "ID",
        Some((RAM, "OriginTradeCountry")),
        Check::text(&ORIGIN, code(CodeList::CiiCountry)),
    ),
    on(
        "TypeCode",
        Some((RAM, "SpecifiedTradeSettlementPaymentMeans")),
        Check::text(&PAYMENT_MEANS, code(CodeList::PaymentMeans)),
    ),
    on(
        "CategoryCode",
        Some((RAM, "CategoryTradeTax")),
        Check::text(&CII_CATEGORY, code(CodeList::VatCategory)),
    ),
    on(
        "CategoryCode",
        Some((RAM, "ApplicableTradeTax")),
        Check::text(&CII_TRADE_CATEGORY, code(CodeList::VatCategory)),
    ),
    on(
        "ExemptionReasonCode",
        None,
        Check::text(&EXEMPTION, Test::Exemption),
    ),
    on(
        "BasisQuantity",
        None,
        Check::attribute(&UNIT, code(CodeList::Unit), "unitCode"),
    ),
    on(
        "BilledQuantity",
        None,
        Check::attribute(&UNIT, code(CodeList::Unit), "unitCode"),
    ),
    on(
        "AttachmentBinaryObject",
        None,
        Check::attribute(&MIME, Test::Mime, "mimeCode"),
    ),
    on(
        "URIID",
        Some((RAM, "URIUniversalCommunication")),
        Check::attribute(&ENDPOINT_SCHEME, code(CodeList::Eas), "schemeID"),
    ),
];

const UBL_AMOUNT: Check =
    Check::attribute(&UBL_AMOUNT_CURRENCY, code(CodeList::Currency), "currencyID");
const UBL_UNIT: Check = Check::attribute(&UNIT, code(CodeList::Unit), "unitCode");

/// The checks of UBL in the order of the CEN rules, after the elements
/// that [`ubl`] checks itself.
const UBL: &[Entry] = &[
    on(
        "InvoiceTypeCode",
        None,
        Check::text(&INVOICE_TYPE, Test::InvoiceType),
    ),
    on(
        "CreditNoteTypeCode",
        None,
        Check::text(&CREDIT_NOTE_TYPE, code(CodeList::CreditNoteType)),
    ),
    on("Amount", None, UBL_AMOUNT),
    on("BaseAmount", None, UBL_AMOUNT),
    on("PriceAmount", None, UBL_AMOUNT),
    on("TaxAmount", None, UBL_AMOUNT),
    on("TaxableAmount", None, UBL_AMOUNT),
    on("LineExtensionAmount", None, UBL_AMOUNT),
    on("TaxExclusiveAmount", None, UBL_AMOUNT),
    on("TaxInclusiveAmount", None, UBL_AMOUNT),
    on("AllowanceTotalAmount", None, UBL_AMOUNT),
    on("ChargeTotalAmount", None, UBL_AMOUNT),
    on("PrepaidAmount", None, UBL_AMOUNT),
    on("PayableRoundingAmount", None, UBL_AMOUNT),
    on("PayableAmount", None, UBL_AMOUNT),
    on(
        "DocumentCurrencyCode",
        None,
        Check::text(&CURRENCY, code(CodeList::Currency)),
    ),
    on(
        "TaxCurrencyCode",
        None,
        Check::text(&TAX_CURRENCY, code(CodeList::Currency)),
    ),
    on(
        "DescriptionCode",
        Some((CAC, "InvoicePeriod")),
        Check::text(&TAX_POINT_DATE, code(CodeList::TaxPointDate)),
    ),
    on(
        "CompanyID",
        Some((CAC, "PartyLegalEntity")),
        Check::attribute(&REGISTRATION_SCHEME, code(CodeList::Icd), "schemeID"),
    ),
    on(
        "ItemClassificationCode",
        Some((CAC, "CommodityClassification")),
        Check::attribute(&CLASSIFICATION_SCHEME, code(CodeList::ItemType), "listID"),
    ),
    on(
        "IdentificationCode",
        Some((CAC, "Country")),
        Check::text(&COUNTRY, code(CodeList::Country)),
    ),
    on(
        "IdentificationCode",
        Some((CAC, "OriginCountry")),
        Check::text(&ORIGIN, code(CodeList::Country)),
    ),
    on(
        "PaymentMeansCode",
        Some((CAC, "PaymentMeans")),
        Check::text(&PAYMENT_MEANS, code(CodeList::PaymentMeans)),
    ),
    on(
        "ID",
        Some((CAC, "TaxCategory")),
        Check::text(&UBL_CATEGORY, code(CodeList::VatCategory)),
    ),
    on(
        "ID",
        Some((CAC, "ClassifiedTaxCategory")),
        Check::text(&UBL_LINE_CATEGORY, code(CodeList::VatCategory)),
    ),
    on(
        "ID",
        Some((CAC, "StandardItemIdentification")),
        Check::attribute(&STANDARD_SCHEME, code(CodeList::Icd), "schemeID"),
    ),
    on(
        "TaxExemptionReasonCode",
        None,
        Check::text(&EXEMPTION, Test::Exemption),
    ),
    on("InvoicedQuantity", None, UBL_UNIT),
    on("BaseQuantity", None, UBL_UNIT),
    on("CreditedQuantity", None, UBL_UNIT),
    on(
        "EmbeddedDocumentBinaryObject",
        None,
        Check::attribute(&MIME, Test::Mime, "mimeCode"),
    ),
    on(
        "EndpointID",
        None,
        Check::attribute(&ENDPOINT_SCHEME, code(CodeList::Eas), "schemeID"),
    ),
    on(
        "ID",
        Some((CAC, "DeliveryLocation")),
        Check::attribute(&LOCATION_SCHEME, code(CodeList::Icd), "schemeID"),
    ),
];

/// The local name of an element in `namespace`.
fn local<'a>(node: Node<'a, '_>, namespace: &str) -> Option<&'a str> {
    let name = node.tag_name();
    (node.is_element() && name.namespace() == Some(namespace)).then(|| name.name())
}

/// True if the parent of the node has the name in the namespace.
fn under(node: Node<'_, '_>, namespace: &str, name: &str) -> bool {
    node.parent()
        .is_some_and(|parent| local(parent, namespace) == Some(name))
}

/// True if an ancestor of the node has the name in the RAM namespace.
fn within(node: Node<'_, '_>, name: &str) -> bool {
    node.ancestors()
        .skip(1)
        .any(|ancestor| local(ancestor, RAM) == Some(name))
}

/// The first child element of the name.
fn child<'a, 'input>(
    node: Node<'a, 'input>,
    namespace: &str,
    name: &str,
) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| local(*child, namespace) == Some(name))
}

/// The value of an attribute without a namespace.
fn value_of<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value())
}

/// The first check of the table for an element of the local name.
fn find(table: &[Entry], node: Node<'_, '_>, name: &str) -> Option<Check> {
    table
        .iter()
        .find(|entry| {
            entry.name == name
                && entry
                    .parent
                    .is_none_or(|(namespace, parent)| under(node, namespace, parent))
        })
        .map(|entry| entry.check)
}

/// The reason rule of an allowance or a charge by its indicator, as
/// xs:boolean reads it; none for another indicator.
fn reason(indicator: Option<Node<'_, '_>>) -> Option<Check> {
    match indicator?.own_text().trim_matches(SPACE) {
        "false" | "0" => Some(Check::text(
            &ALLOWANCE_REASON,
            code(CodeList::AllowanceReason),
        )),
        "true" | "1" => Some(Check::text(&CHARGE_REASON, code(CodeList::ChargeReason))),
        _ => None,
    }
}

/// The rule that checks an element of CII: the first of the code lists of
/// the CEN rules whose context matches it.
fn cii(node: Node<'_, '_>) -> Option<Check> {
    let name = local(node, RAM)?;
    match name {
        "GlobalID" => {
            let rule =
                if !within(node, "SpecifiedTradeProduct") && !within(node, "ShipToTradeParty") {
                    &PARTY_SCHEME
                } else if under(node, RAM, "SpecifiedTradeProduct") {
                    &STANDARD_SCHEME
                } else if under(node, RAM, "ShipToTradeParty")
                    && node
                        .parent()
                        .is_some_and(|parent| under(parent, RAM, "ApplicableHeaderTradeDelivery"))
                {
                    &LOCATION_SCHEME
                } else {
                    return None;
                };
            Some(Check::attribute(rule, code(CodeList::Icd), "schemeID"))
        }
        // Before BR-CL-15: an identifier of the country of origin with a
        // scheme counts as a registration identifier.
        "ID" if value_of(node, "schemeID").is_some()
            && !within(node, "SpecifiedTaxRegistration") =>
        {
            Some(Check::attribute(
                &REGISTRATION_SCHEME,
                code(CodeList::Icd),
                "schemeID",
            ))
        }
        "ReasonCode" if under(node, RAM, "SpecifiedTradeAllowanceCharge") => reason(
            node.parent()
                .and_then(|parent| child(parent, RAM, "ChargeIndicator"))
                .and_then(|indicator| child(indicator, UDT, "Indicator")),
        ),
        _ => find(CII, node, name),
    }
}

/// The rule that checks an element of UBL: the first of the code lists of
/// the CEN rules whose context matches it.
fn ubl(node: Node<'_, '_>) -> Option<Check> {
    let name = local(node, CBC)?;
    let parent = node.parent();
    match name {
        // The type code compares as written.
        "ID" if (under(node, CAC, "AdditionalDocumentReference")
            || under(node, CAC, "DocumentReference"))
            && parent.is_some_and(|parent| {
                parent.children().any(|child| {
                    local(child, CBC) == Some("DocumentTypeCode") && child.own_text() == "130"
                })
            }) =>
        {
            Some(Check::attribute(
                &OBJECT_SCHEME,
                code(CodeList::Reference),
                "schemeID",
            ))
        }
        "ID" if under(node, CAC, "PartyIdentification") => {
            let sepa = node.ancestors().any(|ancestor| {
                matches!(
                    local(ancestor, CAC),
                    Some("AccountingSupplierParty" | "PayeeParty")
                )
            });
            Some(Check::attribute(
                &PARTY_SCHEME,
                Test::PartyScheme { sepa },
                "schemeID",
            ))
        }
        "AllowanceChargeReasonCode" if under(node, CAC, "AllowanceCharge") => {
            reason(parent.and_then(|parent| child(parent, CBC, "ChargeIndicator")))
        }
        _ => find(UBL, node, name),
    }
}

/// The severities of KoSIT's scenarios: XRechnung lowers BR-CL-21 and
/// BR-CL-23 to warnings, its extension and its CVD variant some rules to
/// information, which the validation does not report.
struct Levels {
    cen: Cen,
    xrechnung: bool,
    extension: bool,
    cvd: bool,
}

impl Levels {
    fn of(context: &Context<'_, '_>) -> Self {
        let xrechnung = context.rules == RuleSet::XRechnung;
        let id = context
            .invoice
            .specification_id
            .as_ref()
            .map(|id| id.value.to_ascii_lowercase())
            .unwrap_or_default();
        Self {
            cen: context.rules.cen(),
            xrechnung,
            extension: xrechnung && id.contains("kosit:extension:xrechnung"),
            cvd: xrechnung && id.contains("xrechnung:cvd"),
        }
    }

    fn severity(&self, rule: &str) -> Option<Severity> {
        if !self.xrechnung {
            return Some(Severity::Error);
        }
        match rule {
            "BR-CL-10" | "BR-CL-11" | "BR-CL-21" | "BR-CL-24" | "BR-CL-25" | "BR-CL-26"
                if self.extension =>
            {
                None
            }
            "BR-CL-13" if self.cvd => None,
            "BR-CL-21" | "BR-CL-23" => Some(Severity::Warning),
            _ => Some(Severity::Error),
        }
    }
}

/// The value in quotes for a message, cut after 40 characters.
fn quoted(value: &str) -> String {
    let value = value.trim_matches(SPACE);
    match value.char_indices().nth(40) {
        Some((end, _)) => format!("\"{}…\"", value.get(..end).unwrap_or_default()),
        None => format!("\"{value}\""),
    }
}

/// The first two characters of a text, what XPath's `substring(., 1, 2)`
/// takes.
fn prefix(text: &str) -> &str {
    let end = text
        .char_indices()
        .nth(2)
        .map_or(text.len(), |(end, _)| end);
    text.get(..end).unwrap_or_default()
}

/// True if `prefix` occurs in the country codes and EL written one after
/// another between spaces. The artefacts 1.3.16 look the prefix of a UBL
/// VAT identifier up so, which accepts a few prefixes that are no codes,
/// such as a space before a first letter of a code or a single character of
/// one.
fn in_country_text(prefix: &str) -> bool {
    let codes = || codes::countries().chain([*b"EL"]);
    match *prefix.as_bytes() {
        [] | [b' '] => true,
        [one] => codes().any(|code| code.contains(&one)),
        [first, second] => codes().any(|code| {
            code == [first, second]
                || first == b' ' && code[0] == second
                || second == b' ' && code[1] == first
        }),
        _ => false,
    }
}

/// The VAT identifier that BR-CO-09 checks on an element, if it is one:
/// in CII an identifier with the scheme VA of a tax registration, in UBL
/// the company identifier of a party tax scheme of VAT. Without a company
/// identifier the artefacts 1.3.17 report the prefix too; here only
/// UBL-SR-53 reports that it is missing.
fn vat_identifier<'a, 'input>(node: Node<'a, 'input>, syntax: Syntax) -> Option<Node<'a, 'input>> {
    if syntax == Syntax::Cii {
        let registration = node.parent().and_then(|parent| local(parent, RAM));
        return (local(node, RAM) == Some("ID")
            && registration == Some("SpecifiedTaxRegistration")
            && value_of(node, "schemeID") == Some("VA"))
        .then_some(node);
    }
    local(node, CAC).filter(|&name| name == "PartyTaxScheme")?;
    let scheme = child(node, CAC, "TaxScheme").and_then(|scheme| child(scheme, CBC, "ID"))?;
    if !scheme
        .own_text()
        .trim_matches(SPACE)
        .eq_ignore_ascii_case("VAT")
    {
        return None;
    }
    child(node, CBC, "CompanyID")
}

/// True if the VAT identifier starts with a country code or EL: its first
/// two characters must be a code, but in UBL of the artefacts 1.3.16 only
/// occur in the list (see [`in_country_text`]). The artefacts 1.3.17 lack
/// EL by mistake: BR-CO-09 allows it for Greece, and so does this check.
fn has_country_prefix(identifier: &str, syntax: Syntax, cen: Cen) -> bool {
    let prefix = prefix(identifier);
    if syntax != Syntax::Cii && cen == Cen::V1_3_16 {
        return in_country_text(prefix);
    }
    prefix.chars().count() == 2
        && (prefix == "EL" || codes::contains(CodeList::CiiCountry, prefix, cen))
}

/// The subject code of a UBL note `#AAA#…`: three characters between its
/// first two number signs.
fn note_subject(note: &str) -> Option<&str> {
    let (_, rest) = note.split_once('#')?;
    let (code, _) = rest.split_once('#')?;
    (code.chars().count() == 3).then_some(code)
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let levels = Levels::of(context);
    let syntax = context.invoice.syntax;
    for node in context.elements() {
        if findings.full() {
            return;
        }
        let check = if syntax == Syntax::Cii {
            cii(node)
        } else {
            ubl(node)
        };
        if let Some(check) = check {
            report(&check, node, &levels, findings);
        }
        if let Some(identifier) = vat_identifier(node, syntax) {
            let value = identifier.own_text();
            if !has_country_prefix(&value, syntax, levels.cen) {
                findings.push_at(
                    "BR-CO-09",
                    Severity::Error,
                    &["BT-31", "BT-48", "BT-63"],
                    identifier,
                    None,
                    format!(
                        "The VAT identifier {} does not start with a country code of ISO 3166-1 alpha-2 or EL for Greece.",
                        quoted(&value)
                    ),
                );
            }
        }
        // UBL keeps the subject code of a note in its text; KoSIT finds a code
        // with a space in the text of its list too, so those pass.
        if syntax != Syntax::Cii
            && local(node, CBC) == Some("Note")
            && node.parent() == Some(context.root)
        {
            let note = node.own_text();
            if let Some(code) = note_subject(&note)
                && !code.contains(' ')
                && !codes::contains(CodeList::UblTextSubject, code, levels.cen)
            {
                findings.push_at(
                    NOTE_SUBJECT.id,
                    Severity::Error,
                    NOTE_SUBJECT.fields,
                    node,
                    None,
                    format!(
                        "{} {} is not in {}.",
                        NOTE_SUBJECT.subject,
                        quoted(code),
                        CodeList::UblTextSubject.name()
                    ),
                );
            }
        }
    }
}

/// Reports the code of an element that its rule does not accept.
fn report(check: &Check, node: Node<'_, '_>, levels: &Levels, findings: &mut Findings<'_>) {
    let value = match check.attribute {
        // Contexts with an attribute apply only where it is.
        Some(name) => match value_of(node, name) {
            Some(value) => Cow::Borrowed(value),
            None => return,
        },
        None => node.own_text(),
    };
    if check.test.accepts(&value, levels.cen) {
        return;
    }
    let Some(severity) = levels.severity(check.rule.id) else {
        return;
    };
    findings.push_at(
        check.rule.id,
        severity,
        check.rule.fields,
        node,
        check.attribute,
        format!(
            "{} {} is not in {}.",
            check.rule.subject,
            quoted(&value),
            check.test.list().name()
        ),
    );
}
