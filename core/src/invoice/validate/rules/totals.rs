//! The calculation rules of the document totals (BR-CO-10 to BR-CO-17) in
//! exact decimal arithmetic. Where the CEN validation artefacts 1.3.16
//! round, sums are rounded to two decimals as XPath's `round()` does; the
//! variants of CII and UBL follow the KoSIT Validator.

use crate::invoice::model::{Amount, Location, Syntax, Tax, Value};
use crate::invoice::query::{Query, attribute_value};
use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::finding::{Findings, Severity};
use crate::xml::Node;

use super::{Context, amount, number, text, vat};

const ONE: Decimal = Decimal::integer(1);

/// True for a tax of the scheme VAT: the type code of CII or the tax
/// scheme of UBL, in any case.
pub(super) fn is_vat(tax: &Tax) -> bool {
    tax.scheme
        .as_ref()
        .is_some_and(|scheme| scheme.value.eq_ignore_ascii_case("VAT"))
}

/// The sum of the amounts that are numbers; None when it does not fit.
pub(super) fn sum<'a>(amounts: impl IntoIterator<Item = Option<&'a Amount>>) -> Option<Decimal> {
    Decimal::sum(amounts.into_iter().filter_map(amount))
}

/// True when the values differ by less than one, or by one at most when
/// `inclusive`: the tolerance of several rules.
pub(super) fn near(left: Decimal, right: Decimal, inclusive: bool) -> bool {
    left.checked_sub(right).is_some_and(|difference| {
        let difference = difference.abs();
        difference < ONE || inclusive && difference == ONE
    })
}

/// The tax of a VAT breakdown: `rate` percent of the absolute taxable
/// amount, rounded to two decimals.
pub(super) fn computed_tax(basis: Decimal, rate: Decimal) -> Option<Decimal> {
    Some(basis.abs().checked_mul(rate.shifted_right(2))?.round(2))
}

/// A value as the XML writes it, or `missing`.
pub(super) fn shown(value: Option<&Value>) -> &str {
    text(value).unwrap_or("missing")
}

/// The message of a VAT category tax amount (BT-117) that is not the
/// computed tax.
pub(super) fn tax_message(tax: Option<&Value>, rate: Decimal, basis: Decimal) -> String {
    let expected = computed_tax(basis, rate).unwrap_or(Decimal::ZERO);
    format!(
        "The VAT category tax amount (BT-117) is {}, but {rate} % of {} rounds to {}.",
        shown(tax),
        basis.padded(2),
        expected.padded(2)
    )
}

/// Reports that an amount is not the `expected` result of `how`.
#[allow(clippy::too_many_arguments, reason = "one call per rule")]
fn mismatch(
    findings: &mut Findings<'_>,
    rule: &'static str,
    fields: &'static [&'static str],
    value: Option<&Amount>,
    fallback: &Location,
    label: &str,
    how: &str,
    expected: Option<Decimal>,
) {
    let value = value.map(|amount| &amount.value);
    let location = value.map_or(fallback, |value| &value.location);
    let message = mismatch_message(shown(value), label, how, expected);
    findings.error(rule, fields, location, message);
}

/// A computed amount with at least two decimals for messages, `unknown`
/// for one that has more digits than a decimal keeps.
pub(super) fn shown_sum(sum: Option<Decimal>) -> String {
    sum.map_or_else(|| "unknown".to_owned(), |sum| sum.padded(2).to_string())
}

/// The message of an amount, as `shown`, that is not the `expected` result
/// of `how`.
fn mismatch_message(shown: &str, label: &str, how: &str, expected: Option<Decimal>) -> String {
    format!("{label} is {shown}, but {how} {}.", shown_sum(expected))
}

/// The total VAT amounts of the XML (BT-110 and BT-111): the elements of CII
/// or the `cac:TaxTotal` of UBL. The reader keeps two of them; the rules
/// check all.
pub(super) fn tax_totals_of<'a, 'input>(context: &Context<'a, 'input>) -> Vec<Node<'a, 'input>> {
    if context.invoice.syntax == Syntax::Cii {
        context.root.all(concat!(
            "rsm:SupplyChainTradeTransaction/ram:ApplicableHeaderTradeSettlement/",
            "ram:SpecifiedTradeSettlementHeaderMonetarySummation/ram:TaxTotalAmount"
        ))
    } else {
        context.root.all("cac:TaxTotal")
    }
}

/// True for an amount element whose currency is `currency`.
pub(super) fn has_currency(amount: Option<Node<'_, '_>>, currency: Option<&Value>) -> bool {
    matches!((attribute_value(amount, "currencyID"), currency), (Some(left), Some(right)) if left == right.value)
}

/// The decimal of an element, None for other text.
pub(super) fn decimal_of(element: Option<Node<'_, '_>>) -> Option<Decimal> {
    Decimal::parse(&element?.own_text())
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let invoice = context.invoice;
    let tax_totals = tax_totals_of(context);
    let cii = invoice.syntax == Syntax::Cii;
    let totals = &invoice.totals;
    let root = &invoice.location;
    let rounded = |value: Option<Decimal>| value.map(|value| value.round(2));
    let line_total = amount(totals.line_net_amount.as_ref());

    let lines = rounded(sum(invoice
        .lines
        .iter()
        .map(|line| line.net_amount.as_ref())));
    if lines.is_none() || line_total != lines {
        mismatch(
            findings,
            "BR-CO-10",
            &["BT-106", "BT-131"],
            totals.line_net_amount.as_ref(),
            root,
            "The sum of line net amounts (BT-106)",
            "the line net amounts (BT-131) add up to",
            lines,
        );
    }

    let sums: [(_, &'static [&'static str], _, _, _, _); 2] = [
        (
            "BR-CO-11",
            &["BT-107", "BT-92"],
            &invoice.allowances,
            totals.allowance_total.as_ref(),
            "The sum of allowances (BT-107)",
            "the document allowances (BT-92) add up to",
        ),
        (
            "BR-CO-12",
            &["BT-108", "BT-99"],
            &invoice.charges,
            totals.charge_total.as_ref(),
            "The sum of charges (BT-108)",
            "the document charges (BT-99) add up to",
        ),
    ];
    for (rule, fields, entries, total, label, how) in sums {
        let expected = rounded(sum(entries.iter().map(|entry| entry.amount.as_ref())));
        let equal = expected.is_some() && amount(total) == expected;
        if (entries.is_empty() && total.is_none()) || equal {
            continue;
        }
        mismatch(findings, rule, fields, total, root, label, how, expected);
    }

    // BR-CO-13: absent sums of allowances and charges count as zero; in
    // UBL the total equals the line net amounts unrounded without both.
    let net = line_total.and_then(|lines| {
        lines
            .checked_sub(amount(totals.allowance_total.as_ref()).unwrap_or(Decimal::ZERO))?
            .checked_add(amount(totals.charge_total.as_ref()).unwrap_or(Decimal::ZERO))
    });
    let unrounded = !cii && totals.allowance_total.is_none() && totals.charge_total.is_none();
    let net = if unrounded { net } else { rounded(net) };
    let tax_exclusive = amount(totals.tax_exclusive.as_ref());
    if net.is_none() || tax_exclusive != net {
        mismatch(
            findings,
            "BR-CO-13",
            &["BT-109", "BT-106", "BT-107", "BT-108"],
            totals.tax_exclusive.as_ref(),
            root,
            "The total without VAT (BT-109)",
            "BT-106 - BT-107 + BT-108 is",
            net,
        );
    }

    // BR-CO-14: CII checks each total VAT amount in the invoice currency
    // against the breakdowns, UBL each `cac:TaxTotal` with subtotals
    // against its own.
    let breakdown_tax = rounded(sum(invoice
        .tax_breakdown
        .iter()
        .map(|breakdown| breakdown.tax_amount.as_ref())));
    for &total in &tax_totals {
        let (element, expected) = if cii {
            if !has_currency(Some(total), invoice.currency.as_ref()) {
                continue;
            }
            (Some(total), breakdown_tax)
        } else {
            let subtotals = total.all("cac:TaxSubtotal");
            if subtotals.is_empty() {
                continue;
            }
            let amounts = subtotals
                .iter()
                .filter_map(|subtotal| decimal_of(subtotal.first("cbc:TaxAmount")));
            (total.first("cbc:TaxAmount"), rounded(Decimal::sum(amounts)))
        };
        if expected.is_none() || decimal_of(element) != expected {
            let text = element.map(|element| element.own_text());
            let shown = text
                .as_deref()
                .map(str::trim_ascii)
                .filter(|text| !text.is_empty());
            let message = mismatch_message(
                shown.unwrap_or("missing"),
                "The total VAT amount (BT-110)",
                "the VAT category tax amounts (BT-117) add up to",
                expected,
            );
            findings.push_at(
                "BR-CO-14",
                Severity::Error,
                &["BT-110", "BT-117"],
                element.unwrap_or(total),
                None,
                message,
            );
        }
    }

    // BR-CO-15: one total VAT amount in the invoice currency; CII also
    // accepts a total with VAT that equals the total without VAT.
    if invoice.currency.is_some() {
        let in_invoice_currency = tax_totals
            .iter()
            .filter(|&&total| {
                let amount = if cii {
                    Some(total)
                } else {
                    total.first("cbc:TaxAmount")
                };
                has_currency(amount, invoice.currency.as_ref())
            })
            .count();
        let grand = amount(totals.tax_inclusive.as_ref());
        // With one total in the invoice currency, the reader keeps it first.
        let expected = totals
            .tax_total
            .as_ref()
            .filter(|_| in_invoice_currency == 1)
            .and_then(|tax| tax_exclusive.zip(amount(Some(tax))))
            .and_then(|(basis, tax)| basis.checked_add(tax));
        let expected = rounded(expected);
        let valid = grand
            .is_some_and(|grand| Some(grand) == expected || (cii && Some(grand) == tax_exclusive));
        if !valid && in_invoice_currency != 1 {
            findings.error_at(
                "BR-CO-15",
                &["BT-110", "BT-112"],
                totals.tax_total.as_ref().map(|total| &total.value),
                root,
                "The invoice needs exactly one total VAT amount (BT-110) in the invoice currency (BT-5).",
            );
        } else if !valid {
            mismatch(
                findings,
                "BR-CO-15",
                &["BT-112", "BT-109", "BT-110"],
                totals.tax_inclusive.as_ref(),
                root,
                "The total with VAT (BT-112)",
                "BT-109 + BT-110 is",
                expected,
            );
        }
    }

    // BR-CO-16: CII without rounding, UBL rounds each side that has its
    // optional amount.
    let grand = amount(totals.tax_inclusive.as_ref());
    let payable = amount(totals.payable_amount.as_ref());
    let prepaid = amount(totals.prepaid_amount.as_ref()).unwrap_or(Decimal::ZERO);
    let rounding = amount(totals.rounding_amount.as_ref()).unwrap_or(Decimal::ZERO);
    let due = grand.and_then(|grand| grand.checked_sub(prepaid)?.checked_add(rounding));
    let valid = if cii {
        due.is_some() && payable == due
    } else {
        let left = payable.and_then(|payable| match totals.rounding_amount {
            Some(_) => Some(payable.checked_sub(rounding)?.round(2)),
            None => Some(payable),
        });
        let right = grand.and_then(|grand| match totals.prepaid_amount {
            Some(_) => Some(grand.checked_sub(prepaid)?.round(2)),
            None => Some(grand),
        });
        left.is_some() && left == right
    };
    if !valid {
        mismatch(
            findings,
            "BR-CO-16",
            &["BT-115", "BT-112", "BT-113", "BT-114"],
            totals.payable_amount.as_ref(),
            root,
            "The amount due (BT-115)",
            "BT-112 - BT-113 + BT-114 is",
            due,
        );
    }

    // BR-CO-17: at most 1 off in CII, less than 1 in UBL.
    for breakdown in &invoice.tax_breakdown {
        let tax = breakdown.tax.as_ref();
        if cii && tax.is_some_and(vat::shadowed) {
            continue;
        }
        let rate = tax
            .filter(|tax| is_vat(tax))
            .and_then(|tax| number(tax.rate.as_ref()))
            .filter(|rate| !rate.round(0).is_zero());
        let calculated = amount(breakdown.tax_amount.as_ref());
        let basis = amount(breakdown.taxable_amount.as_ref());
        let fallback = &breakdown.location;
        let value = breakdown.tax_amount.as_ref().map(|amount| &amount.value);
        match (rate, basis) {
            (Some(rate), Some(basis)) => {
                let valid = calculated
                    .zip(computed_tax(basis, rate))
                    .is_some_and(|(calculated, expected)| near(calculated.abs(), expected, cii));
                if !valid {
                    findings.error_at(
                        "BR-CO-17",
                        &["BT-117", "BT-116", "BT-119"],
                        value,
                        fallback,
                        tax_message(value, rate, basis),
                    );
                }
            }
            (Some(_), None) => findings.error_at(
                "BR-CO-17",
                &["BT-117", "BT-116", "BT-119"],
                value,
                fallback,
                "The VAT category tax amount (BT-117) needs a taxable amount (BT-116).",
            ),
            (None, _) if !calculated.is_some_and(|calculated| calculated.round(0).is_zero()) => {
                findings.error_at(
                    "BR-CO-17",
                    &["BT-117", "BT-119"],
                    value,
                    fallback,
                    format!(
                        "The VAT category tax amount (BT-117) is {}, but without a VAT rate (BT-119) above 0 % it must round to 0.",
                        shown(value)
                    ),
                );
            }
            (None, _) => {}
        }
    }
}
