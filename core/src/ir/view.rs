//! How a PDF reader opens the document.

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};
#[cfg(feature = "typescript")]
use crate::typescript::union_type;

/// How a PDF reader opens the document. Readers follow it as far as they
/// support it, and may prefer what their user has chosen before.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InitialView {
    /// The page to show, counted from 1 over the whole document. Defaults
    /// to the first page.
    pub page: Option<u32>,
    /// `page` fits the whole page, `page-width` its width; a number is a
    /// factor from 0.1 to 64, where 1 is 100%.
    pub zoom: Option<InitialZoom>,
    /// How the pages are arranged.
    pub layout: Option<InitialLayout>,
    /// `false` shows one page or spread at a time instead of scrolling
    /// through all of them. Defaults to true.
    pub scroll: Option<bool>,
    /// What the sidebar shows.
    pub sidebar: Option<InitialSidebar>,
    /// Whether the reader shows its print dialog.
    pub print: Option<bool>,
}

wire_struct!(InitialView {
    page: "page" => optional,
    zoom: "zoom" => optional,
    layout: "layout" => optional,
    scroll: "scroll" => optional,
    sidebar: "sidebar" => optional,
    print: "print" => optional,
});

/// The zoom a document opens with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InitialZoom {
    Fit(ZoomFit),
    Factor(f32),
}

#[cfg(feature = "typescript")]
union_type!(InitialZoom { Fit, Factor });

/// What of a page fits the window of the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomFit {
    Page,
    PageWidth,
}

wire_keyword!(ZoomFit { "page" => Page, "page-width" => PageWidth });

impl ReadJson for InitialZoom {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        const EXPECTED: &str = "a factor from 0.1 to 64, \"page\" or \"page-width\"";
        match reader.peek() {
            Some(b'"') => reader.read().map(Self::Fit),
            Some(b'-' | b'0'..=b'9') => {
                let error = reader.expected(EXPECTED);
                let factor: f32 = reader.read()?;
                if (0.1..=64.0).contains(&factor) {
                    Ok(Self::Factor(factor))
                } else {
                    Err(error)
                }
            }
            _ => Err(reader.expected(EXPECTED)),
        }
    }
}

/// How a document opens its pages: one below the other, as spreads of two
/// pages side by side, or as spreads after a first page of its own, like
/// the cover of a book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialLayout {
    Single,
    Spread,
    SpreadAfterCover,
}

wire_keyword!(InitialLayout {
    "single" => Single,
    "spread" => Spread,
    "spread-after-cover" => SpreadAfterCover,
});

/// The sidebar a document opens with: the bookmarks, the page previews, the
/// attached files or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitialSidebar {
    Outline,
    Thumbnails,
    Attachments,
    None,
}

wire_keyword!(InitialSidebar {
    "outline" => Outline,
    "thumbnails" => Thumbnails,
    "attachments" => Attachments,
    "none" => None,
});
