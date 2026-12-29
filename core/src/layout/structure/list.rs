//! The markers of list items in the structure tree, and list numbering
//! inferred from the labels of the list's own items.

use crate::pdf::tagging::ListNumbering;

use super::super::fields::format_number;
use super::{Builder, marker_key};
use crate::display::{Element, ElementKind, Kid};
use crate::ir::PageNumberFormat;
use crate::layout::tree::{BoxId, MarkShape};
use crate::style::{ListStyleType, Numbering, Symbol};

impl Builder<'_> {
    /// The label of item `id`, if a marker shows one.
    pub(super) fn marker(&mut self, id: BoxId) -> Option<Kid> {
        let tree = self.tree;
        let mark = tree.list_mark(id).filter(|_| tree.node(id).visible)?;
        let numbering = match &mark.kind {
            ListStyleType::None | ListStyleType::Text(_) => None,
            ListStyleType::Symbol(Symbol::Disc) => Some(ListNumbering::Disc),
            ListStyleType::Symbol(Symbol::Circle) => Some(ListNumbering::Circle),
            ListStyleType::Symbol(Symbol::Square) => Some(ListNumbering::Square),
            ListStyleType::Numbers(numbering) => Some(match numbering {
                Numbering::Decimal | Numbering::DecimalLeadingZero => ListNumbering::Decimal,
                Numbering::LowerAlpha => ListNumbering::LowerAlpha,
                Numbering::UpperAlpha => ListNumbering::UpperAlpha,
                Numbering::LowerRoman => ListNumbering::LowerRoman,
                Numbering::UpperRoman => ListNumbering::UpperRoman,
            }),
        };
        let (text, is_drawn) = match &mark.shape {
            MarkShape::Symbol { symbol, .. } => (symbol.character(), true),
            MarkShape::Text(leaf) => (leaf.shaped().paragraph.text.trim(), false),
        };
        let kind = ElementKind::Label {
            text: text.to_owned(),
            is_drawn,
        };
        let label = self.push(kind, None, None);
        self.set_kids(label, vec![Kid::Content(marker_key(mark.item))]);
        if let Some(numbering) = numbering {
            let numbering = (!mark.is_fallback).then_some(numbering);
            self.markers.insert(label, numbering);
        }
        Some(Kid::Element(label))
    }

    /// What numbers the items `kids` of a list: their markers where all of
    /// them have the same kind, or what their labels look like.
    pub(super) fn numbering(&self, kids: &[Kid]) -> ListNumbering {
        self.marker_numbering(kids)
            .unwrap_or_else(|| numbering(&self.elements, kids))
    }

    /// What all markers of the items `kids` have in common. The decimal
    /// numbers in place of others only count if there are no others.
    fn marker_numbering(&self, kids: &[Kid]) -> Option<ListNumbering> {
        let mut common = None;
        let mut has_marker = false;
        for label in kids.iter().filter_map(|kid| label(&self.elements, kid)) {
            let marker = *self.markers.get(&label)?;
            has_marker = true;
            if marker.is_some() && *common.get_or_insert(marker) != marker {
                return None;
            }
        }
        common
            .flatten()
            .or(has_marker.then_some(ListNumbering::Decimal))
    }
}

/// The index of the label of the list item `kid`.
fn label(elements: &[Element], kid: &Kid) -> Option<usize> {
    let Kid::Element(item) = kid else {
        return None;
    };
    let item = elements
        .get(*item)
        .filter(|item| matches!(item.kind, ElementKind::ListItem))?;
    item.kids.iter().find_map(|kid| match kid {
        Kid::Element(index) => {
            let is_label = matches!(elements.get(*index)?.kind, ElementKind::Label { .. });
            is_label.then_some(*index)
        }
        Kid::Content(_) | Kid::Annotations(_) => None,
    })
}

fn numbering(elements: &[Element], kids: &[Kid]) -> ListNumbering {
    let element = |kid: &Kid| match *kid {
        Kid::Element(index) => elements.get(index),
        _ => None,
    };
    let labels = kids
        .iter()
        .filter_map(element)
        .filter(|item| matches!(item.kind, ElementKind::ListItem))
        .map(|item| {
            item.kids
                .iter()
                .filter_map(element)
                .find_map(|child| match &child.kind {
                    ElementKind::Label { text, .. } => Some(text.as_str()),
                    _ => None,
                })
                .unwrap_or_default()
        });
    let Some(first) = labels.clone().next() else {
        return ListNumbering::None;
    };
    if let Some(kind) = bullet(first) {
        return if labels.clone().all(|label| bullet(label) == Some(kind)) {
            kind
        } else {
            ListNumbering::None
        };
    }
    let labels = labels.map(|label| label.trim_matches(['(', ')', '.', ' ']));
    let all = |predicate: fn(&str) -> bool| {
        labels
            .clone()
            .all(|label| !label.is_empty() && predicate(label))
    };
    if all(|label| label.bytes().all(|byte| byte.is_ascii_digit())) {
        return ListNumbering::Decimal;
    }
    // A multi-letter canonical numeral disambiguates Roman labels from
    // letters such as I, V and X. A list beginning at I alone is ambiguous.
    if labels.clone().any(|label| label.len() > 1) {
        if all(|label| roman(label, PageNumberFormat::UpperRoman)) {
            return ListNumbering::UpperRoman;
        }
        if all(|label| roman(label, PageNumberFormat::LowerRoman)) {
            return ListNumbering::LowerRoman;
        }
    }
    if all(|label| alpha(label, u8::is_ascii_uppercase)) {
        ListNumbering::UpperAlpha
    } else if all(|label| alpha(label, u8::is_ascii_lowercase)) {
        ListNumbering::LowerAlpha
    } else {
        ListNumbering::None
    }
}

fn alpha(label: &str, case: fn(&u8) -> bool) -> bool {
    label
        .as_bytes()
        .split_first()
        .is_some_and(|(first, rest)| case(first) && rest.iter().all(|byte| byte == first))
}

fn roman(label: &str, format: PageNumberFormat) -> bool {
    let mut value = 0_i32;
    let mut next = 0;
    for byte in label.bytes().rev() {
        let current = match byte.to_ascii_uppercase() {
            b'I' => 1,
            b'V' => 5,
            b'X' => 10,
            b'L' => 50,
            b'C' => 100,
            b'D' => 500,
            b'M' => 1000,
            _ => return false,
        };
        value += if current < next { -current } else { current };
        next = current;
        if value > 3999 {
            return false;
        }
    }
    value > 0 && format_number(value as u64, format) == label
}

fn bullet(label: &str) -> Option<ListNumbering> {
    match label {
        "•" | "●" => Some(ListNumbering::Disc),
        "◦" | "○" => Some(ListNumbering::Circle),
        "▪" | "■" => Some(ListNumbering::Square),
        _ => None,
    }
}
