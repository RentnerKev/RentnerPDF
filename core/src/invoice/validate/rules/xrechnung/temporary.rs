//! The temporary rules of XRechnung 3.0.2 (BR-TMP), which add checks of
//! formats and of repeated elements until EN 16931 covers them.

use super::formats::{has_shape, is_url, normalize};
use super::{CBC, Findings, QDT, Query, Rule, UDT, Xml, error, has_text, named, select, warning};

const BR_TMP_2: Rule = error(
    "BR-TMP-2",
    &["BT-124"],
    "Give the external document location (BT-124) as an absolute URL with a scheme, such as https:.",
);
const BR_TMP_3: Rule = error(
    "BR-TMP-3",
    &["BT-149", "BT-150"],
    "Give the gross and the net price the same base quantity (BT-149) and unit (BT-150).",
);
const BR_TMP_4: Rule = warning(
    "BR-TMP-4",
    &["BT-123"],
    "Give a supporting document one description (BT-123) only.",
);
const BR_TMP_5: Rule = warning(
    "BR-TMP-5",
    &["BT-125"],
    "Give a supporting document one attached document (BT-125) only.",
);
const BR_TMP_6: Rule = warning(
    "BR-TMP-6",
    &[],
    "Write the date as YYYY-MM-DD, without a time zone.",
);
const BR_TMP_7: Rule = warning(
    "BR-TMP-7",
    &[],
    "Write the date as YYYYMMDD with format 102.",
);

/// The dates of UBL that BR-TMP-6 checks.
const UBL_DATES: [&str; 7] = [
    "IssueDate",
    "DueDate",
    "StartDate",
    "EndDate",
    "ActualDeliveryDate",
    "TaxPointDate",
    "PaymentDueDate",
];

pub(super) fn check(xml: &Xml<'_, '_>, findings: &mut Findings<'_>) {
    if !xml.cii {
        for reference in select(
            Some(xml.root),
            "cac:AdditionalDocumentReference/cac:Attachment/cac:ExternalReference",
        ) {
            let uri = reference.first("cbc:URI");
            if !uri.is_some_and(|uri| is_url(&uri.own_text())) {
                BR_TMP_2.at(findings, uri.unwrap_or(reference));
            }
        }
        for date in xml
            .root
            .descendants()
            .filter(|node| UBL_DATES.iter().any(|local| named(*node, CBC, local)))
        {
            if !has_shape(&normalize(&date.own_text()), "9999-99-99") {
                BR_TMP_6.at(findings, date);
            }
        }
        return;
    }
    for document in select(xml.agreement, "ram:AdditionalReferencedDocument") {
        if !has_text(Some(document), "ram:TypeCode", "916") {
            continue;
        }
        // KoSIT does not normalize the URI.
        if let Some(uri) = document.first("ram:URIID")
            && !is_url(&uri.own_text())
        {
            BR_TMP_2.at(findings, uri);
        }
        if document.all("ram:Name").len() > 1 {
            BR_TMP_4.at(findings, document);
        }
        if document.all("ram:AttachmentBinaryObject").len() > 1 {
            BR_TMP_5.at(findings, document);
        }
    }
    for line in &xml.lines {
        let agreement = line.first("ram:SpecifiedLineTradeAgreement");
        let gross = agreement.first("ram:GrossPriceProductTradePrice/ram:BasisQuantity");
        let net = agreement.first("ram:NetPriceProductTradePrice/ram:BasisQuantity");
        if let (Some(gross), Some(net)) = (gross, net) {
            // KoSIT compares the quantities as text.
            let units = (gross.attribute("unitCode"), net.attribute("unitCode"));
            let same_unit = !matches!(units, (Some(left), Some(right)) if left != right);
            if gross.own_text() != net.own_text() || !same_unit {
                BR_TMP_3.at(findings, net);
            }
        }
    }
    for date in xml.root.descendants().filter(|node| {
        named(*node, UDT, "DateTimeString")
            || named(*node, QDT, "DateTimeString")
            || named(*node, UDT, "DateString")
    }) {
        let format = date.attribute("format").map(normalize);
        if format.as_deref() != Some("102") || !has_shape(&normalize(&date.own_text()), "99999999")
        {
            BR_TMP_7.at(findings, date);
        }
    }
}
