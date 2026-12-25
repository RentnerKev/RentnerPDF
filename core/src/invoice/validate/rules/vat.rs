//! The rules of the VAT categories: standard rate (BR-S), zero rated
//! (BR-Z), exempt (BR-E), reverse charge (BR-AE), intra-community supply
//! (BR-IC), export outside the EU (BR-G), not subject to VAT (BR-O), IGIC
//! of the Canary Islands (BR-IG), IPSI of Ceuta and Melilla (BR-IP) and
//! split payment (BR-B).
//!
//! The categories share the pattern of their rules 01 to 10, so one check
//! takes the parameters of each category from a table. Where the CEN
//! validation artefacts differ between CII and UBL or between their
//! releases 1.3.16 and 1.3.17, the check follows them, and the comments
//! name the differences.

mod bases;
mod categories;
mod exclusive;

use crate::invoice::model::{Invoice, Location, Party, Syntax, Tax, TaxSubtotal, Value};
use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::finding::Findings;

use super::totals::{computed_tax, is_vat, near, shown, shown_sum, tax_message};
use super::{Context, amount, category, number};
use bases::{Bases, LINE, Taxes};
use categories::{CATEGORIES, Category, Ids, Parties, Rate};
use exclusive::{excluded_by_o, intra_community, not_subject, split_payment};

/// Lines, allowances and charges, as the rules 02 to 04 and 05 to 07 name
/// them.
const PLURALS: [&str; 3] = ["Lines", "Allowances", "Charges"];
const RATES: [&str; 3] = [
    "line VAT rate (BT-152)",
    "allowance VAT rate (BT-96)",
    "charge VAT rate (BT-103)",
];
const RATE_FIELDS: [&[&str]; 3] = [&["BT-152"], &["BT-96"], &["BT-103"]];

/// True for a VAT breakdown of CII that KoSIT's rules of every breakdown
/// skip: Schematron fires one rule per element and pattern, and the rules
/// of the categories L, M and O match these breakdowns first, so BR-CO-17,
/// BR-DEC-19 and BR-DEC-20 do not check them.
pub(super) fn shadowed(tax: &Tax) -> bool {
    matches!(category(Some(tax)), Some("L" | "M" | "O")) && is_vat(tax)
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let invoice = context.invoice;
    let taxes = Taxes::of(invoice);
    let bases = Bases::of(invoice, &taxes);
    for category in &CATEGORIES {
        let ids = category.ids(context.rules.cen(), invoice.syntax == Syntax::Cii);
        check_category(category, ids, invoice, &taxes, &bases, findings);
    }
    split_payment(invoice, &taxes, findings);
}

fn check_category(
    category: &Category,
    ids: &Ids,
    invoice: &Invoice,
    taxes: &Taxes<'_>,
    bases: &Bases<'_>,
    findings: &mut Findings<'_>,
) {
    let cii = invoice.syntax == Syntax::Cii;
    let code = category.code;
    let of_code = |tax: &Tax| super::category(Some(tax)) == Some(code);
    breakdown_count(category, ids[0], invoice, taxes, findings);

    let misfit = misfit(invoice, category.parties);
    let rate = category.rates[usize::from(!cii)];
    let mut reported = [false; 3];
    for &(kind, tax) in &taxes.uses {
        if !of_code(tax) || !is_vat(tax) {
            continue;
        }
        if let Some(location) = misfit
            && !reported[kind]
        {
            reported[kind] = true;
            let (fields, message) = parties_message(category.parties, PLURALS[kind], code);
            findings.error(ids[1 + kind], fields, location, message);
        }
        if !rate_fits(rate, tax.rate.as_ref()) {
            let requirement = match rate {
                Rate::Positive => "above 0 %",
                Rate::Zero => "0 %",
                Rate::NonNegative => "0 % or more",
                Rate::Absent => "absent",
            };
            findings.error_at(
                ids[4 + kind],
                RATE_FIELDS[kind],
                tax.rate.as_ref(),
                &tax.location,
                format!(
                    "The {} of category {code} must be {requirement}, but it is {}.",
                    RATES[kind],
                    shown(tax.rate.as_ref())
                ),
            );
        }
    }

    // Found once for all breakdowns of O, which each report them.
    let excluded = if code == "O" {
        excluded_by_o(cii, taxes)
    } else {
        [None; 4]
    };
    for &(breakdown, tax) in &taxes.breakdowns {
        // The CII rules of the breakdowns of S and Z do not ask for VAT.
        let scheme = is_vat(tax) || (cii && matches!(code, "S" | "Z"));
        if !of_code(tax) || !scheme {
            continue;
        }
        taxable_amount(category, ids[7], invoice, bases, breakdown, tax, findings);
        tax_amount(category, ids[8], cii, breakdown, tax, findings);
        let reason = tax.exemption_reason.as_ref();
        match (category.exempt, reason.or(tax.exemption_reason_code.as_ref())) {
            (true, None) => findings.error(
                ids[9],
                &["BT-120", "BT-121"],
                &tax.location,
                format!(
                    "The VAT breakdown of category {code} needs an exemption reason (BT-120) or its code (BT-121)."
                ),
            ),
            (false, Some(reason)) => findings.error(
                ids[9],
                &["BT-120", "BT-121"],
                &reason.location,
                format!(
                    "The VAT breakdown of category {code} must not have an exemption reason (BT-120) or its code (BT-121)."
                ),
            ),
            _ => {}
        }
        match code {
            "K" => intra_community(invoice, cii, &tax.location, findings),
            "O" => not_subject(&excluded, findings),
            _ => {}
        }
    }
}

/// The rule 01: the VAT breakdowns of a category and its use.
fn breakdown_count(
    category: &Category,
    id: &'static str,
    invoice: &Invoice,
    taxes: &Taxes<'_>,
    findings: &mut Findings<'_>,
) {
    let cii = invoice.syntax == Syntax::Cii;
    let code = category.code;
    // CII counts every scheme, UBL VAT only, except for S.
    let counted =
        |tax: &Tax| super::category(Some(tax)) == Some(code) && (cii || code == "S" || is_vat(tax));
    let (mut lines, mut used, mut first_use) = (0, 0, None);
    for &(kind, tax) in &taxes.uses {
        if counted(tax) {
            used += 1;
            lines += usize::from(kind == LINE);
            first_use = first_use.or(Some(tax));
        }
    }
    let entries = used - lines;
    let mut breakdowns = Vec::new();
    for &(_, tax) in &taxes.breakdowns {
        if counted(tax) {
            breakdowns.push(tax);
        }
    }
    let count = breakdowns.len();
    let fails = match (cii, category.rated) {
        // KoSIT's CII rule accepts two lines, or an allowance and a charge,
        // without a breakdown.
        (true, true) => count == 0 && (lines == 1 || entries == 1),
        // A line without a breakdown of O passes in CII.
        (true, false) if code == "O" => count > 0 && !(count == 1 && used > 0),
        (true, false) => used + count > 0 && !(count == 1 && used > 0),
        (false, true) => (used > 0) != (count > 0),
        // A breakdown without a line passes in UBL.
        (false, false) => used + count > 0 && count != 1,
    };
    if !fails {
        return;
    }
    let (tax, message) = if count == 0 {
        (
            first_use,
            format!(
                "Lines, allowances and charges of VAT category {code} need a VAT breakdown (BG-23) of the category."
            ),
        )
    } else if used == 0 {
        (
            breakdowns.first().copied(),
            format!(
                "The VAT breakdown (BG-23) of category {code} has no line, allowance or charge of the category."
            ),
        )
    } else {
        (
            breakdowns.get(1).copied(),
            format!("VAT category {code} needs exactly one VAT breakdown (BG-23), not {count}."),
        )
    };
    let location = tax.map_or(&invoice.location, |tax| &tax.location);
    findings.error(id, &["BG-23", "BT-118"], location, message);
}

fn vat_id(party: Option<&Party>) -> Option<&Value> {
    party?.vat_id.as_ref()
}

/// Where the identifiers that `parties` needs are missing, or where one is
/// that it forbids; None when the parties fit.
fn misfit(invoice: &Invoice, parties: Parties) -> Option<&Location> {
    let seller = invoice.seller.as_ref();
    let buyer = invoice.buyer.as_ref();
    let representative = vat_id(invoice.tax_representative.as_ref());
    let seller_vat = vat_id(seller).or(representative).is_some();
    let seller_any =
        seller_vat || seller.is_some_and(|seller| seller.tax_registration_id.is_some());
    let buyer_vat = vat_id(buyer).is_some();
    let buyer_any = buyer_vat || buyer.is_some_and(|buyer| buyer.legal_registration_id.is_some());
    let at_seller = Some(seller.map_or(&invoice.location, |seller| &seller.location));
    let at_buyer = Some(buyer.map_or(&invoice.location, |buyer| &buyer.location));
    match parties {
        Parties::Seller | Parties::SellerAndBuyer if !seller_any => at_seller,
        Parties::SellerVat | Parties::SellerVatAndBuyerVat if !seller_vat => at_seller,
        Parties::SellerAndBuyer if !buyer_any => at_buyer,
        Parties::SellerVatAndBuyerVat if !buyer_vat => at_buyer,
        Parties::NoVat => vat_id(seller)
            .or(representative)
            .or(vat_id(buyer))
            .map(|id| &id.location),
        _ => None,
    }
}

/// The fields and the message of the rules 02 to 04.
fn parties_message(
    parties: Parties,
    subject: &str,
    code: &str,
) -> (&'static [&'static str], String) {
    const SELLER: &str = "the seller's VAT identifier (BT-31) or tax registration identifier (BT-32), or the tax representative's VAT identifier (BT-63)";
    const SELLER_VAT: &str =
        "the VAT identifier of the seller (BT-31) or of the tax representative (BT-63)";
    let (fields, seller, buyer): (&'static [&'static str], _, _) = match parties {
        Parties::Seller => (&["BT-31", "BT-32", "BT-63"], SELLER, ""),
        Parties::SellerVat => (&["BT-31", "BT-63"], SELLER_VAT, ""),
        Parties::SellerAndBuyer => (
            &["BT-31", "BT-32", "BT-63", "BT-47", "BT-48"],
            SELLER,
            " and the buyer's VAT identifier (BT-48) or legal registration identifier (BT-47)",
        ),
        Parties::SellerVatAndBuyerVat => (
            &["BT-31", "BT-63", "BT-48"],
            SELLER_VAT,
            " and the buyer's VAT identifier (BT-48)",
        ),
        Parties::NoVat => {
            return (
                &["BT-31", "BT-63", "BT-48"],
                format!(
                    "{subject} of VAT category O must not have a VAT identifier of the seller (BT-31), the tax representative (BT-63) or the buyer (BT-48)."
                ),
            );
        }
    };
    (
        fields,
        format!("{subject} of VAT category {code} need {seller}{buyer}."),
    )
}

fn rate_fits(rate: Rate, value: Option<&Value>) -> bool {
    let number = number(value);
    match rate {
        Rate::Positive => number.is_some_and(|rate| rate > Decimal::ZERO),
        Rate::Zero => number.is_some_and(Decimal::is_zero),
        Rate::NonNegative => number.is_some_and(|rate| !rate.is_negative()),
        Rate::Absent => value.is_none(),
    }
}

/// The rule 08: the taxable amount of a breakdown is the sum of the line
/// net amounts and the document charges less the document allowances of its
/// category, and of its rate for S, L and M.
fn taxable_amount(
    category: &Category,
    id: &'static str,
    invoice: &Invoice,
    bases: &Bases<'_>,
    breakdown: &TaxSubtotal,
    tax: &Tax,
    findings: &mut Findings<'_>,
) {
    let cii = invoice.syntax == Syntax::Cii;
    let code = category.code;
    // The CII rules of L and M read the rate beside the breakdown, where
    // there is none, so they never fail.
    if cii && category.rated && code != "S" {
        return;
    }
    let rate = number(tax.rate.as_ref());
    // The rules check every rate of the breakdown: without one, they pass.
    if category.rated && rate.is_none() {
        return;
    }
    // The lines, allowances and charges of the category, and of the rate
    // for the categories with one.
    let base = bases.get(
        code,
        tax.rate
            .as_ref()
            .filter(|_| category.rated)
            .map(|rate| rate.value.as_str()),
    );
    let rate = rate.filter(|_| category.rated);
    // CII rounds each part to two decimals, UBL does not round.
    let parts = base
        .parts
        .map(|part| part.map(|part| if cii { part.round(2) } else { part }));
    // None when a sum has more digits than a decimal keeps: the rule fails.
    let [lines, charges, allowances] = parts;
    let expected = lines
        .zip(charges)
        .and_then(|(lines, charges)| lines.checked_add(charges)?.checked_sub(allowances?));
    // Exact in CII for S and O and in UBL for the categories with one
    // breakdown; otherwise less than 1 off. KoSIT's UBL rules compute the
    // bounds in floating point, so a difference of exactly 1 may pass there.
    let exact = if cii {
        matches!(code, "S" | "O")
    } else {
        !category.rated
    };
    // UBL needs lines, and for S a line, an allowance or a charge of the
    // rate.
    let used = cii
        || if code == "S" {
            base.used
        } else {
            !invoice.lines.is_empty()
        };
    let actual = amount(breakdown.taxable_amount.as_ref());
    let valid = used
        && actual.zip(expected).is_some_and(|(actual, expected)| {
            if exact {
                actual == expected
            } else {
                near(actual, expected, false)
            }
        });
    if valid {
        return;
    }
    let at = rate.map(|rate| format!(" at {rate} %")).unwrap_or_default();
    let value = breakdown
        .taxable_amount
        .as_ref()
        .map(|amount| &amount.value);
    let message = if used {
        format!(
            "The VAT category taxable amount (BT-116) of category {code}{at} is {}, but the lines, allowances and charges of the category add up to {}.",
            shown(value),
            shown_sum(expected)
        )
    } else {
        format!(
            "The VAT breakdown of category {code}{at} has no line, allowance or charge of the category."
        )
    };
    findings.error_at(
        id,
        &["BT-116", "BG-23"],
        value,
        &breakdown.location,
        message,
    );
}

/// The rule 09: the tax amount of a breakdown.
fn tax_amount(
    category: &Category,
    id: &'static str,
    cii: bool,
    breakdown: &TaxSubtotal,
    tax: &Tax,
    findings: &mut Findings<'_>,
) {
    let code = category.code;
    let value = breakdown.tax_amount.as_ref().map(|amount| &amount.value);
    let actual = amount(breakdown.tax_amount.as_ref());
    if !category.rated {
        if !actual.is_some_and(Decimal::is_zero) {
            findings.error_at(
                id,
                &["BT-117"],
                value,
                &breakdown.location,
                format!(
                    "The VAT category tax amount (BT-117) of category {code} must be 0, but it is {}.",
                    shown(value)
                ),
            );
        }
        return;
    }
    // The CII rules 09 of L and M always pass.
    if cii && code != "S" {
        return;
    }
    let rate = number(tax.rate.as_ref());
    let basis = amount(breakdown.taxable_amount.as_ref());
    let message = match (actual, rate, basis) {
        (Some(actual), Some(rate), Some(basis)) => {
            if computed_tax(basis, rate).is_some_and(|expected| near(actual.abs(), expected, false))
            {
                return;
            }
            tax_message(value, rate, basis)
        }
        (_, Some(rate), Some(basis)) => tax_message(value, rate, basis),
        _ => format!(
            "The VAT category tax amount (BT-117) of category {code} needs a taxable amount (BT-116) and a rate (BT-119)."
        ),
    };
    findings.error_at(
        id,
        &["BT-117", "BT-116", "BT-119"],
        value,
        &breakdown.location,
        message,
    );
}
