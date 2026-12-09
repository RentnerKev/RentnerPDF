//! Document IR v1: the JSON contract between the TypeScript API and the engine.
//!
//! These Rust types are authoritative. `examples/generate-ir-types.rs` derives
//! `web/src/ir/ir.generated.ts` from them (feature `typescript`). Lengths are
//! PDF points (1/72 in). The IR becomes stable with package version 1.0.0.

mod fields;
mod form;
mod hyphenation;
mod standard;
mod style;
mod table;
mod tagged;
mod template;
mod xmp;

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};

pub use fields::{
    InlineRun, MarkerField, MarkerSelect, MarkerSet, PageNumberField, PageNumberFormat,
    PageReferenceField, PageScope, Placeholder, TextContent, TextPart, TotalPagesField,
};
pub use form::{FormField, FormRect};
pub use hyphenation::Hyphenation;
pub use standard::{Attachment, FacturX, FacturXLevel, Relationship, Standard};
pub use style::{
    AlignItems, AlignSelf, BorderStyle, BreakBetween, BreakInside, Display, FlexDirection,
    FlexWrap, FontStretch, FontStyle, FontSynthesis, Hyphens, JustifyContent, LineHeight,
    ObjectFit, ObjectPosition, OverflowWrap, Style, StyleLength, TextAlign, TextDecoration,
    TextTransform, TextWrapStyle, VerticalAlign, WhiteSpace, WordBreak,
};
pub use table::{
    CellNode, ChannelRange, HeaderScope, NumberFormat, RowChild, RowNode, RunningTotals,
    TableChild, TableColumn, TableNode, TableTotals,
};
pub(crate) use template::{MAX_NUMBERING_START, RegionKind, RegionSlot, VariantKind};
pub use template::{Override, PageNumbering, PageVariant};
pub use xmp::{XmpProperty, XmpSchema, XmpValue};

/// IR version this engine reads.
pub const IR_VERSION: u32 = 1;

/// A complete document: metadata and pages in order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Document {
    /// IR version; must equal [`IR_VERSION`].
    pub v: u32,
    #[cfg_attr(feature = "typescript", ts(as = "Option<Meta>", optional))]
    pub meta: Meta,
    pub pages: Vec<Page>,
    /// Document-local limits and exceptions for automatic hyphenation.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub hyphenation: Option<Hyphenation>,
    /// The columnar channel with the cells of data-driven tables.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub channel: Option<DataChannel>,
    /// Standards the PDF conforms to, at most one of each family, for
    /// example `["pdf-a-3b"]`.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Standard>>", optional))]
    pub standards: Vec<Standard>,
    /// Files embedded in the PDF, in the order viewers list them.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Attachment>>", optional))]
    pub attachments: Vec<Attachment>,
    /// Text and checkbox widgets on 1-based physical output pages. Within
    /// each page they follow its links, in declaration order.
    #[cfg_attr(
        feature = "typescript",
        ts(as = "Option<Vec<FormField>>", rename = "formFields", optional)
    )]
    pub form_fields: Vec<FormField>,
    /// The Factur-X / ZUGFeRD descriptor in the XMP metadata.
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "facturX", optional))]
    pub factur_x: Option<FacturX>,
    /// Writes a tagged PDF: a structure tree in reading order (headings,
    /// paragraphs, lists, tables with their headers, figures with alt
    /// text, links), with headers, footers, page numbers and decoration
    /// marked as artifacts. Defaults to true for documents with form fields
    /// and false otherwise. The standards `pdf-ua-1`,
    /// `pdf-a-1a`, `pdf-a-2a` and `pdf-a-3a` imply it.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub tagged: Option<bool>,
}

wire_struct!(Document {
    v: "v" => required,
    meta: "meta" => default,
    pages: "pages" => required,
    hyphenation: "hyphenation" => optional,
    channel: "channel" => optional,
    standards: "standards" => default,
    attachments: "attachments" => default,
    form_fields: "formFields" => default,
    factur_x: "facturX" => optional,
    tagged: "tagged" => optional,
});

impl Document {
    /// Reads the typed IR and checks its version. The engine applies asset,
    /// layout and output limits when it renders a document.
    pub fn from_json(input: &[u8]) -> Result<Self, crate::Error> {
        crate::decode::read_ir(input)
    }

    /// Whether the PDF gets a structure tree (`tagged`, PDF/UA-1 or an
    /// accessible PDF/A level).
    #[must_use]
    pub fn is_tagged(&self) -> bool {
        self.tagged.unwrap_or(!self.form_fields.is_empty())
            || self
                .standards
                .iter()
                .any(|standard| standard.requires_tagging())
    }

    /// Whether the document selects PDF/UA-1.
    #[must_use]
    pub fn is_pdfua(&self) -> bool {
        self.standards.contains(&Standard::PdfUa1)
    }
}

/// The columnar channel (D-06): the cells of all data-driven tables of a
/// document, in asset buffers next to the JSON instead of inside it.
/// Columns reference their cells as [`ChannelRange`]s. The buffers are
/// little-endian, as JavaScript typed arrays are on every supported platform.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct DataChannel {
    /// Asset index of the text cells, concatenated as one UTF-8 buffer.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text: Option<u32>,
    /// Asset index of one `u32` per text cell: where it ends in `text`,
    /// in UTF-16 code units (JavaScript string lengths) from the start.
    /// A cell starts where the previous one ends.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub ends: Option<u32>,
    /// Asset index of one `f64` per number cell: an integer in minor units
    /// within ±(2^53 − 1), or NaN for an empty cell.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub values: Option<u32>,
}

wire_struct!(DataChannel {
    text: "text" => optional,
    ends: "ends" => optional,
    values: "values" => optional,
});

/// Document information for the PDF info dictionary and any XMP packet.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct Meta {
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub title: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub author: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub subject: Option<String>,
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<String>>", optional))]
    pub keywords: Vec<String>,
    /// Natural language of the document as a BCP 47 tag, for example `de-DE`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of every page, like `dir` on HTML's root element;
    /// nodes inherit it unless they set their own.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// The application that created the content, for example `Billing 4.2`.
    /// The producer is always `RentnerPDF` with its version.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub creator: Option<String>,
    /// Creation date, for example `2026-12-01T09:30:00Z`: a date
    /// (`YYYY-MM-DD`) or a date and time (`THH:MM`, optional `:SS` and
    /// fraction, which is dropped) with `Z` or an offset (`+01:00`). There is
    /// no default, so the same input always gives the same bytes.
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "creationDate"))]
    pub creation_date: Option<String>,
    /// Custom XMP metadata: properties of the caller's own namespaces.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<XmpSchema>>", optional))]
    pub xmp: Vec<XmpSchema>,
}

wire_struct!(Meta {
    title: "title" => optional,
    author: "author" => optional,
    subject: "subject" => optional,
    keywords: "keywords" => default,
    lang: "lang" => optional,
    dir: "dir" => optional,
    creator: "creator" => optional,
    creation_date: "creationDate" => optional,
    xmp: "xmp" => default,
});

/// An entry of the document outline (bookmarks). Text nodes with a heading
/// role (`h1`–`h6`) get one automatically, titled with their text, at the
/// heading's level; `bookmark` adds one to any node or changes it. Entries
/// nest by level in document order and point at the node's first fragment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct Bookmark {
    /// The entry's text; text nodes default to their text, other nodes
    /// need one.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub title: Option<String>,
    /// Nesting level from 1; defaults to the heading level of a heading,
    /// else 1.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub level: Option<u8>,
}

wire_struct!(Bookmark {
    title: "title" => optional,
    level: "level" => optional,
});

/// A node's `bookmark` field: an outline entry, or `false` for none, for
/// example for a heading that should not get its automatic entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkSetting {
    /// `false`: no outline entry, not even a heading's automatic one.
    Off,
    /// An entry, or changes to a heading's automatic one.
    Entry(Bookmark),
}

impl ReadJson for BookmarkSetting {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'{') => reader.read().map(Self::Entry),
            Some(b'f' | b't') => {
                if reader.read::<bool>()? {
                    Err(reader
                        .error("invalid value: boolean `true`, expected `false` or a bookmark"))
                } else {
                    Ok(Self::Off)
                }
            }
            _ => Err(reader.expected("`false` or a bookmark `{ title, level }`")),
        }
    }
}

/// A page template (a section); content that does not fit continues on
/// further pages of the same size. The header sits at the top and the
/// footer at the bottom of every page's content box; the content takes the
/// space between them.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct Page {
    #[cfg_attr(feature = "typescript", ts(as = "Option<PageSize>", optional))]
    pub size: PageSize,
    #[cfg_attr(feature = "typescript", ts(as = "Option<Orientation>", optional))]
    pub orientation: Orientation,
    /// Tailwind CSS v4 utility classes for the page box, for example `p-page`
    /// for the page margins or `bg-paper`.
    #[cfg_attr(feature = "typescript", ts(rename = "className"))]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub style: Option<Box<Style>>,
    /// A page of an existing PDF drawn behind the content of every page of
    /// this template, for example company stationery.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub letterhead: Option<Letterhead>,
    /// Content at the top of every page's content box, laid out at the
    /// content width; placeholders in it show each page's values.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub header: Option<Box<Node>>,
    /// Content at the bottom of every page's content box.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub footer: Option<Box<Node>>,
    /// Overrides for the template's first page.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub first: Option<Box<PageVariant>>,
    /// Overrides for odd pages (page 1, 3, … of the document).
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub odd: Option<Box<PageVariant>>,
    /// Overrides for even pages of the document.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub even: Option<Box<PageVariant>>,
    /// Overrides for the template's last page, the page where its content
    /// ends.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub last: Option<Box<PageVariant>>,
    /// Restarts or restyles the page numbers from this template on.
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub numbering: Option<PageNumbering>,
    /// Mirrors the margins for double-sided printing: on even pages of the
    /// document, the left and right padding of the page swap places, so the
    /// inner (binding) margin is on the right; headers, footers and content
    /// keep their width and move with it. Default `false`.
    #[cfg_attr(feature = "typescript", ts(rename = "mirrorMargins"))]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub mirror_margins: Option<bool>,
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
}

wire_struct!(Page {
    size: "size" => default,
    orientation: "orientation" => default,
    class_name: "className" => optional,
    style: "style" => optional,
    letterhead: "letterhead" => optional,
    header: "header" => optional,
    footer: "footer" => optional,
    first: "first" => optional,
    odd: "odd" => optional,
    even: "even" => optional,
    last: "last" => optional,
    numbering: "numbering" => optional,
    mirror_margins: "mirrorMargins" => optional,
    children: "children" => default,
});

/// A page of a PDF used as page background (stationery). It is drawn at its
/// own size from the page's top left corner, above the `bg-*` color and
/// below the content; the page's padding is unaffected.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct Letterhead {
    /// Index of the PDF file in the asset buffers passed next to the JSON
    /// (D-06).
    pub asset: u32,
    /// Page of the PDF, from 0; default 0.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub page: Option<u32>,
}

wire_struct!(Letterhead {
    asset: "asset" => required,
    page: "page" => optional,
});

impl Page {
    /// Width and height in points with the orientation applied.
    #[must_use]
    pub fn dimensions(&self) -> (f32, f32) {
        let (width, height) = self.size.dimensions();
        match self.orientation {
            Orientation::Portrait => (width, height),
            Orientation::Landscape => (height, width),
        }
    }
}

/// A named paper size or explicit dimensions in points (portrait).
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(untagged))]
pub enum PageSize {
    Named(NamedPageSize),
    Custom(CustomPageSize),
}

impl ReadJson for PageSize {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        let mut probe = *reader;
        if let Ok(named) = probe.read() {
            *reader = probe;
            return Ok(Self::Named(named));
        }
        let mut probe = *reader;
        if let Ok(custom) = probe.read() {
            *reader = probe;
            return Ok(Self::Custom(custom));
        }
        reader.buffered_value()?;
        Err(reader.value_error("data did not match any variant of untagged enum PageSize"))
    }
}

impl Default for PageSize {
    fn default() -> Self {
        Self::Named(NamedPageSize::A4)
    }
}

impl PageSize {
    /// Portrait width and height in points.
    #[must_use]
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Named(named) => named.dimensions(),
            Self::Custom(custom) => (custom.width, custom.height),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum NamedPageSize {
    A3,
    A4,
    A5,
    Letter,
    Legal,
}

wire_keyword!(NamedPageSize {
    "A3" => A3,
    "A4" => A4,
    "A5" => A5,
    "Letter" => Letter,
    "Legal" => Legal,
});

impl NamedPageSize {
    /// Portrait width and height in points (ISO 216 sizes rounded to 0.01 pt).
    #[must_use]
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::A3 => (841.89, 1190.55),
            Self::A4 => (595.28, 841.89),
            Self::A5 => (419.53, 595.28),
            Self::Letter => (612.0, 792.0),
            Self::Legal => (612.0, 1008.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct CustomPageSize {
    pub width: f32,
    pub height: f32,
}

wire_struct!(CustomPageSize {
    width: "width" => required,
    height: "height" => required,
});

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(rename_all = "lowercase"))]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

wire_keyword!(Orientation {
    "portrait" => Portrait,
    "landscape" => Landscape,
});

/// Base direction of a subtree, as the HTML `dir` attribute: the paragraph
/// direction of its text (where `start` alignment begins, how bidi text is
/// ordered), the direction of flex rows, grid and table columns and logical
/// sides (`ps-*`, `ms-*`, `start-*`), and the `rtl:`/`ltr:` variants. `auto`
/// takes the direction of the first strong character: per line of a text
/// node, and from the first text inside for a container. Without any `dir`,
/// layout runs left to right and each line of text detects its own
/// direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[cfg_attr(feature = "typescript", ts(rename_all = "lowercase"))]
pub enum Dir {
    Ltr,
    Rtl,
    Auto,
}

wire_keyword!(Dir {
    "ltr" => Ltr,
    "rtl" => Rtl,
    "auto" => Auto,
});

/// A content node; `t` selects the kind.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(tag = "t", rename_all = "lowercase")
)]
pub enum Node {
    View(ViewNode),
    Text(TextNode),
    Image(ImageNode),
    Svg(SvgNode),
    Table(Box<TableNode>),
}

/// The kinds of [`Node`] as written in `t`.
enum NodeKind {
    View,
    Text,
    Image,
    Svg,
    Table,
}

wire_keyword!(NodeKind {
    "view" => View,
    "text" => Text,
    "image" => Image,
    "svg" => Svg,
    "table" => Table,
});

impl ReadJson for Node {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        tagged::read(reader, |kind, payload| match kind {
            NodeKind::View => payload.read().map(Self::View),
            NodeKind::Text => payload.read().map(Self::Text),
            NodeKind::Image => payload.read().map(Self::Image),
            NodeKind::Svg => payload.read().map(Self::Svg),
            NodeKind::Table => payload.read().map(Self::Table),
        })
    }
}

/// A generic box that groups children; with `href` it is a link.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct ViewNode {
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
    /// Tailwind CSS v4 utility classes, for example `flex gap-4`.
    #[cfg_attr(feature = "typescript", ts(rename = "className"))]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `section`, `article`, `part`, `div`,
    /// `blockquote`, `caption`, `figure` (with `alt`), `list`, `listitem`,
    /// `label`, `p`, `h1`–`h6`, `presentation` (no element of its own, the
    /// default) or `artifact` (decoration: the subtree is left out of the
    /// structure).
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Replacement text for assistive technology; describes a `figure`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Language of this subtree as a BCP 47 tag.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of this subtree.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    /// Makes the box a link: `#id` jumps to the node with that `id`; an
    /// `http`, `https`, `mailto` or `tel` URI opens in the viewer's
    /// application. Each page fragment of the box is clickable.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub href: Option<String>,
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the box starts (`{ name, value }`), shown
    /// by `marker` placeholders in headers and footers.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

wire_struct!(ViewNode {
    children: "children" => default,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    alt: "alt" => optional,
    lang: "lang" => optional,
    dir: "dir" => optional,
    id: "id" => optional,
    href: "href" => optional,
    bookmark: "bookmark" => optional,
    markers: "markers" => default,
});

/// A paragraph of text; `\n` starts a new line.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct TextNode {
    /// The text, or strings, inline spans and placeholders (`pageNumber`,
    /// `totalPages`, `marker`) that the engine fills per page.
    pub text: TextContent,
    /// Tailwind CSS v4 utility classes, for example `text-sm text-gray-600`.
    #[cfg_attr(feature = "typescript", ts(rename = "className"))]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `p` (the default), `h1`–`h6`,
    /// `caption`, `blockquote`, `code`, `label` (a list item's bullet or
    /// number), `presentation` (the text belongs to the enclosing element)
    /// or `artifact` (decoration, left out of the structure).
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Language of this text as a BCP 47 tag.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of this text; `auto` detects it per line.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// Replacement text for assistive technology.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the text starts; a marker without a value
    /// takes the text.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

wire_struct!(TextNode {
    text: "text" => required,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    lang: "lang" => optional,
    dir: "dir" => optional,
    alt: "alt" => optional,
    id: "id" => optional,
    bookmark: "bookmark" => optional,
    markers: "markers" => default,
});

impl TextNode {
    /// A text node with only its text: no classes, style or attributes.
    pub(crate) fn new(text: TextContent) -> Self {
        Self {
            text,
            class_name: None,
            style: None,
            role: None,
            lang: None,
            dir: None,
            alt: None,
            id: None,
            bookmark: None,
            markers: Vec::new(),
        }
    }
}

/// A raster image (PNG, JPEG, GIF or WebP), laid out as an atomic replaced
/// box like an HTML `<img>`: its natural size and aspect ratio come from
/// the image header (one image pixel is one CSS pixel, 0.75 pt).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct ImageNode {
    /// Index of the image bytes in the asset buffers passed next to the
    /// JSON; bytes never travel inside the IR (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-32 object-contain`.
    #[cfg_attr(feature = "typescript", ts(rename = "className"))]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative image, which needs no `alt`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the image starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

wire_struct!(ImageNode {
    asset: "asset" => required,
    alt: "alt" => optional,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    id: "id" => optional,
    bookmark: "bookmark" => optional,
    markers: "markers" => default,
});

/// An SVG drawn as vectors, laid out like an image: an atomic replaced box
/// whose natural size comes from the SVG's `width` and `height` (or its
/// `viewBox`), one SVG user unit per CSS pixel (0.75 pt). Text in the SVG
/// uses the engine's fonts; external files are never loaded.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
pub struct SvgNode {
    /// Index of the SVG markup (UTF-8) in the asset buffers passed next to
    /// the JSON (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-48 object-contain`.
    #[cfg_attr(feature = "typescript", ts(rename = "className"))]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative graphic, which needs no `alt`.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the SVG starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

wire_struct!(SvgNode {
    asset: "asset" => required,
    alt: "alt" => optional,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    id: "id" => optional,
    bookmark: "bookmark" => optional,
    markers: "markers" => default,
});
