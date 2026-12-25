//! The taxes of an invoice and the taxable amounts they add up to.

use std::collections::HashMap;
use std::num::NonZeroU16;

use super::categories::CATEGORIES;
use crate::invoice::model::{AllowanceCharge, Amount, Invoice, Tax, TaxSubtotal};
use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::rules::{amount, category};

pub(super) const LINE: usize = 0;

/// The taxes of an invoice: of the lines (kind 0), the allowances (1) and
/// the charges (2) of the document and of its lines, and of the VAT
/// breakdowns.
pub(super) struct Taxes<'a> {
    pub(super) uses: Vec<(usize, &'a Tax)>,
    pub(super) breakdowns: Vec<(&'a TaxSubtotal, &'a Tax)>,
}

impl<'a> Taxes<'a> {
    pub(super) fn of(invoice: &'a Invoice) -> Self {
        // Plain loops: iterator chains cost the WebAssembly module more.
        let mut uses = Vec::new();
        let mut add = |kind, tax: Option<&'a Tax>| {
            if let Some(tax) = tax {
                uses.push((kind, tax));
            }
        };
        for line in &invoice.lines {
            add(LINE, line.tax.as_ref());
        }
        let mut entries = |allowances: &'a [AllowanceCharge], charges: &'a [AllowanceCharge]| {
            for (kind, list) in [(1, allowances), (2, charges)] {
                for entry in list {
                    add(kind, entry.tax.as_ref());
                }
            }
        };
        entries(&invoice.allowances, &invoice.charges);
        for line in &invoice.lines {
            entries(&line.allowances, &line.charges);
        }
        let mut breakdowns = Vec::new();
        for breakdown in &invoice.tax_breakdown {
            if let Some(tax) = &breakdown.tax {
                breakdowns.push((breakdown, tax));
            }
        }
        Self { uses, breakdowns }
    }

    /// The first tax of the category `code`.
    pub(super) fn find(&self, code: &str) -> Option<&'a Tax> {
        let of_code = |tax: &&Tax| category(Some(tax)) == Some(code);
        let uses = self.uses.iter().map(|&(_, tax)| tax).find(of_code);
        uses.or_else(|| self.breakdowns.iter().map(|&(_, tax)| tax).find(of_code))
    }
}

/// The bases of the rule 08 by keys of text: the index of the category in
/// [`CATEGORIES`] with the kind of key (all rates, a rate of zero or more,
/// a rate below zero), and the digits of the rate. It is the map type of
/// the reader's sibling counts, so that the module has one copy of its
/// code.
type BaseKeys<'a> = HashMap<(Option<NonZeroU16>, &'a str), u32>;

/// What the rule 08 adds up for a key: the line net amounts, the document
/// charges and the document allowances, None once a sum does not fit; and
/// whether a line, allowance or charge of the document or of a line has the
/// key.
#[derive(Clone, Copy)]
pub(super) struct Base {
    pub(super) parts: [Option<Decimal>; 3],
    pub(super) used: bool,
}

const NO_BASE: Base = Base {
    parts: [Some(Decimal::ZERO); 3],
    used: false,
};

/// The bases of the rule 08 by category and rate and by category alone,
/// from one pass over the invoice: each VAT breakdown looks up its own
/// instead of adding up every line again.
pub(super) struct Bases<'a> {
    keys: BaseKeys<'a>,
    bases: Vec<Base>,
}

/// The key of a category of [`CATEGORIES`], for all its rates or for one;
/// None for another category or a rate that is no number.
fn base_key<'a>(code: &str, rate: Option<&'a str>) -> Option<(Option<NonZeroU16>, &'a str)> {
    let index = CATEGORIES
        .iter()
        .position(|category| category.code == code)?;
    let (kind, digits) = match rate {
        None => (0, ""),
        Some(rate) => {
            let (negative, digits) = Decimal::digits(rate)?;
            (1 + usize::from(negative), digits)
        }
    };
    Some((NonZeroU16::new((index * 3 + kind + 1) as u16), digits))
}

impl<'a> Bases<'a> {
    pub(super) fn of(invoice: &'a Invoice, taxes: &Taxes<'a>) -> Self {
        let mut bases = Self {
            keys: HashMap::new(),
            bases: Vec::new(),
        };
        for line in &invoice.lines {
            bases.add(0, line.tax.as_ref(), line.net_amount.as_ref());
        }
        for (part, list) in [(1, &invoice.charges), (2, &invoice.allowances)] {
            for entry in list {
                bases.add(part, entry.tax.as_ref(), entry.amount.as_ref());
            }
        }
        for &(_, tax) in &taxes.uses {
            for index in bases.indices(tax).into_iter().flatten() {
                bases.bases[index].used = true;
            }
        }
        bases
    }

    /// Adds `value` to the part of the tax's bases; as in `totals::sum`, an
    /// amount that is no number does not count.
    fn add(&mut self, part: usize, tax: Option<&'a Tax>, value: Option<&Amount>) {
        if let (Some(tax), Some(value)) = (tax, amount(value)) {
            for index in self.indices(tax).into_iter().flatten() {
                let sum = &mut self.bases[index].parts[part];
                *sum = sum.and_then(|sum| sum.checked_add(value));
            }
        }
    }

    /// The indices of the bases of the tax's category and of its rate,
    /// made on first use.
    fn indices(&mut self, tax: &'a Tax) -> [Option<usize>; 2] {
        let code = category(Some(tax)).unwrap_or_default();
        let rate = tax.rate.as_ref().map(|rate| rate.value.as_str());
        let keys = [
            base_key(code, None),
            rate.and_then(|rate| base_key(code, Some(rate))),
        ];
        keys.map(|key| {
            let next = self.bases.len() as u32;
            let index = *self.keys.entry(key?).or_insert(next);
            if index == next {
                self.bases.push(NO_BASE);
            }
            Some(index as usize)
        })
    }

    /// The bases of a category, for one rate when given.
    pub(super) fn get(&self, code: &str, rate: Option<&str>) -> Base {
        let keys: &HashMap<(Option<NonZeroU16>, &str), u32> = &self.keys;
        base_key(code, rate)
            .and_then(|key| keys.get(&key))
            .and_then(|&index| self.bases.get(index as usize))
            .copied()
            .unwrap_or(NO_BASE)
    }
}
