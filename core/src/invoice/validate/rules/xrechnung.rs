//! The rules of XRechnung 3.0.2 in CII and UBL: BR-DE, the temporary rules
//! BR-TMP and the rules of PEPPOL that XRechnung applies
//! (PEPPOL-EN16931-R). They follow the XRechnung specification and, where
//! it leaves details open, the KoSIT Validator with its XRechnung
//! configuration 3.0.2, which compares most texts exactly and some after
//! `normalize-space()`. The rules read the XML, since several of them
//! concern elements that the model leaves out or merges.

mod formats;
mod peppol;
mod temporary;

use std::collections::HashMap;
use std::num::NonZeroU16;

use crate::invoice::model::{Invoice, Location, Syntax};
use crate::invoice::query::{Query, attribute_value};
use crate::invoice::validate::Severity;
use crate::invoice::validate::finding::Findings;
use crate::xml::Node;

use super::{Context, present, text};
use formats::{has_valid_skonto, is_email, is_iban, is_telephone, normalize};

/// A rule with what a finding of it reports.
struct Rule {
    id: &'static str,
    severity: Severity,
    fields: &'static [&'static str],
    message: &'static str,
}

const fn error(id: &'static str, fields: &'static [&'static str], message: &'static str) -> Rule {
    Rule {
        id,
        severity: Severity::Error,
        fields,
        message,
    }
}

const fn warning(id: &'static str, fields: &'static [&'static str], message: &'static str) -> Rule {
    Rule {
        id,
        severity: Severity::Warning,
        fields,
        message,
    }
}

impl Rule {
    /// Reports the rule at an element.
    fn at(&self, findings: &mut Findings<'_>, node: Node<'_, '_>) {
        findings.push_at(
            self.id,
            self.severity,
            self.fields,
            node,
            None,
            self.message,
        );
    }

    fn at_location(&self, findings: &mut Findings<'_>, location: &Location) {
        findings.push(self.id, self.severity, self.fields, location, self.message);
    }
}

const BR_DE_1: Rule = error(
    "BR-DE-1",
    &["BG-16"],
    "Add payment instructions (BG-16) with a payment means type code (BT-81).",
);
const BR_DE_2: Rule = error("BR-DE-2", &["BG-6"], "Add the seller contact (BG-6).");
const BR_DE_3: Rule = error("BR-DE-3", &["BT-37"], "Add the seller city (BT-37).");
const BR_DE_4: Rule = error("BR-DE-4", &["BT-38"], "Add the seller post code (BT-38).");
const BR_DE_5: Rule = error(
    "BR-DE-5",
    &["BT-41"],
    "Add the seller contact point (BT-41), a person or department.",
);
const BR_DE_6: Rule = error(
    "BR-DE-6",
    &["BT-42"],
    "Add the seller contact telephone number (BT-42).",
);
const BR_DE_7: Rule = error(
    "BR-DE-7",
    &["BT-43"],
    "Add the seller contact email address (BT-43).",
);
const BR_DE_8: Rule = error("BR-DE-8", &["BT-52"], "Add the buyer city (BT-52).");
const BR_DE_9: Rule = error("BR-DE-9", &["BT-53"], "Add the buyer post code (BT-53).");
const BR_DE_10: Rule = error("BR-DE-10", &["BT-77"], "Add the deliver-to city (BT-77).");
const BR_DE_11: Rule = error(
    "BR-DE-11",
    &["BT-78"],
    "Add the deliver-to post code (BT-78).",
);
const BR_DE_14: Rule = error(
    "BR-DE-14",
    &["BT-119"],
    "Add the VAT category rate (BT-119) to the VAT breakdown.",
);
const BR_DE_15: Rule = error(
    "BR-DE-15",
    &["BT-10"],
    "Add the buyer reference (BT-10), for public buyers the Leitweg-ID.",
);
const BR_DE_16: Rule = error(
    "BR-DE-16",
    &["BT-31", "BT-32", "BG-11"],
    "Add the seller VAT identifier (BT-31), tax registration identifier (BT-32) or tax representative (BG-11).",
);
const BR_DE_17: Rule = warning(
    "BR-DE-17",
    &["BT-3"],
    "Use an invoice type code (BT-3) of XRechnung: 326, 380, 381, 384, 389, 875, 876 or 877.",
);
const BR_DE_18: Rule = error(
    "BR-DE-18",
    &["BT-20"],
    "Write each Skonto line of the payment terms (BT-20) as #SKONTO#TAGE=n#PROZENT=n.nn# with an optional BASISBETRAG=n.nn#, each ending with a line break.",
);
const BR_DE_19: Rule = warning(
    "BR-DE-19",
    &["BT-84"],
    "Give a valid IBAN as payment account identifier (BT-84) for SEPA credit transfer.",
);
const BR_DE_20: Rule = warning(
    "BR-DE-20",
    &["BT-91"],
    "Give a valid IBAN as debited account identifier (BT-91) for SEPA direct debit.",
);
const BR_DE_21: Rule = warning(
    "BR-DE-21",
    &["BT-24"],
    "Use the specification identifier (BT-24) of XRechnung 3.0.",
);
const BR_DE_22: Rule = error(
    "BR-DE-22",
    &["BT-125"],
    "Give each attached document (BT-125) its own filename.",
);
const BR_DE_23_A: Rule = error(
    "BR-DE-23-a",
    &["BG-17"],
    "Add the credit transfer account (BG-17) for payment means 30 or 58.",
);
const BR_DE_23_B: Rule = error(
    "BR-DE-23-b",
    &["BG-18", "BG-19"],
    "Remove payment card (BG-18) and direct debit (BG-19) data for payment means 30 or 58.",
);
const BR_DE_24_A: Rule = error(
    "BR-DE-24-a",
    &["BG-18"],
    "Add the payment card (BG-18) for payment means 48, 54 or 55.",
);
const BR_DE_24_B: Rule = error(
    "BR-DE-24-b",
    &["BG-17", "BG-19"],
    "Remove credit transfer (BG-17) and direct debit (BG-19) data for payment means 48, 54 or 55.",
);
const BR_DE_25_A: Rule = error(
    "BR-DE-25-a",
    &["BG-19"],
    "Add the direct debit (BG-19) for payment means 59.",
);
const BR_DE_25_B: Rule = error(
    "BR-DE-25-b",
    &["BG-17", "BG-18"],
    "Remove credit transfer (BG-17) and payment card (BG-18) data for payment means 59.",
);
const BR_DE_26: Rule = warning(
    "BR-DE-26",
    &["BG-3"],
    "Add the preceding invoice reference (BG-3) to a corrected invoice (384).",
);
const BR_DE_27: Rule = warning(
    "BR-DE-27",
    &["BT-42"],
    "Give the seller contact telephone number (BT-42) with at least three digits.",
);
const BR_DE_28: Rule = warning(
    "BR-DE-28",
    &["BT-43"],
    "Give the seller contact email address (BT-43) as name@domain without spaces.",
);
const BR_DE_30: Rule = error(
    "BR-DE-30",
    &["BG-19", "BT-90"],
    "Give the direct debit (BG-19) the creditor identifier (BT-90) and a mandate reference (BT-89) or debited account (BT-91).",
);
const BR_DE_31: Rule = error(
    "BR-DE-31",
    &["BG-19", "BT-91"],
    "Give the direct debit (BG-19) the debited account (BT-91) and a mandate reference (BT-89) or creditor identifier (BT-90).",
);

const RAM: &str =
    "urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100";
const UDT: &str = "urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100";
const QDT: &str = "urn:un:unece:uncefact:data:standard:QualifiedDataType:100";
const CAC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2";
const CBC: &str = "urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2";

/// The specification identifier of XRechnung 3.0; the extension and the
/// Clean Vehicles Directive add to it.
const XRECHNUNG: &str = "urn:cen.eu:en16931:2017#compliant#urn:xeinkauf.de:kosit:xrechnung_3.0";

/// The invoice type codes of XRechnung.
const TYPE_CODES: [&str; 8] = ["326", "380", "381", "384", "389", "875", "876", "877"];

/// The VAT categories that need a VAT identifier of the seller.
const VAT_CATEGORIES: [&str; 8] = ["S", "Z", "E", "AE", "K", "G", "L", "M"];

/// The elements that the rules start from; in UBL all of them are the root.
struct Xml<'a, 'input> {
    cii: bool,
    root: Node<'a, 'input>,
    /// CII: the supply chain trade transaction.
    transaction: Option<Node<'a, 'input>>,
    /// CII: the header trade agreement.
    agreement: Option<Node<'a, 'input>>,
    /// CII: the header trade settlement.
    settlement: Option<Node<'a, 'input>>,
    lines: Vec<Node<'a, 'input>>,
    /// The path of the invoiced quantity in a line.
    quantity: &'static str,
}

impl<'a, 'input> Xml<'a, 'input> {
    fn new(context: &Context<'a, 'input>) -> Self {
        let root = context.root;
        let syntax = context.invoice.syntax;
        if syntax == Syntax::Cii {
            let transaction = root.first("rsm:SupplyChainTradeTransaction");
            return Self {
                cii: true,
                root,
                transaction,
                agreement: transaction.first("ram:ApplicableHeaderTradeAgreement"),
                settlement: transaction.first("ram:ApplicableHeaderTradeSettlement"),
                lines: transaction.all("ram:IncludedSupplyChainTradeLineItem"),
                quantity: "ram:SpecifiedLineTradeDelivery/ram:BilledQuantity",
            };
        }
        let credit_note = syntax == Syntax::UblCreditNote;
        Self {
            cii: false,
            root,
            transaction: Some(root),
            agreement: Some(root),
            settlement: Some(root),
            lines: root.all(if credit_note {
                "cac:CreditNoteLine"
            } else {
                "cac:InvoiceLine"
            }),
            quantity: if credit_note {
                "cbc:CreditedQuantity"
            } else {
                "cbc:InvoicedQuantity"
            },
        }
    }

    /// The path of the syntax.
    fn pick(&self, cii: &'static str, ubl: &'static str) -> &'static str {
        if self.cii { cii } else { ubl }
    }
}

/// Every element along the path, through all repeated elements.
fn select<'a, 'input>(from: Option<Node<'a, 'input>>, path: &str) -> Vec<Node<'a, 'input>> {
    path.split('/')
        .fold(from.into_iter().collect(), |nodes: Vec<_>, step| {
            nodes.into_iter().flat_map(|node| node.all(step)).collect()
        })
}

fn exists(from: Option<Node<'_, '_>>, path: &str) -> bool {
    !select(from, path).is_empty()
}

/// True if the element has text other than white space.
fn filled(node: Node<'_, '_>) -> bool {
    !node.own_text().trim_ascii().is_empty()
}

fn any_filled(from: Option<Node<'_, '_>>, path: &str) -> bool {
    select(from, path).into_iter().any(filled)
}

/// True if an element along the path has exactly the text.
fn has_text(from: Option<Node<'_, '_>>, path: &str, expected: &str) -> bool {
    select(from, path)
        .iter()
        .any(|node| node.own_text() == expected)
}

/// The normalized text of the first element along the path, empty without
/// one.
fn normalized(from: Option<Node<'_, '_>>, path: &str) -> String {
    from.first(path)
        .map_or_else(String::new, |node| normalize(&node.own_text()))
}

/// True for an element of the namespace and local name.
fn named(node: Node<'_, '_>, namespace: &str, local: &str) -> bool {
    let name = node.tag_name();
    node.is_element() && name.name() == local && name.namespace() == Some(namespace)
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let xml = Xml::new(context);
    document(&xml, context.invoice, findings);
    skonto(&xml, findings);
    attachments(&xml, findings);
    direct_debit(&xml, findings);
    parties(&xml, findings);
    payment_means(&xml, findings);
    for breakdown in select(
        xml.settlement,
        xml.pick("ram:ApplicableTradeTax", "cac:TaxTotal/cac:TaxSubtotal"),
    ) {
        if !any_filled(
            Some(breakdown),
            xml.pick("ram:RateApplicablePercent", "cac:TaxCategory/cbc:Percent"),
        ) {
            BR_DE_14.at(findings, breakdown);
        }
    }
    temporary::check(&xml, findings);
    peppol::check(&xml, findings);
}

/// The rules on the whole document that the model answers, and BR-DE-16.
fn document(xml: &Xml<'_, '_>, invoice: &Invoice, findings: &mut Findings<'_>) {
    let root = &invoice.location;
    if invoice.payment.means.is_empty() {
        BR_DE_1.at_location(findings, root);
    }
    if !present(invoice.buyer_reference.as_ref()) {
        BR_DE_15.at_location(findings, root);
    }
    if needs_vat_id(xml) && !has_vat_id(xml) {
        BR_DE_16.at_location(findings, root);
    }
    let type_code = text(invoice.type_code.as_ref()).unwrap_or_default();
    let at_type = invoice
        .type_code
        .as_ref()
        .map_or(root, |code| &code.location);
    if !TYPE_CODES.contains(&type_code) {
        BR_DE_17.at_location(findings, at_type);
    }
    let preceding = xml.pick(
        "ram:InvoiceReferencedDocument",
        "cac:BillingReference/cac:InvoiceDocumentReference",
    );
    if type_code == "384" && !exists(xml.settlement, preceding) {
        BR_DE_26.at_location(findings, at_type);
    }
    // KoSIT compares the identifier exactly, without normalizing it. It
    // picks its XRechnung scenario by the same identifier and so never
    // reports this rule. Here identifiers of other XRechnung versions or in
    // other letter cases reach these rules too and get it.
    let ids = select(
        Some(xml.root),
        xml.pick(
            "rsm:ExchangedDocumentContext/ram:GuidelineSpecifiedDocumentContextParameter/ram:ID",
            "cbc:CustomizationID",
        ),
    );
    let known = ids.iter().any(|id| {
        id.own_text().strip_prefix(XRECHNUNG).is_some_and(|rest| {
            matches!(
                rest,
                "" | "#conformant#urn:xeinkauf.de:kosit:extension:xrechnung_3.0"
                    | "#compliant#urn:xeinkauf.de:kosit:xrechnung:cvd_0.9"
            )
        })
    });
    if !known {
        let at = invoice
            .specification_id
            .as_ref()
            .map_or(root, |id| &id.location);
        BR_DE_21.at_location(findings, at);
    }
}

/// True if a line or an allowance or charge has a VAT category that needs
/// a VAT identifier of the seller. As KoSIT does, CII counts a category of
/// an allowance or charge only beside a `ram:CategoryTradeTax` whose whole
/// text is `VAT`, and UBL only for an indicator of exactly `true` or
/// `false`.
fn needs_vat_id(xml: &Xml<'_, '_>) -> bool {
    let listed = |codes: Vec<Node<'_, '_>>| {
        codes
            .iter()
            .any(|code| VAT_CATEGORIES.contains(&&*code.own_text()))
    };
    if xml.cii {
        let line_taxes = select(
            xml.transaction,
            "ram:IncludedSupplyChainTradeLineItem/ram:SpecifiedLineTradeSettlement/ram:ApplicableTradeTax",
        );
        let charge_taxes = select(
            xml.settlement,
            "ram:SpecifiedTradeAllowanceCharge/ram:CategoryTradeTax",
        );
        let categories = |taxes: &[Node<'_, '_>]| {
            listed(
                taxes
                    .iter()
                    .flat_map(|tax| tax.all("ram:CategoryCode"))
                    .collect(),
            )
        };
        let whole_text = |tax: &Node<'_, '_>| {
            tax.descendants()
                .filter_map(|node| node.is_text().then(|| node.text()).flatten())
                .collect::<String>()
        };
        return (line_taxes
            .iter()
            .any(|tax| has_text(Some(*tax), "ram:TypeCode", "VAT"))
            && categories(&line_taxes))
            || (charge_taxes.iter().any(|tax| whole_text(tax) == "VAT")
                && categories(&charge_taxes));
    }
    let charges = xml
        .root
        .all("cac:AllowanceCharge")
        .into_iter()
        .filter(|charge| {
            has_text(Some(*charge), "cbc:ChargeIndicator", "true")
                || has_text(Some(*charge), "cbc:ChargeIndicator", "false")
        });
    listed(
        charges
            .flat_map(|charge| select(Some(charge), "cac:TaxCategory/cbc:ID"))
            .chain(
                xml.lines.iter().flat_map(|line| {
                    select(Some(*line), "cac:Item/cac:ClassifiedTaxCategory/cbc:ID")
                }),
            )
            .collect(),
    )
}

/// True if the seller has a VAT identifier, a tax registration identifier
/// or a tax representative.
fn has_vat_id(xml: &Xml<'_, '_>) -> bool {
    if xml.cii {
        return select(
            xml.agreement,
            "ram:SellerTradeParty/ram:SpecifiedTaxRegistration/ram:ID",
        )
        .into_iter()
        .any(|id| {
            matches!(attribute_value(Some(id), "schemeID"), Some("VA" | "FC")) && filled(id)
        }) || exists(xml.agreement, "ram:SellerTaxRepresentativeTradeParty");
    }
    exists(Some(xml.root), "cac:TaxRepresentativeParty")
        || any_filled(
            Some(xml.root),
            "cac:AccountingSupplierParty/cac:Party/cac:PartyTaxScheme/cbc:CompanyID",
        )
}

/// BR-DE-18 on the first note of each payment terms. With several of them
/// KoSIT fails with an error of XPath; the rule checks each one.
fn skonto(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    for terms in select(
        xml.settlement,
        xml.pick("ram:SpecifiedTradePaymentTerms", "cac:PaymentTerms"),
    ) {
        if let Some(note) = terms.first(xml.pick("ram:Description", "cbc:Note"))
            && !has_valid_skonto(&note.own_text())
        {
            BR_DE_18.at(findings, note);
        }
    }
}

/// BR-DE-22: a supporting document must not have the filename of an earlier
/// sibling. In CII it counts every `ram:AdditionalReferencedDocument`.
fn attachments<'a, 'input>(xml: &Xml<'a, 'input>, findings: &mut Findings<'_>) {
    let documents: Vec<_> = if xml.cii {
        xml.root
            .descendants()
            .filter(|node| named(*node, RAM, "AdditionalReferencedDocument"))
            .collect()
    } else {
        xml.root.all("cac:AdditionalDocumentReference")
    };
    let files = xml.pick(
        "ram:AttachmentBinaryObject",
        "cac:Attachment/cbc:EmbeddedDocumentBinaryObject",
    );
    // The parent of the last document with each filename, so that a
    // document looks up its earlier siblings instead of reading them again:
    // siblings follow each other in document order. It is the map type of
    // the reader's sibling counts, so that the module has one copy of its
    // code.
    let mut last: HashMap<(Option<NonZeroU16>, &'a str), u32> = HashMap::new();
    for document in documents {
        let Some(parent) = document.parent() else {
            continue;
        };
        let parent = parent.id().get_usize() as u32;
        let names: Vec<&'a str> = select(Some(document), files)
            .into_iter()
            .filter_map(|file| file.attribute("filename"))
            .collect();
        if names
            .iter()
            .any(|name| *last.entry((None, name)).or_insert(u32::MAX) == parent)
        {
            BR_DE_22.at(findings, document);
        }
        for name in names {
            *last.entry((None, name)).or_insert(parent) = parent;
        }
    }
}

/// BR-DE-30 and BR-DE-31 on the direct debit. In CII the creditor
/// identifier alone needs the mandate reference or the debited account too.
fn direct_debit(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    if xml.cii {
        let Some(settlement) = xml.settlement else {
            return;
        };
        let mandate = exists(
            Some(settlement),
            "ram:SpecifiedTradePaymentTerms/ram:DirectDebitMandateID",
        );
        let creditor = exists(Some(settlement), "ram:CreditorReferenceID");
        let debited = exists(
            Some(settlement),
            "ram:SpecifiedTradeSettlementPaymentMeans/ram:PayerPartyDebtorFinancialAccount/ram:IBANID",
        );
        if !(mandate || creditor || debited) {
            return;
        }
        if !((mandate || debited) && creditor) {
            BR_DE_30.at(findings, settlement);
        }
        if !((mandate || creditor) && debited) {
            BR_DE_31.at(findings, settlement);
        }
        return;
    }
    let root = Some(xml.root);
    let Some(&mandate) = select(root, "cac:PaymentMeans/cac:PaymentMandate").first() else {
        return;
    };
    let sepa = select(
        root,
        "cac:AccountingSupplierParty/cac:Party/cac:PartyIdentification/cbc:ID",
    )
    .into_iter()
    .chain(select(
        root,
        "cac:PayeeParty/cac:PartyIdentification/cbc:ID",
    ))
    .any(|id| id.attribute("schemeID") == Some("SEPA"));
    if !sepa {
        BR_DE_30.at(findings, mandate);
    }
    if !exists(
        root,
        "cac:PaymentMeans/cac:PaymentMandate/cac:PayerFinancialAccount/cbc:ID",
    ) {
        BR_DE_31.at(findings, mandate);
    }
}

/// The postal addresses whose city and post code XRechnung requires: their
/// paths in CII and UBL and the rules for the city and the post code.
const ADDRESSES: [(&str, &str, &Rule, &Rule); 3] = [
    (
        "ram:ApplicableHeaderTradeAgreement/ram:SellerTradeParty/ram:PostalTradeAddress",
        "cac:AccountingSupplierParty/cac:Party/cac:PostalAddress",
        &BR_DE_3,
        &BR_DE_4,
    ),
    (
        "ram:ApplicableHeaderTradeAgreement/ram:BuyerTradeParty/ram:PostalTradeAddress",
        "cac:AccountingCustomerParty/cac:Party/cac:PostalAddress",
        &BR_DE_8,
        &BR_DE_9,
    ),
    (
        "ram:ApplicableHeaderTradeDelivery/ram:ShipToTradeParty/ram:PostalTradeAddress",
        "cac:Delivery/cac:DeliveryLocation/cac:Address",
        &BR_DE_10,
        &BR_DE_11,
    ),
];

/// The addresses and the seller contact.
fn parties(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    for (cii, ubl, city, post_code) in ADDRESSES {
        for address in select(xml.transaction, xml.pick(cii, ubl)) {
            if !any_filled(Some(address), xml.pick("ram:CityName", "cbc:CityName")) {
                city.at(findings, address);
            }
            if !any_filled(
                Some(address),
                xml.pick("ram:PostcodeCode", "cbc:PostalZone"),
            ) {
                post_code.at(findings, address);
            }
        }
    }
    let telephone = xml.pick(
        "ram:TelephoneUniversalCommunication/ram:CompleteNumber",
        "cbc:Telephone",
    );
    let email = xml.pick(
        "ram:EmailURIUniversalCommunication/ram:URIID",
        "cbc:ElectronicMail",
    );
    for seller in select(
        xml.agreement,
        xml.pick("ram:SellerTradeParty", "cac:AccountingSupplierParty"),
    ) {
        let contacts = select(
            Some(seller),
            xml.pick("ram:DefinedTradeContact", "cac:Party/cac:Contact"),
        );
        if contacts.is_empty() {
            BR_DE_2.at(findings, seller);
        }
        for contact in contacts {
            let from = Some(contact);
            let at = |path| contact.first(path).unwrap_or(contact);
            let named = if xml.cii {
                any_filled(from, "ram:PersonName") || any_filled(from, "ram:DepartmentName")
            } else {
                any_filled(from, "cbc:Name")
            };
            if !named {
                BR_DE_5.at(findings, contact);
            }
            if !any_filled(from, telephone) {
                BR_DE_6.at(findings, at(telephone));
            }
            if !any_filled(from, email) {
                BR_DE_7.at(findings, at(email));
            }
            if !is_telephone(&normalized(from, telephone)) {
                BR_DE_27.at(findings, at(telephone));
            }
            if !is_email(&normalized(from, email)) {
                BR_DE_28.at(findings, at(email));
            }
        }
    }
}

/// The payment means groups by type code: BR-DE-19, BR-DE-20 and
/// BR-DE-23 to BR-DE-25. In CII the mandate reference and the creditor
/// identifier count for every payment means.
fn payment_means(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    let p = |cii, ubl| xml.pick(cii, ubl);
    let invoice_debit = xml.cii
        && (exists(
            xml.settlement,
            "ram:SpecifiedTradePaymentTerms/ram:DirectDebitMandateID",
        ) || exists(xml.settlement, "ram:CreditorReferenceID"));
    let payee_iban = p(
        "ram:PayeePartyCreditorFinancialAccount/ram:IBANID",
        "cac:PayeeFinancialAccount/cbc:ID",
    );
    let debited_iban = p(
        "ram:PayerPartyDebtorFinancialAccount/ram:IBANID",
        "cac:PaymentMandate/cac:PayerFinancialAccount/cbc:ID",
    );
    for means in select(
        xml.settlement,
        p(
            "ram:SpecifiedTradeSettlementPaymentMeans",
            "cac:PaymentMeans",
        ),
    ) {
        let has = |path| exists(Some(means), path);
        let iban = |path| {
            means
                .first(path)
                .map(|node| node.own_text())
                .unwrap_or_default()
        };
        let account = has(p(
            "ram:PayeePartyCreditorFinancialAccount",
            "cac:PayeeFinancialAccount",
        ));
        let card = has(p(
            "ram:ApplicableTradeSettlementFinancialCard",
            "cac:CardAccount",
        ));
        let debit = invoice_debit
            || has(p(
                "ram:PayerPartyDebtorFinancialAccount/ram:IBANID",
                "cac:PaymentMandate",
            ));
        match normalized(Some(means), p("ram:TypeCode", "cbc:PaymentMeansCode")).as_str() {
            code @ ("30" | "58") => {
                if !account {
                    BR_DE_23_A.at(findings, means);
                }
                if card || debit {
                    BR_DE_23_B.at(findings, means);
                }
                if code == "58" && !is_iban(&iban(payee_iban)) {
                    BR_DE_19.at(findings, means);
                }
            }
            "48" | "54" | "55" => {
                if !card {
                    BR_DE_24_A.at(findings, means);
                }
                if account || debit {
                    BR_DE_24_B.at(findings, means);
                }
            }
            "59" => {
                if !debit {
                    BR_DE_25_A.at(findings, means);
                }
                let institution = xml.cii
                    && (has("ram:PayeeSpecifiedCreditorFinancialInstitution")
                        || has("ram:PayerSpecifiedDebtorFinancialInstitution"));
                if account || card || institution {
                    BR_DE_25_B.at(findings, means);
                }
                if !is_iban(&iban(debited_iban)) {
                    BR_DE_20.at(findings, means);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::panic, reason = "reads a fixture")]

    use crate::invoice::{Limits, Severity, Source, Validation, validate};

    /// BR-DE-21 has no recorded case: KoSIT picks its XRechnung scenario by
    /// the exact identifier and so never reports the rule.
    #[test]
    fn warns_about_other_specification_identifiers() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fixtures/e-invoices/validation/document-allowance.xrechnung.ubl.xml"
        );
        let xml = std::fs::read_to_string(path)
            .expect("the fixture")
            .replace("kosit:xrechnung_3.0", "kosit:XRechnung_3.0");
        let Validation::Checked(report) = validate(Source::Text(&xml), &Limits::default()) else {
            panic!("an XRechnung invoice");
        };
        let rules: Vec<_> = report
            .findings
            .iter()
            .map(|finding| (finding.rule, finding.severity))
            .collect();
        assert_eq!(rules, [("BR-DE-21", Severity::Warning)]);
    }
}
