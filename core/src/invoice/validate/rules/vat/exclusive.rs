//! Rules of single categories: intra-community supply, not subject to VAT and
//! split payment.

use super::bases::Taxes;
use crate::invoice::model::{Invoice, Location, Syntax, Tax};
use crate::invoice::validate::finding::Findings;
use crate::invoice::validate::rules::totals::{is_vat, shown};
use crate::invoice::validate::rules::{category, present};

/// BR-IC-11 and BR-IC-12: intra-community supplies need the delivery date
/// or period and the country of delivery.
pub(super) fn intra_community(
    invoice: &Invoice,
    cii: bool,
    at: &Location,
    findings: &mut Findings<'_>,
) {
    let delivery = invoice.delivery.as_ref();
    let period = invoice.invoicing_period.as_ref();
    // UBL accepts any element of the invoicing period, the tax point date
    // code (BT-8) too.
    let dated = delivery.is_some_and(|delivery| delivery.date.is_some())
        || period.is_some_and(|period| period.start.is_some() || period.end.is_some())
        || (!cii && invoice.tax_point_date_code.is_some());
    if !dated {
        findings.error(
            "BR-IC-11",
            &["BT-72", "BG-14"],
            at,
            "An intra-community supply (category K) needs the actual delivery date (BT-72) or the invoicing period (BG-14).",
        );
    }
    let country = delivery
        .and_then(|delivery| delivery.address.as_ref())
        .and_then(|address| address.country_code.as_ref());
    if !present(country) {
        findings.error(
            "BR-IC-12",
            &["BT-80"],
            at,
            "An intra-community supply (category K) needs the deliver-to country code (BT-80).",
        );
    }
}

/// The taxes of other categories that BR-O-11 to BR-O-14 report, in the
/// order of the rules.
pub(super) fn excluded_by_o<'a>(cii: bool, taxes: &Taxes<'a>) -> [Option<&'a Tax>; 4] {
    // CII counts the taxes with another code, UBL the taxes of the scheme
    // VAT without the code O.
    let other = |tax: &Tax| match category(Some(tax)) {
        Some(code) if cii => code != "O",
        code => !cii && is_vat(tax) && code != Some("O"),
    };
    let breakdown = taxes
        .breakdowns
        .iter()
        .map(|&(_, tax)| tax)
        .find(|tax| other(tax));
    let [line, allowance, charge] = [0, 1, 2].map(|kind| {
        taxes
            .uses
            .iter()
            .find(|&&(of, tax)| of == kind && other(tax))
            .map(|&(_, tax)| tax)
    });
    // KoSIT's CII rules BR-O-11 and BR-O-12 both check the breakdowns and
    // the lines, BR-O-13 and BR-O-14 the allowances and the charges.
    if cii {
        let taxes = breakdown.or(line);
        let entries = allowance.or(charge);
        [taxes, taxes, entries, entries]
    } else {
        [breakdown, line, allowance, charge]
    }
}

/// BR-O-11 to BR-O-14: an invoice with the category O has no other
/// category.
pub(super) fn not_subject(found: &[Option<&Tax>; 4], findings: &mut Findings<'_>) {
    let rules: [(&str, &'static [&'static str]); 4] = [
        ("BR-O-11", &["BG-23"]),
        ("BR-O-12", &["BT-151"]),
        ("BR-O-13", &["BT-95"]),
        ("BR-O-14", &["BT-102"]),
    ];
    for ((rule, fields), tax) in rules.into_iter().zip(found.iter().copied()) {
        if let Some(tax) = tax {
            findings.error(
                rule,
                fields,
                &tax.location,
                format!(
                    "VAT category O (not subject to VAT) excludes other categories, but this one is {}.",
                    shown(tax.category.as_ref())
                ),
            );
        }
    }
}

/// BR-B-01 and BR-B-02: split payment is Italian and excludes the category
/// S.
pub(super) fn split_payment(invoice: &Invoice, taxes: &Taxes<'_>, findings: &mut Findings<'_>) {
    if taxes.find("B").is_none() {
        return;
    }
    let parties = [
        &invoice.seller,
        &invoice.buyer,
        &invoice.payee,
        &invoice.tax_representative,
    ];
    let addresses = parties
        .into_iter()
        .filter_map(|party| party.as_ref()?.address.as_ref())
        .chain(
            invoice
                .delivery
                .as_ref()
                .and_then(|delivery| delivery.address.as_ref()),
        );
    // The UBL rule reads every country code, those of item origins too.
    let origins = invoice
        .lines
        .iter()
        .filter(|_| invoice.syntax != Syntax::Cii)
        .filter_map(|line| line.item.as_ref()?.origin_country.as_ref());
    let foreign = addresses
        .filter_map(|address| address.country_code.as_ref())
        .chain(origins)
        .find(|country| country.value != "IT");
    if let Some(country) = foreign {
        findings.error(
            "BR-B-01",
            &["BT-40", "BT-55", "BT-118"],
            &country.location,
            format!(
                "VAT category B (split payment) is for Italian invoices only, but the country code is {}.",
                country.value
            ),
        );
    }
    if let Some(standard) = taxes.find("S") {
        findings.error(
            "BR-B-02",
            &["BT-118", "BT-151"],
            &standard.location,
            "VAT category B (split payment) cannot be combined with category S.",
        );
    }
}
