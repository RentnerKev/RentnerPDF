//! Display list: positioned drawing operations per page, the boundary between
//! layout and the PDF writer (D-20). Coordinates are points, origin top left.

use crate::ir::PageNumberStyle;
use crate::text::{FontInstance, ShapedGlyph};

/// A fill color: gamma-encoded sRGB channels and opacity, each `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fill {
    pub(crate) r: f32,
    pub(crate) g: f32,
    pub(crate) b: f32,
    pub(crate) opacity: f32,
}

pub(crate) struct DisplayList {
    pub(crate) pages: Vec<DisplayPage>,
    /// Link destinations of nodes with an `id`, in document order.
    pub(crate) anchors: Vec<Anchor>,
    /// The document outline (bookmarks) in document order.
    pub(crate) outline: Vec<OutlineEntry>,
}

pub(crate) struct DisplayPage {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) items: Vec<DisplayItem>,
    /// Clickable areas, written as link annotations.
    pub(crate) links: Vec<LinkArea>,
    /// The page's label (`/PageLabels`), when the document numbers pages.
    pub(crate) label: Option<PageLabel>,
}

/// The number a PDF viewer shows for a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageLabel {
    pub(crate) style: PageNumberStyle,
    pub(crate) number: u64,
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// A URI opened by the viewer's application.
    Uri(String),
    /// The anchor of the node with this `id`.
    Anchor(String),
}

/// A clickable rectangle of one page fragment of a link box.
pub(crate) struct LinkArea {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) target: LinkTarget,
}

/// The top left corner of a node's first fragment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Position {
    /// Index of the page in the output.
    pub(crate) page: usize,
    pub(crate) x: f32,
    pub(crate) y: f32,
}

/// A named destination: where links to `#name` jump.
pub(crate) struct Anchor {
    pub(crate) name: String,
    pub(crate) position: Position,
}

/// One bookmark; entries nest by `level` in list order.
pub(crate) struct OutlineEntry {
    pub(crate) title: String,
    /// From 1.
    pub(crate) level: u8,
    pub(crate) position: Position,
}

pub(crate) enum DisplayItem {
    Glyphs(GlyphRun),
    Rect(FilledRect),
    Image(ImageItem),
    PdfPage(PdfPageItem),
}

/// A page of an embedded PDF (a letterhead) drawn at its own size.
pub(crate) struct PdfPageItem {
    /// Index of the PDF in the render's asset buffers.
    pub(crate) asset: u32,
    /// Page of the PDF, from 0.
    pub(crate) page: u32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// IR path of the letterhead, for errors while the PDF is written.
    pub(crate) path: String,
}

/// A raster image scaled to `width` × `height` at `(x, y)`.
pub(crate) struct ImageItem {
    /// Index of the image in the render's asset buffers.
    pub(crate) asset: u32,
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// The rectangle the image is clipped to, when it extends beyond its box.
    pub(crate) clip: Option<Clip>,
    /// IR path of the image node, for errors while the PDF is written.
    pub(crate) path: String,
}

/// A clipping rectangle.
pub(crate) struct Clip {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// A filled rectangle, for example a page or box background.
pub(crate) struct FilledRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) fill: Fill,
}

/// Shaped glyphs drawn from `(x, baseline)`; `text` maps them back to Unicode.
pub(crate) struct GlyphRun {
    /// The face, at its variable font instance.
    pub(crate) font: FontInstance,
    pub(crate) size: f32,
    pub(crate) x: f32,
    pub(crate) baseline: f32,
    pub(crate) fill: Fill,
    pub(crate) text: String,
    pub(crate) glyphs: Vec<ShapedGlyph>,
}
