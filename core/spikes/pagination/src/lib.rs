//! Spike A: fragmentation-aware pagination for RentnerPDF.
//!
//! Prototype of the layout and pagination model from D-03: a region protocol
//! with continuation state, business-document paging rules, and Taffy's flexbox
//! algorithm running on our own tree.
#![forbid(unsafe_code)]

pub mod document;
pub mod flex;
pub mod paginate;
pub mod render;
pub mod samples;
pub mod text;

pub use document::{
    Content, Document, FlexChild, FlexContent, ItemId, PageSpec, Row, Table, TextStyle,
};
pub use paginate::{Diagnostic, Layout, Page, PaginateError, Placed, PlacedKind, Reason, paginate};

/// Formats integer minor units as a German Euro amount, for example `1.234,56 €`.
pub fn format_euro(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let cents = cents.unsigned_abs();
    let euros = (cents / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in euros.chars().enumerate() {
        if index > 0 && (euros.len() - index).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    format!("{sign}{grouped},{:02} €", cents % 100)
}
