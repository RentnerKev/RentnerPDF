//! Page templates: headers and footers, the variants that change them on
//! the first, odd, even and last pages of a template, and page numbering.
//!
//! Every IR page is a template (a section): its content flows over as many
//! pages as it needs. Its header sits at the top and its footer at the
//! bottom of the page's content box (inside the page padding); the content
//! takes the space between them.

use std::fmt;

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_struct};

use super::fields::PageNumberFormat;
use super::{Letterhead, Node, Page};

/// Overrides for some pages of a template. A page takes each field from
/// the first variant that sets it, in the order `last`, `first`, `odd` or
/// `even`, then the template itself; `null` removes the template's header,
/// footer or letterhead on those pages.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct PageVariant {
    /// The header of these pages; `null` for none.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Option<Node>>", optional))]
    pub header: Override<Box<Node>>,
    /// The footer of these pages; `null` for none.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Option<Node>>", optional))]
    pub footer: Override<Box<Node>>,
    /// The letterhead of these pages; `null` for none.
    #[cfg_attr(
        feature = "typescript",
        ts(as = "Option<Option<Letterhead>>", optional)
    )]
    pub letterhead: Override<Letterhead>,
}

wire_struct!(PageVariant {
    header: "header" => default,
    footer: "footer" => default,
    letterhead: "letterhead" => default,
});

/// A variant's field: not set (the next variant in line decides), `null`
/// (removed) or a value.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Override<T> {
    #[default]
    Unset,
    Remove,
    Set(T),
}

impl<T> Override<T> {
    /// `None` when not set; `Some(None)` when removed.
    #[must_use]
    pub fn get(&self) -> Option<Option<&T>> {
        match self {
            Self::Unset => None,
            Self::Remove => Some(None),
            Self::Set(value) => Some(Some(value)),
        }
    }
}

/// A present field: `null` removes, any other value sets. A missing field
/// is [`Override::Unset`] through the containing struct's default.
impl<T: ReadJson> ReadJson for Override<T> {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        if reader.peek() == Some(b'n') {
            reader.null()?;
            Ok(Self::Remove)
        } else {
            reader.read().map(Self::Set)
        }
    }
}

/// Page numbers of a template's pages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct PageNumbering {
    /// The number of the template's first page; without it, numbering
    /// continues from the previous page. From 1.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub start: Option<u32>,
    /// How `pageNumber` placeholders and the PDF page labels write the
    /// numbers; default decimal.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub format: Option<PageNumberFormat>,
}

wire_struct!(PageNumbering {
    start: "start" => optional,
    format: "format" => optional,
});

/// The most a numbering may start at, so page numbers stay PDF integers.
pub(crate) const MAX_NUMBERING_START: u32 = 999_999_999;

/// Which variant of a template a header or footer belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariantKind {
    First,
    Odd,
    Even,
    Last,
}

impl VariantKind {
    pub(crate) const ALL: [Self; 4] = [Self::First, Self::Odd, Self::Even, Self::Last];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Odd => "odd",
            Self::Even => "even",
            Self::Last => "last",
        }
    }
}

/// A header or a footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegionKind {
    Header,
    Footer,
}

impl RegionKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Footer => "footer",
        }
    }
}

/// Where a header or footer is defined: on the template or on a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegionSlot {
    pub(crate) variant: Option<VariantKind>,
    pub(crate) kind: RegionKind,
}

impl RegionSlot {
    /// The IR path of the region's node, for example `pages[0].header` or
    /// `pages[1].first.footer`.
    pub(crate) fn path(self, page: usize) -> String {
        self.display_path(page).to_string()
    }

    pub(crate) fn display_path(self, page: usize) -> impl fmt::Display {
        let field = self.kind.name();
        fmt::from_fn(move |f| match self.variant {
            Some(variant) => write!(f, "pages[{page}].{}.{field}", variant.name()),
            None => write!(f, "pages[{page}].{field}"),
        })
    }
}

struct Regions<'a> {
    page: &'a Page,
    index: usize,
}

impl<'a> Iterator for Regions<'a> {
    type Item = (RegionSlot, &'a Node);

    #[inline(never)]
    fn next(&mut self) -> Option<Self::Item> {
        while self.index < 2 * (1 + VariantKind::ALL.len()) {
            let index = self.index;
            self.index += 1;
            let kind = if index.is_multiple_of(2) {
                RegionKind::Header
            } else {
                RegionKind::Footer
            };
            let variant = index
                .checked_sub(2)
                .map(|offset| VariantKind::ALL[offset / 2]);
            let node = match variant {
                Some(variant) => {
                    let Some(page) = self.page.variant(variant) else {
                        continue;
                    };
                    match kind {
                        RegionKind::Header => page.header.get(),
                        RegionKind::Footer => page.footer.get(),
                    }
                    .flatten()
                    .map(Box::as_ref)
                }
                None => match kind {
                    RegionKind::Header => self.page.header.as_deref(),
                    RegionKind::Footer => self.page.footer.as_deref(),
                },
            };
            if let Some(node) = node {
                return Some((RegionSlot { variant, kind }, node));
            }
        }
        None
    }
}

impl Page {
    /// The variant of `kind`, if the template has one.
    pub(crate) fn variant(&self, kind: VariantKind) -> Option<&PageVariant> {
        match kind {
            VariantKind::First => self.first.as_deref(),
            VariantKind::Odd => self.odd.as_deref(),
            VariantKind::Even => self.even.as_deref(),
            VariantKind::Last => self.last.as_deref(),
        }
    }

    /// Every header and footer node of the template and its variants, in a
    /// fixed order: the template's header and footer, then those of `first`,
    /// `odd`, `even` and `last`.
    pub(crate) fn regions(&self) -> impl Iterator<Item = (RegionSlot, &Node)> {
        Regions {
            page: self,
            index: 0,
        }
    }

    /// Every letterhead of the template and its variants with its IR path.
    pub(crate) fn letterheads(&self, page: usize) -> Vec<(String, &Letterhead)> {
        let mut letterheads = Vec::new();
        if let Some(letterhead) = &self.letterhead {
            letterheads.push((format!("pages[{page}].letterhead"), letterhead));
        }
        for kind in VariantKind::ALL {
            if let Some(letterhead) = self
                .variant(kind)
                .and_then(|variant| variant.letterhead.get().flatten())
            {
                letterheads.push((
                    format!("pages[{page}].{}.letterhead", kind.name()),
                    letterhead,
                ));
            }
        }
        letterheads
    }
}
