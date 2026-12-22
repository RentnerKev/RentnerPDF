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

use std::collections::HashMap;
use std::num::NonZeroU16;

use crate::invoice::model::{
    AllowanceCharge, Amount, Invoice, Location, Party, Syntax, Tax, TaxSubtotal, Value,
};
use crate::invoice::validate::decimal::Decimal;
use crate::invoice::validate::finding::Findings;
use crate::invoice::validate::scope::Cen;

use super::totals::{computed_tax, is_vat, near, shown, shown_sum, tax_message};
use super::{Context, amount, category, number, present};

/// The party identifiers that lines, allowances and charges of a category
/// need.
#[derive(Clone, Copy)]
enum Parties {
    /// The seller's VAT identifier or tax registration identifier, or the
    /// tax representative's VAT identifier.
    Seller,
    /// The VAT identifier of the seller or of the tax representative.
    SellerVat,
    /// [`Parties::Seller`] and the buyer's VAT identifier or legal
    /// registration identifier.
    SellerAndBuyer,
    /// [`Parties::SellerVat`] and the buyer's VAT identifier.
    SellerVatAndBuyerVat,
    /// None of the VAT identifiers of the seller, the tax representative and
    /// the buyer.
    NoVat,
}

/// The VAT rate of the lines, allowances and charges of a category.
#[derive(Clone, Copy)]
enum Rate {
    Positive,
    Zero,
    NonNegative,
    Absent,
}

/// The identifiers of the rules 01 to 10 of a category.
type Ids = [&'static str; 10];

struct Category {
    code: &'static str,
    ids: Ids,
    parties: Parties,
    /// The rate in CII and in UBL.
    rates: [Rate; 2],
    /// Breakdowns by rate with a computed tax amount (S, L and M); the
    /// others have one breakdown with a tax amount of zero.
    rated: bool,
    /// The breakdown needs an exemption reason; else it must not have one.
    exempt: bool,
}

macro_rules! ids {
    ($prefix:literal) => {
        [
            concat!($prefix, "01"),
            concat!($prefix, "02"),
            concat!($prefix, "03"),
            concat!($prefix, "04"),
            concat!($prefix, "05"),
            concat!($prefix, "06"),
            concat!($prefix, "07"),
            concat!($prefix, "08"),
            concat!($prefix, "09"),
            concat!($prefix, "10"),
        ]
    };
}

const IGIC: Ids = ids!("BR-IG-");
const IPSI: Ids = ids!("BR-IP-");
const IGIC_1_3_16: Ids = ids!("BR-AF-");
const IPSI_1_3_16: Ids = ids!("BR-AG-");

impl Category {
    /// The identifiers of the rules in a release of the artefacts.
    fn ids(&'static self, cen: Cen, cii: bool) -> &'static Ids {
        match (self.code, cen) {
            ("L", Cen::V1_3_16) => &IGIC_1_3_16,
            ("M", Cen::V1_3_16) => &IPSI_1_3_16,
            // The CII artefacts 1.3.17 name the rules of the two categories
            // the other way round.
            ("L", Cen::V1_3_17) if cii => &IPSI,
            ("M", Cen::V1_3_17) if cii => &IGIC,
            _ => &self.ids,
        }
    }
}

static CATEGORIES: [Category; 9] = [
    Category {
        code: "S",
        ids: ids!("BR-S-"),
        parties: Parties::Seller,
        rates: [Rate::Positive; 2],
        rated: true,
        exempt: false,
    },
    Category {
        code: "Z",
        ids: ids!("BR-Z-"),
        parties: Parties::Seller,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: false,
    },
    Category {
        code: "E",
        ids: ids!("BR-E-"),
        parties: Parties::Seller,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "AE",
        ids: ids!("BR-AE-"),
        parties: Parties::SellerAndBuyer,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "K",
        ids: ids!("BR-IC-"),
        parties: Parties::SellerVatAndBuyerVat,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "G",
        ids: ids!("BR-G-"),
        parties: Parties::SellerVat,
        rates: [Rate::Zero; 2],
        rated: false,
        exempt: true,
    },
    Category {
        code: "O",
        ids: ids!("BR-O-"),
        parties: Parties::NoVat,
        rates: [Rate::Absent; 2],
        rated: false,
        exempt: true,
    },
    // The CII rules want a positive IGIC rate, the UBL rules accept 0.
    Category {
        code: "L",
        ids: IGIC,
        parties: Parties::Seller,
        rates: [Rate::Positive, Rate::NonNegative],
        rated: true,
        exempt: false,
    },
    Category {
        code: "M",
        ids: IPSI,
        parties: Parties::Seller,
        rates: [Rate::NonNegative; 2],
        rated: true,
        exempt: false,
    },
];

const LINE: usize = 0;
/// Lines, allowances and charges, as the rules 02 to 04 and 05 to 07 name
/// them.
const PLURALS: [&str; 3] = ["Lines", "Allowances", "Charges"];
const RATES: [&str; 3] = [
    "line VAT rate (BT-152)",
    "allowance VAT rate (BT-96)",
    "charge VAT rate (BT-103)",
];
const RATE_FIELDS: [&[&str]; 3] = [&["BT-152"], &["BT-96"], &["BT-103"]];

/// The taxes of an invoice: of the lines (kind 0), the allowances (1) and
/// the charges (2) of the document and of its lines, and of the VAT
/// breakdowns.
struct Taxes<'a> {
    uses: Vec<(usize, &'a Tax)>,
    breakdowns: Vec<(&'a TaxSubtotal, &'a Tax)>,
}

impl<'a> Taxes<'a> {
    fn of(invoice: &'a Invoice) -> Self {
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
    fn find(&self, code: &str) -> Option<&'a Tax> {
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
struct Base {
    parts: [Option<Decimal>; 3],
    used: bool,
}

const NO_BASE: Base = Base {
    parts: [Some(Decimal::ZERO); 3],
    used: false,
};

/// The bases of the rule 08 by category and rate and by category alone,
/// from one pass over the invoice: each VAT breakdown looks up its own
/// instead of adding up every line again.
struct Bases<'a> {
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
    fn of(invoice: &'a Invoice, taxes: &Taxes<'a>) -> Self {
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
    fn get(&self, code: &str, rate: Option<&str>) -> Base {
        let keys: &HashMap<(Option<NonZeroU16>, &str), u32> = &self.keys;
        base_key(code, rate)
            .and_then(|key| keys.get(&key))
            .and_then(|&index| self.bases.get(index as usize))
            .copied()
            .unwrap_or(NO_BASE)
    }
}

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

/// BR-IC-11 and BR-IC-12: intra-community supplies need the delivery date
/// or period and the country of delivery.
fn intra_community(invoice: &Invoice, cii: bool, at: &Location, findings: &mut Findings<'_>) {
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
fn excluded_by_o<'a>(cii: bool, taxes: &Taxes<'a>) -> [Option<&'a Tax>; 4] {
    // CII counts the taxes with another code, UBL the taxes of the scheme
    // VAT without the code O.
    let other = |tax: &Tax| match super::category(Some(tax)) {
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
fn not_subject(found: &[Option<&Tax>; 4], findings: &mut Findings<'_>) {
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
fn split_payment(invoice: &Invoice, taxes: &Taxes<'_>, findings: &mut Findings<'_>) {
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
