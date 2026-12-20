//! The rules on decimals (BR-DEC): amounts have at most two decimals,
//! counted as the XML writes them, trailing zeros included.

use std::fmt::Arguments;

use crate::invoice::model::{AllowanceCharge, Amount, Syntax, Value};
use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::finding::Findings;

use super::{Context, amount, vat};

type Rule = (&'static str, &'static [&'static str; 1]);

/// The rules of the amount and the base amount of allowances (first) and
/// charges (second).
type ChargeRules = [[Rule; 2]; 2];

const DOCUMENT: ChargeRules = [
    [("BR-DEC-01", &["BT-92"]), ("BR-DEC-02", &["BT-93"])],
    [("BR-DEC-05", &["BT-99"]), ("BR-DEC-06", &["BT-100"])],
];

const LINE: ChargeRules = [
    [("BR-DEC-24", &["BT-136"]), ("BR-DEC-25", &["BT-137"])],
    [("BR-DEC-27", &["BT-141"]), ("BR-DEC-28", &["BT-142"])],
];

/// Reports an amount with more than two decimals.
fn digits(
    findings: &mut Findings<'_>,
    (rule, field): Rule,
    label: Arguments<'_>,
    value: Option<&Amount>,
) {
    let Some(value) = value.map(|amount| &amount.value) else {
        return;
    };
    let count = Decimal::fraction_digits(&value.value);
    if count > 2 {
        findings.error(
            rule,
            field,
            &value.location,
            format!(
                "The {label} ({}) has {count} decimals: {}. Use at most 2.",
                field[0], value.value
            ),
        );
    }
}

/// True for a charge, false for an allowance and None for another
/// indicator. CII's rules compare the text `true` or `false`, UBL's the
/// boolean, which `1` and `0` write too.
fn indicator(entry: &AllowanceCharge, cii: bool) -> Option<bool> {
    match entry.charge_indicator.as_ref()?.value.as_str() {
        "true" => Some(true),
        "false" => Some(false),
        "1" if !cii => Some(true),
        "0" if !cii => Some(false),
        _ => None,
    }
}

fn allowances_and_charges<'a>(
    findings: &mut Findings<'_>,
    entries: impl Iterator<Item = &'a AllowanceCharge>,
    cii: bool,
    level: &str,
    rules: ChargeRules,
) {
    for entry in entries {
        let Some(charge) = indicator(entry, cii) else {
            continue;
        };
        let [amount_rule, base_rule] = rules[usize::from(charge)];
        let kind = if charge { "charge" } else { "allowance" };
        digits(
            findings,
            amount_rule,
            format_args!("{level} {kind} amount"),
            entry.amount.as_ref(),
        );
        digits(
            findings,
            base_rule,
            format_args!("{level} {kind} base amount"),
            entry.base_amount.as_ref(),
        );
    }
}

/// True for a total VAT amount in `currency` with at most two decimals of
/// value, as CII's BR-DEC-13 and BR-DEC-15 compare.
fn has_cents(total: &Amount, currency: Option<&Value>) -> bool {
    let same = matches!((&total.currency, currency), (Some(left), Some(right)) if left.value == right.value);
    same && amount(Some(total)).is_some_and(|value| value == value.round(2))
}

pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let invoice = context.invoice;
    let cii = invoice.syntax == Syntax::Cii;
    let totals = &invoice.totals;
    let documents = invoice.allowances.iter().chain(&invoice.charges);
    allowances_and_charges(findings, documents, cii, "document", DOCUMENT);
    let sums: [(Rule, &str, Option<&Amount>); 8] = [
        (
            ("BR-DEC-09", &["BT-106"]),
            "sum of line net amounts",
            totals.line_net_amount.as_ref(),
        ),
        (
            ("BR-DEC-10", &["BT-107"]),
            "sum of allowances",
            totals.allowance_total.as_ref(),
        ),
        (
            ("BR-DEC-11", &["BT-108"]),
            "sum of charges",
            totals.charge_total.as_ref(),
        ),
        (
            ("BR-DEC-12", &["BT-109"]),
            "total without VAT",
            totals.tax_exclusive.as_ref(),
        ),
        (
            ("BR-DEC-14", &["BT-112"]),
            "total with VAT",
            totals.tax_inclusive.as_ref(),
        ),
        (
            ("BR-DEC-16", &["BT-113"]),
            "paid amount",
            totals.prepaid_amount.as_ref(),
        ),
        (
            ("BR-DEC-17", &["BT-114"]),
            "rounding amount",
            totals.rounding_amount.as_ref(),
        ),
        (
            ("BR-DEC-18", &["BT-115"]),
            "amount due",
            totals.payable_amount.as_ref(),
        ),
    ];
    for (rule, label, value) in sums {
        digits(findings, rule, format_args!("{label}"), value);
    }
    if cii {
        // KoSIT's UBL rules for BT-110 and BT-111 compare the currency with a
        // child of the amount, which has none, so they never fail. The CII
        // rules accept the value with trailing zeros, and BR-DEC-13 any total
        // in another currency.
        let tax_totals: Vec<&Amount> = [
            totals.tax_total.as_ref(),
            totals.tax_total_in_tax_currency.as_ref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        let invoice_currency = invoice.currency.as_ref();
        let other_currency = |total: &&Amount| !matches!((&total.currency, invoice_currency), (Some(left), Some(right)) if left.value == right.value);
        if let Some(first) = tax_totals.first()
            && !tax_totals
                .iter()
                .any(|total| other_currency(total) || has_cents(total, invoice_currency))
        {
            findings.error(
                "BR-DEC-13",
                &["BT-110"],
                &first.value.location,
                format!(
                    "The total VAT amount (BT-110) has more than 2 decimals: {}.",
                    first.value.value
                ),
            );
        }
        let tax_currency = invoice.tax_currency.as_ref();
        if let (Some(first), Some(currency)) = (tax_totals.first(), tax_currency)
            && !tax_totals
                .iter()
                .any(|total| has_cents(total, tax_currency))
        {
            findings.error(
                "BR-DEC-15",
                &["BT-111"],
                &first.value.location,
                format!(
                    "The total VAT amount in the accounting currency {} (BT-111) is missing or has more than 2 decimals.",
                    currency.value
                ),
            );
        }
    }
    for breakdown in &invoice.tax_breakdown {
        if cii && breakdown.tax.as_ref().is_some_and(vat::shadowed) {
            continue;
        }
        digits(
            findings,
            ("BR-DEC-19", &["BT-116"]),
            format_args!("VAT category taxable amount"),
            breakdown.taxable_amount.as_ref(),
        );
        digits(
            findings,
            ("BR-DEC-20", &["BT-117"]),
            format_args!("VAT category tax amount"),
            breakdown.tax_amount.as_ref(),
        );
    }
    for line in &invoice.lines {
        digits(
            findings,
            ("BR-DEC-23", &["BT-131"]),
            format_args!("line net amount"),
            line.net_amount.as_ref(),
        );
        let entries = line.allowances.iter().chain(&line.charges);
        allowances_and_charges(findings, entries, cii, "line", LINE);
    }
}
