//! The rules of EN 16931, of its syntax bindings and of XRechnung. Business
//! rules check the model, which is the same for CII and UBL; the rules of
//! the syntax check the XML.

mod code_lists;
mod core;
mod decimals;
mod syntax;
mod totals;
mod vat;
mod xrechnung;

use std::cmp::Ordering;

use crate::xml::Node;

use super::super::model::{Amount, Invoice, Tax, Value};
use super::decimal::Decimal;
use super::finding::Findings;
use super::scope::RuleSet;
use super::structure::{date_minutes, is_newer};

/// What the rules check.
pub(super) struct Context<'a, 'input> {
    pub(super) invoice: &'a Invoice,
    /// The root element of the XML.
    pub(super) root: Node<'a, 'input>,
    pub(super) rules: RuleSet,
    /// True when the structure left elements of newer CII versions out.
    pub(super) has_newer_elements: bool,
}

impl<'a, 'input> Context<'a, 'input> {
    /// Every element of the XML but those that the structure left out.
    fn elements(&self) -> impl Iterator<Item = Node<'a, 'input>> {
        let has_newer_elements = self.has_newer_elements;
        self.root
            .descendants()
            .filter(move |node| node.is_element() && !(has_newer_elements && is_newer(*node)))
    }
}

/// Checks the rules that apply to the invoice.
pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    syntax::check(context, findings);
    core::check(context, findings);
    totals::check(context, findings);
    decimals::check(context, findings);
    vat::check(context, findings);
    code_lists::check(context, findings);
    if context.rules == RuleSet::XRechnung {
        xrechnung::check(context, findings);
    }
}

/// The value without surrounding white space, None when it is empty: what
/// the rules call present.
/// Two dates of UBL in their order, as XPath compares `xs:date` values: by
/// the start of the day in its time zone. Text that is no date compares as
/// text.
pub(super) fn compare_dates(left: &str, right: &str) -> Ordering {
    match (date_minutes(left), date_minutes(right)) {
        (Some(left), Some(right)) => left.cmp(&right),
        _ => left.cmp(right),
    }
}

pub(super) fn text(value: Option<&Value>) -> Option<&str> {
    let value = value?.value.as_str();
    (!value.is_empty()).then_some(value)
}

/// True when the value has text other than white space.
pub(super) fn present(value: Option<&Value>) -> bool {
    text(value).is_some()
}

/// The number of a value, None without one or for other text.
pub(super) fn number(value: Option<&Value>) -> Option<Decimal> {
    Decimal::parse(&value?.value)
}

/// The number of an amount, None without one or for other text.
pub(super) fn amount(amount: Option<&Amount>) -> Option<Decimal> {
    number(amount.map(|amount| &amount.value))
}

/// The VAT category code of a tax, without surrounding white space.
pub(super) fn category(tax: Option<&Tax>) -> Option<&str> {
    text(tax?.category.as_ref())
}
