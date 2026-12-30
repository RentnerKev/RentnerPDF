//! Page templates: which header, footer and letterhead each page shows and
//! the content area that leaves.
//!
//! Every header and footer is its own subtree in the box tree under an
//! implicit root that has the page's width and horizontal padding, so it
//! lines up with the content. It is measured first; the content area of a
//! page is the page's content box minus the space reserved for its header
//! at the top and its footer at the bottom. A variant applies to a page by
//! its place: `last` (the page where the template's content ends), then
//! `first`, then `odd`/`even` (counted over the document from 1), then the
//! template itself, per field.

use super::flow::EPSILON;
use super::tree::{BoxId, BoxTree, PageTemplate};
use crate::error::{Error, ErrorCode};
use crate::ir::{PageNumberFormat, RegionKind};

/// A header or footer subtree.
pub(super) struct Region {
    /// The implicit root; the region's IR node is its only child.
    pub(super) root: BoxId,
    /// One past the last node of the subtree (nodes are in pre-order).
    pub(super) end: usize,
    pub(super) kind: RegionKind,
    /// IR path of the region's node, for example `pages[0].first.footer`.
    pub(super) path: String,
    /// How many layouts shared the extra work when the region was laid out
    /// for the text it currently holds; 0 if it was not yet.
    pub(super) layouts: usize,
    /// Whether texts in the region have placeholders, so the region is laid
    /// out again for every page.
    pub(super) dynamic: bool,
}

/// A page of an existing PDF drawn behind the content.
pub(super) struct TemplateLetterhead {
    pub(super) asset: u32,
    pub(super) page: u32,
    pub(super) width: f32,
    pub(super) height: f32,
    /// IR path of the letterhead.
    pub(super) path: String,
}

/// A template's or a variant's choices: `None` leaves a field to the next
/// variant in line, `Some(None)` removes it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Slots {
    pub(super) header: Option<Option<usize>>,
    pub(super) footer: Option<Option<usize>>,
    pub(super) letterhead: Option<Option<usize>>,
}

/// The template's own slots and its variants.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Variants {
    pub(super) base: Slots,
    pub(super) first: Option<Slots>,
    pub(super) odd: Option<Slots>,
    pub(super) even: Option<Slots>,
    pub(super) last: Option<Slots>,
}

/// Where a page stands in its template and the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) first: bool,
    pub(super) last: bool,
    /// Odd in the document, counting from 1.
    pub(super) odd: bool,
}

/// What a page shows besides its content: indices into
/// [`BoxTree::regions`] and [`BoxTree::letterheads`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PageLook {
    pub(super) header: Option<usize>,
    pub(super) footer: Option<usize>,
    pub(super) letterhead: Option<usize>,
}

/// The vertical extent of a page's content area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Area {
    pub(in crate::layout) top: f32,
    pub(in crate::layout) bottom: f32,
}

impl Area {
    pub(super) fn height(self) -> f32 {
        self.bottom - self.top
    }
}

/// How a template numbers its pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Numbering {
    /// The number of the first page; `None` continues the count.
    pub(super) start: Option<u32>,
    pub(super) format: PageNumberFormat,
    /// Whether the template sets `numbering`, so the PDF gets page labels.
    pub(super) labeled: bool,
}

impl Variants {
    pub(super) fn has_last(&self) -> bool {
        self.last.is_some()
    }

    /// The header, footer and letterhead of a page at `place`.
    pub(super) fn look(&self, place: Place) -> PageLook {
        let order = [
            self.last.filter(|_| place.last),
            self.first.filter(|_| place.first),
            if place.odd { self.odd } else { self.even },
            Some(self.base),
        ];
        let pick = |field: fn(&Slots) -> Option<Option<usize>>| {
            order.iter().flatten().find_map(field).flatten()
        };
        PageLook {
            header: pick(|slots| slots.header),
            footer: pick(|slots| slots.footer),
            letterhead: pick(|slots| slots.letterhead),
        }
    }
}

impl BoxTree {
    /// What header and footer leave of the content box of a page of
    /// `template` with `look`, if anything; `reserved` is the height kept
    /// for each region.
    pub(super) fn space_between_regions(
        template: &PageTemplate,
        look: PageLook,
        reserved: &[f32],
    ) -> Area {
        let height = |region: Option<usize>| {
            region
                .and_then(|region| reserved.get(region))
                .copied()
                .unwrap_or(0.0)
        };
        Area {
            top: template.content_top + height(look.header),
            bottom: template.content_bottom - height(look.footer),
        }
    }

    /// The content area of a page of `template` with `look`; `reserved` is
    /// the height kept for each region.
    ///
    /// # Errors
    ///
    /// [`ErrorCode::InvalidDocument`] when header and footer leave no room.
    pub(super) fn area(
        &self,
        template: &PageTemplate,
        look: PageLook,
        reserved: &[f32],
    ) -> Result<Area, Error> {
        let area = Self::space_between_regions(template, look, reserved);
        if area.height() <= EPSILON {
            let content = template.content_bottom - template.content_top;
            let region = look
                .header
                .or(look.footer)
                .and_then(|region| self.regions.get(region));
            let mut error = Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "header and footer take {:.1} pt of the {:.1} pt content box and leave no room for content",
                    content - area.height(),
                    content
                ),
            );
            if let Some(region) = region {
                error = error.at(region.path.clone());
            }
            return Err(error);
        }
        Ok(area)
    }

    /// The region whose implicit root is `root`.
    pub(super) fn region_of_root(&self, root: BoxId) -> Option<&Region> {
        self.regions.iter().find(|region| region.root == root)
    }
}
