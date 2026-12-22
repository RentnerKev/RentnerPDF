//! What newer CII versions allow beyond D16B, the version of the tables:
//! the elements, repetitions and omissions that the profiles of ZUGFeRD
//! 2.6 / Factur-X 1.10 take from CII D25A-1. The validation leaves the new
//! elements and their content unchecked; [`NewerElements`] names them.

use crate::invoice::query::matches;
use crate::xml::Node;

/// New elements, each with the end of its parent's name: any tax may have a
/// `GrandTotalAmount`.
const ELEMENTS: [(&str, &str); 7] = [
    ("SpecifiedTradeProduct", "ram:IndustryAssignedID"),
    ("SpecifiedTradeProduct", "ram:ModelID"),
    ("SpecifiedTradeProduct", "ram:BatchID"),
    ("SpecifiedTradeProduct", "ram:ModelName"),
    (
        "SpecifiedLineTradeAgreement",
        "ram:EffectiveNetProductTradePrice",
    ),
    ("TradeTax", "ram:GrandTotalAmount"),
    (
        "SpecifiedAdvancePayment",
        "ram:InvoiceSpecifiedReferencedDocument",
    ),
];

/// Elements that occur once in D16B and may repeat: a line has prices of
/// other types besides its own, a line and the invoice several preceding
/// invoices.
const REPEATED: [(&str, &str); 3] = [
    (
        "SpecifiedLineTradeAgreement",
        "ram:GrossPriceProductTradePrice",
    ),
    (
        "SpecifiedLineTradeAgreement",
        "ram:NetPriceProductTradePrice",
    ),
    ("TradeSettlement", "ram:InvoiceReferencedDocument"),
];

/// Elements that D16B requires and that may be left out.
const OPTIONAL: [&str; 2] = [
    "ram:SpecifiedLineTradeSettlement",
    "ram:ApplicableHeaderTradeDelivery",
];

fn find(list: &[(&str, &str)], node: Node<'_, '_>) -> Option<usize> {
    let parent = node.parent()?.tag_name().name();
    list.iter()
        .position(|&(end, name)| parent.ends_with(end) && matches(node, name))
}

/// True for an element that may repeat.
pub(super) fn may_repeat(node: Node<'_, '_>) -> bool {
    find(&REPEATED, node).is_some()
}

/// True for the qualified name of an element that may be left out.
pub(super) fn is_optional(name: &str) -> bool {
    OPTIONAL.contains(&name)
}

/// True for a new element and what it contains.
pub(in crate::invoice::validate) fn is_inside(node: Node<'_, '_>) -> bool {
    node.ancestors()
        .any(|element| find(&ELEMENTS, element).is_some())
}

/// The kinds of elements of newer CII versions in an invoice.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NewerElements(u8);

impl NewerElements {
    /// Notes the element if it is new.
    pub(super) fn add(&mut self, node: Node<'_, '_>) -> bool {
        let Some(index) = find(&ELEMENTS, node) else {
            return false;
        };
        self.0 |= 1 << index;
        true
    }

    /// The elements, each as the end of its parent's name and its own
    /// qualified name.
    pub fn iter(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        ELEMENTS
            .into_iter()
            .enumerate()
            .filter(move |(index, _)| self.0 >> index & 1 != 0)
            .map(|(_, element)| element)
    }

    pub(in crate::invoice::validate) fn is_empty(self) -> bool {
        self.0 == 0
    }
}
