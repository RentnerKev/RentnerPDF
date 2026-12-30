//! Display list: positioned drawing operations per page, the boundary between
//! layout and the PDF writer (D-20). Coordinates are points, origin top left.

mod glyphs;
mod vector;

use std::sync::Arc;

use crate::pdf::tagging::ListNumbering;
pub(crate) use glyphs::{GlyphRunRef, PackedGlyphRun, PageGlyphs};

pub(crate) use vector::{
    Affine, Clip as VectorClip, Drawing, FillRule, Gradient, GradientKind,
    ImageItem as VectorImage, LineCap, LineJoin, Paint, PathItem, Segment, Spread, Stop, TextItem,
    VectorFill, VectorOp, VectorPath, VectorStroke,
};

use crate::forms::FieldArea;
use crate::ir::{FontSynthesis, HeaderScope, PageNumberFormat};
use crate::navigation::ElementData;
use crate::notes::NoteArea;
use crate::shadow::BlurredBox;
use crate::tagging::StandardRole;
use crate::text::{FontInstance, ShapedGlyph};

/// A fill color: gamma-encoded sRGB channels and opacity, each `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fill {
    pub(crate) r: f32,
    pub(crate) g: f32,
    pub(crate) b: f32,
    pub(crate) opacity: f32,
}

#[cfg(test)]
pub(crate) struct DisplayList {
    pub(crate) pages: Vec<DisplayPage>,
    /// Link destinations of nodes with an `id`, in document order.
    pub(crate) anchors: Vec<Anchor>,
    /// The document outline (bookmarks) in document order.
    pub(crate) outline: Vec<OutlineEntry>,
}

#[derive(Default)]
#[cfg_attr(test, derive(Clone))]
pub(crate) struct DisplayPage {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) items: Vec<DisplayItem>,
    pub(crate) glyphs: PageGlyphs,
    /// Tagged documents: whose content the items are, as runs of items in
    /// paint order; empty for untagged documents.
    pub(crate) marks: Vec<MarkSpan>,
    /// Clickable areas, written as link annotations.
    pub(crate) links: Vec<LinkArea>,
    /// The fields of the layout, written as widget annotations.
    pub(crate) fields: Vec<FieldArea>,
    /// The icons of the notes, which are above everything else.
    pub(crate) notes: Vec<NoteArea>,
    /// Live previews: where the elements with an `id` or `data-*` attributes
    /// are, in paint order.
    #[cfg_attr(
        not(feature = "live-preview"),
        allow(dead_code, reason = "only the preview reads them")
    )]
    pub(crate) elements: Vec<ElementArea>,
    /// The page's label (`/PageLabels`), when the document numbers pages.
    pub(crate) label: Option<PageLabel>,
}

#[cfg(test)]
impl DisplayPage {
    pub(crate) fn glyph_runs(&self) -> impl Iterator<Item = GlyphRunRef<'_>> {
        self.items.iter().filter_map(|item| match item {
            DisplayItem::Glyphs(run) => Some(self.glyphs.get(run)),
            _ => None,
        })
    }
}

/// A structure-tree leaf or annotation owner. Each key is stable across
/// pages, including when a paragraph or inline link wraps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ContentKey {
    Box(u32),
    Inline {
        paragraph: u32,
        index: u32,
    },
    /// The marker of a list item.
    Marker(u32),
    /// The icon of a note, by its index in the document.
    Note(u32),
}

/// What the items of a [`MarkSpan`] are in a tagged document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    /// Real content of the structure tree's leaf `key`.
    Content(ContentKey),
    /// Not part of the structure (pagination, decoration).
    Artifact(ArtifactKind),
}

/// Why content is an artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArtifactKind {
    /// Backgrounds, borders and decorative content (`role="artifact"`).
    Layout,
    /// The page background and its letterhead.
    Background,
    /// A page header.
    Header,
    /// A page footer.
    Footer,
    /// Repeated table header and footer rows and running totals.
    Pagination,
}

/// The items from `start` up to the start of the next span carry `mark`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MarkSpan {
    pub(crate) start: usize,
    pub(crate) mark: Mark,
}

/// The structure tree of a tagged document (D-20: written as the
/// PDF tag tree). Elements reference their content by [`ContentKey`]; the
/// writer collects the marked content of each key in paint order.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Structure {
    /// Every element; [`Kid::Element`] indexes it.
    pub(crate) elements: Vec<Element>,
    /// The children of the document element, in reading order.
    pub(crate) roots: Vec<Kid>,
}

/// A structure element.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Element {
    pub(crate) kind: ElementKind,
    /// The language of the element where it differs from its parent's.
    pub(crate) lang: Option<String>,
    /// Replacement text (figures, links, texts with `alt`).
    pub(crate) alt: Option<String>,
    /// Children in reading order.
    pub(crate) kids: Vec<Kid>,
}

/// A child of a structure element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kid {
    Element(usize),
    /// The marked content of a box or inline text, in paint order.
    Content(ContentKey),
    /// The annotations of one logical link, in page order.
    Annotations(ContentKey),
}

/// The standard structure types RentnerPDF writes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ElementKind {
    Part,
    Section,
    Article,
    Division,
    BlockQuote,
    Caption,
    Paragraph,
    /// `H1`–`H6` with the heading's text as title.
    Heading {
        level: u8,
        title: String,
    },
    Code,
    Standard(StandardRole),
    List(ListNumbering),
    ListItem,
    /// The label of a list item with its text, which is drawn as a shape if
    /// `is_drawn`.
    Label {
        text: String,
        is_drawn: bool,
    },
    ListBody,
    Figure(Option<FigureBounds>),
    Table,
    TableHead,
    TableBody,
    TableFoot,
    TableRow,
    HeaderCell {
        scope: HeaderScope,
        row_span: u32,
        col_span: u32,
        has_id: bool,
        headers: Option<Box<[usize]>>,
    },
    DataCell {
        row_span: u32,
        col_span: u32,
        headers: Option<Box<[usize]>>,
    },
    Link,
    /// A field of a form, with its widget as only child.
    Form,
    /// A note, with its annotations as only children.
    Note,
}

/// A figure's content rectangle on a single page, in display coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FigureBounds {
    pub(crate) page: usize,
    pub(crate) edges: [f32; 4],
}

/// The number a PDF viewer shows for a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PageLabel {
    pub(crate) style: PageNumberFormat,
    pub(crate) number: u64,
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum LinkTarget {
    /// A URI opened by the viewer's application.
    Uri(Arc<str>),
    /// The anchor of the node with this `id`.
    Anchor(Arc<str>),
}

/// A clickable rectangle of one visual fragment of a link.
#[derive(Clone)]
pub(crate) struct LinkArea {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) target: LinkTarget,
    /// The logical link, whose structure element takes the annotation.
    pub(crate) key: ContentKey,
    /// Tagged documents: what the link says, for assistive technology.
    pub(crate) alt: Option<String>,
}

/// The visible rectangle of one fragment of an element.
#[derive(Clone)]
#[cfg_attr(
    not(feature = "live-preview"),
    allow(dead_code, reason = "only the preview reads them")
)]
pub(crate) struct ElementArea {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Puts the unit square on a turned element inside of this area.
    pub(crate) shape: Option<Affine>,
    pub(crate) element: Arc<ElementData>,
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

#[derive(Clone)]
pub(crate) enum DisplayItem {
    Glyphs(PackedGlyphRun),
    Rect(FilledRect),
    /// A filled shape: rounded backgrounds and borders.
    Path(Box<FilledPath>),
    /// A box filled with a gradient.
    Gradient(Box<GradientPath>),
    /// A soft shadow around or inside of a box.
    Shadow(Box<ShadowItem>),
    /// A stroked line: dashed and dotted borders.
    Stroke(Box<StrokedPath>),
    Image(Box<ImageItem>),
    /// An image repeated behind a box.
    Tiles(Box<TiledImage>),
    PdfPage(Box<PdfPageItem>),
    /// The items up to the matching [`DisplayItem::PopClip`] are clipped to
    /// what the path covers (nonzero rule): `overflow: hidden`, rounded
    /// images and the sides of rounded borders.
    PushClip(VectorPath),
    PopClip,
    /// The items up to the matching [`DisplayItem::PopOpacity`] are blended
    /// as one group with this opacity, below 1.
    PushOpacity(f32),
    PopOpacity,
    /// The items up to the matching [`DisplayItem::PopTransform`] are
    /// transformed; the matrix can be inverted.
    PushTransform(Affine),
    PopTransform,
}

/// A path in page coordinates filled with one color.
#[derive(Clone)]
pub(crate) struct FilledPath {
    pub(crate) path: VectorPath,
    pub(crate) rule: FillRule,
    pub(crate) fill: Fill,
}

/// A path in page coordinates filled with a gradient (nonzero rule).
#[derive(Clone)]
pub(crate) struct GradientPath {
    pub(crate) path: VectorPath,
    pub(crate) gradient: Arc<Gradient>,
}

/// A color faded by a blurred shape: as strong as the shape, or for inset
/// shadows as strong as what the shape leaves.
#[derive(Clone)]
pub(crate) struct ShadowItem {
    /// The top left corner of the shape on the page.
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) shape: BlurredBox,
    /// Where the shadow is visible, relative to the shape (even-odd rule).
    pub(crate) area: VectorPath,
    /// Left, top, right and bottom of the area.
    #[cfg_attr(
        not(any(feature = "live-preview", feature = "viewer")),
        allow(dead_code, reason = "only the preview and the viewer read them")
    )]
    pub(crate) bounds: [f32; 4],
    pub(crate) inset: bool,
    pub(crate) fill: Fill,
}

/// A path in page coordinates stroked with one color.
#[derive(Clone)]
pub(crate) struct StrokedPath {
    pub(crate) path: VectorPath,
    pub(crate) width: f32,
    pub(crate) fill: Fill,
    pub(crate) cap: LineCap,
    /// Dash and gap lengths (an even count) and the offset.
    pub(crate) dash: Option<(Vec<f32>, f32)>,
}

/// A page of an embedded PDF (a letterhead) drawn at its own size.
#[derive(Clone)]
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
#[derive(Clone)]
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

/// An image repeated over an area.
#[derive(Clone)]
pub(crate) struct TiledImage {
    /// The first one, at the top left. A clip of its own is repeated, too.
    pub(crate) image: ImageItem,
    /// How far the next ones are to the right and below.
    pub(crate) step: [f32; 2],
    /// What the images cover, cut at its edges.
    pub(crate) area: Clip,
}

impl TiledImage {
    /// The part that is repeated: the image or, if it has one, its clip.
    pub(crate) fn cell(&self) -> Clip {
        let image = &self.image;
        image.clip.clone().unwrap_or(Clip {
            x: image.x,
            y: image.y,
            width: image.width,
            height: image.height,
        })
    }
}

/// A clipping rectangle.
#[derive(Clone)]
pub(crate) struct Clip {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

/// A filled rectangle, for example a page or box background.
#[derive(Clone)]
pub(crate) struct FilledRect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) fill: Fill,
}

/// Shaped glyphs drawn from `(x, baseline)`; `text` maps them back to Unicode.
#[derive(Clone)]
pub(crate) struct GlyphRun {
    /// The face, at its variable font instance.
    pub(crate) font: FontInstance,
    pub(crate) synthesis: FontSynthesis,
    pub(crate) size: f32,
    pub(crate) x: f32,
    pub(crate) baseline: f32,
    pub(crate) fill: Fill,
    pub(crate) text: String,
    pub(crate) glyphs: Vec<ShapedGlyph>,
}
