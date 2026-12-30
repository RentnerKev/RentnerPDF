//! Document IR v1: the JSON contract between the TypeScript API and the engine.
//!
//! These Rust types are authoritative. `examples/generate-ir-types.rs` writes
//! `web/src/ir/ir.generated.ts` from them (feature `typescript`). Lengths are
//! PDF points (1/72 in). The IR becomes stable with package version 1.0.0.

mod dataset;
mod fields;
mod form;
mod hyphenation;
mod note;
mod standard;
mod style;
mod table;
mod tagged;
mod template;
mod view;
mod xmp;

use crate::decode::wire::{
    Keyword, ReadError, ReadJson, Reader, invalid_value, one_of, quote, wire_keyword, wire_struct,
};
use crate::style::absolute_points;

pub use dataset::Dataset;
pub use fields::{
    InlineRun, MarkerField, MarkerSelect, MarkerSet, PageNumberField, PageNumberFormat,
    PageReferenceField, PageScope, Placeholder, TextContent, TextPart, TotalPagesField,
};
pub use form::{
    ButtonAction, ButtonField, CheckboxField, Field, FieldOption, FormField, FormRect,
    LabeledOption, ListField, RadioField, SelectField, TextField,
};
pub use hyphenation::Hyphenation;
pub use note::NoteNode;
pub use standard::{Attachment, FacturX, FacturXLevel, Relationship, Standard};
pub use style::{
    AlignItems, AlignSelf, BorderStyle, BreakBetween, BreakInside, Display, FlexDirection,
    FlexWrap, FontStretch, FontStyle, FontSynthesis, Hyphens, JustifyContent, LineHeight,
    ListStylePosition, ObjectFit, ObjectPosition, OverflowWrap, Style, StyleLength, TextAlign,
    TextDecoration, TextTransform, TextWrapStyle, VerticalAlign, WhiteSpace, WordBreak,
};
pub use table::{
    CellNode, ChannelRange, HeaderScope, NumberFormat, RowChild, RowNode, RunningTotals,
    TableChild, TableColumn, TableNode, TableTotals,
};
pub(crate) use template::{MAX_NUMBERING_START, RegionKind, RegionSlot, VariantKind};
pub use template::{Override, PageNumbering, PageVariant};
pub use view::{InitialLayout, InitialSidebar, InitialView, InitialZoom, ZoomFit};
pub use xmp::{XmpProperty, XmpSchema, XmpValue};

/// IR version this engine reads.
pub const IR_VERSION: u32 = 1;

/// A complete document: metadata and pages in order.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    /// IR version; must equal [`IR_VERSION`].
    pub v: u32,
    pub meta: Meta,
    pub pages: Vec<Page>,
    /// Document-local limits and exceptions for automatic hyphenation.
    pub hyphenation: Option<Hyphenation>,
    /// The columnar channel with the cells of data-driven tables.
    pub channel: Option<DataChannel>,
    /// Standards the PDF conforms to, at most one of each family, for
    /// example `["pdf-a-3b"]`.
    pub standards: Vec<Standard>,
    /// Files embedded in the PDF, in the order viewers list them.
    pub attachments: Vec<Attachment>,
    /// Text and checkbox widgets on 1-based physical output pages. Within
    /// each page they follow its links, in declaration order.
    pub form_fields: Vec<FormField>,
    /// The Factur-X / ZUGFeRD descriptor in the XMP metadata.
    pub factur_x: Option<FacturX>,
    /// Writes a tagged PDF: a structure tree in reading order (headings,
    /// paragraphs, lists, tables with their headers, figures with alt
    /// text, links), with headers, footers, page numbers and decoration
    /// marked as artifacts. Defaults to true for documents with form fields
    /// and false otherwise. The standards `pdf-ua-1`,
    /// `pdf-a-1a`, `pdf-a-2a` and `pdf-a-3a` imply it.
    pub tagged: Option<bool>,
    /// Draws the boxes of the layout over the pages, with their padding and
    /// margin, to find mistakes. The layout stays the same. The result has
    /// a `DEBUG_LAYOUT` warning, and a `standards` entry makes it an error.
    pub debug_layout: Option<bool>,
    /// How a PDF reader opens the document: the page, the zoom, the
    /// arrangement of the pages, the sidebar and the print dialog.
    pub initial_view: Option<InitialView>,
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
    debug_layout: "debugLayout" => optional,
    initial_view: "initialView" => optional,
});

impl Document {
    /// Reads the typed IR and checks its version. The engine applies asset,
    /// layout and output limits when it renders a document.
    pub fn from_json(input: &[u8]) -> Result<Self, crate::Error> {
        crate::decode::read_ir(input)
    }

    /// Whether the pages show the boxes of the layout (`debugLayout`).
    pub(crate) fn shows_layout(&self) -> bool {
        self.debug_layout == Some(true)
    }

    /// Writes a PDF that claims no standard, with the same tags.
    pub(crate) fn drop_standards(&mut self) {
        self.tagged = Some(self.is_tagged());
        self.standards.clear();
        self.factur_x = None;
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
}

/// The columnar channel (D-06): the cells of all data-driven tables of a
/// document, in asset buffers next to the JSON instead of inside it.
/// Columns reference their cells as [`ChannelRange`]s. The buffers are
/// little-endian, as JavaScript typed arrays are on every supported platform.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DataChannel {
    /// Asset index of the text cells, concatenated as one UTF-8 buffer.
    pub text: Option<u32>,
    /// Asset index of one `u32` per text cell: where it ends in `text`,
    /// in UTF-16 code units (JavaScript string lengths) from the start.
    /// A cell starts where the previous one ends.
    pub ends: Option<u32>,
    /// Asset index of one `f64` per number cell: an integer in minor units
    /// within ±(2^53 − 1), or NaN for an empty cell.
    pub values: Option<u32>,
}

wire_struct!(DataChannel {
    text: "text" => optional,
    ends: "ends" => optional,
    values: "values" => optional,
});

/// Document information for the PDF info dictionary and any XMP packet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Vec<String>,
    /// Natural language of the document as a BCP 47 tag, for example `de-DE`.
    pub lang: Option<String>,
    /// Base direction of every page, like `dir` on HTML's root element;
    /// nodes inherit it unless they set their own.
    pub dir: Option<Dir>,
    /// The application that created the content, for example `Billing 4.2`.
    /// The producer is always `RentnerPDF` with its version.
    pub creator: Option<String>,
    /// Creation date, for example `2026-12-01T09:30:00Z`: a date
    /// (`YYYY-MM-DD`) or a date and time (`THH:MM`, optional `:SS` and
    /// fraction, which is dropped) with `Z` or an offset (`+01:00`). There is
    /// no default, so the same input always gives the same bytes.
    pub creation_date: Option<String>,
    /// Date of the last change, in the form of `creationDate`, which it
    /// defaults to.
    pub modification_date: Option<String>,
    /// Custom XMP metadata: properties of the caller's own namespaces.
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
    // New fields come last: a list names the values by their position.
    modification_date: "modificationDate" => optional,
});

/// An entry of the document outline (bookmarks). Text nodes with a heading
/// role (`h1`–`h6`) get one automatically, titled with their text, at the
/// heading's level; `bookmark` adds one to any node or changes it. Entries
/// nest by level in document order and point at the node's first fragment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bookmark {
    /// The entry's text; text nodes default to their text, other nodes
    /// need one.
    pub title: Option<String>,
    /// Nesting level from 1; defaults to the heading level of a heading,
    /// else 1.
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

// `false` turns the entry off, an object sets it.
#[cfg(feature = "typescript")]
impl crate::typescript::TypeScript for BookmarkSetting {
    fn reference() -> String {
        // Every variant needs a type.
        const _: fn(&BookmarkSetting) = |value| match value {
            BookmarkSetting::Off | BookmarkSetting::Entry(_) => {}
        };
        format!("false | {}", crate::typescript::payload(Self::Entry))
    }
}

impl ReadJson for BookmarkSetting {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'{') => reader.read().map(Self::Entry),
            Some(b'f') => reader.read::<bool>().map(|_| Self::Off),
            _ => Err(reader.expected("false or a bookmark { title, level }")),
        }
    }
}

/// A page template (a section); content that does not fit continues on
/// further pages of the same size. The header sits at the top and the
/// footer at the bottom of every page's content box; the content takes the
/// space between them.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub size: PageSize,
    pub orientation: Orientation,
    /// Tailwind CSS v4 utility classes for the page box, for example `p-page`
    /// for the page margins or `bg-paper`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Box<Style>>,
    /// Index of an image or SVG in the asset buffers, drawn behind the
    /// content of every page, above its background color. The `bg-*` classes
    /// for size, position and repetition place it.
    pub background: Option<u32>,
    /// A page of an existing PDF drawn behind the content of every page of
    /// this template, for example company stationery.
    pub letterhead: Option<Letterhead>,
    /// Content at the top of every page's content box, laid out at the
    /// content width; placeholders in it show each page's values.
    pub header: Option<Box<Node>>,
    /// Content at the bottom of every page's content box.
    pub footer: Option<Box<Node>>,
    /// Overrides for the template's first page.
    pub first: Option<Box<PageVariant>>,
    /// Overrides for odd pages (page 1, 3, … of the document).
    pub odd: Option<Box<PageVariant>>,
    /// Overrides for even pages of the document.
    pub even: Option<Box<PageVariant>>,
    /// Overrides for the template's last page, the page where its content
    /// ends.
    pub last: Option<Box<PageVariant>>,
    /// Restarts or restyles the page numbers from this template on.
    pub numbering: Option<PageNumbering>,
    /// Mirrors the margins for double-sided printing: on even pages of the
    /// document, the left and right padding of the page swap places, so the
    /// inner (binding) margin is on the right; headers, footers and content
    /// keep their width and move with it. Default `false`.
    pub mirror_margins: Option<bool>,
    /// Notes in the top right corner of the template's first page.
    pub notes: Vec<NoteNode>,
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
    // New fields come last: a list names the values by their position.
    background: "background" => optional,
    notes: "notes" => default,
});

/// A page of a PDF used as page background (stationery). It is drawn at its
/// own size from the page's top left corner, above the `bg-*` color and
/// below the content; the page's padding is unaffected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letterhead {
    /// Index of the PDF file in the asset buffers passed next to the JSON
    /// (D-06).
    pub asset: u32,
    /// Page of the PDF, from 0; default 0.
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

/// A named paper size or explicit dimensions (portrait).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PageSize {
    Named(NamedPageSize),
    Custom(CustomPageSize),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(PageSize { Named, Custom });

impl ReadJson for PageSize {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'{') => reader.read().map(Self::Custom),
            Some(b'"') => {
                let name = reader.string()?;
                Self::named(&name).map_err(|message| reader.error(message))
            }
            _ => Err(reader.expected(&Self::expected())),
        }
    }
}

impl Default for PageSize {
    fn default() -> Self {
        Self::Named(NamedPageSize::A4)
    }
}

impl PageSize {
    /// The paper size `name`; the error lists what `size` takes.
    pub(crate) fn named(name: &str) -> Result<Self, String> {
        NamedPageSize::from_name(name)
            .map(Self::Named)
            .ok_or_else(|| invalid_value(&quote(name), &Self::expected()))
    }

    fn expected() -> String {
        format!(
            "{} or a size such as {{ width: \"100mm\", height: \"62mm\" }}",
            one_of(NamedPageSize::NAMES)
        )
    }

    /// Portrait width and height in points.
    #[must_use]
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Named(named) => named.dimensions(),
            Self::Custom(custom) => (custom.width.0, custom.height.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedPageSize {
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    A6,
    B4,
    B5,
    Letter,
    Legal,
    Tabloid,
}

wire_keyword!(NamedPageSize {
    "A0" => A0,
    "A1" => A1,
    "A2" => A2,
    "A3" => A3,
    "A4" => A4,
    "A5" => A5,
    "A6" => A6,
    "B4" => B4,
    "B5" => B5,
    "Letter" => Letter,
    "Legal" => Legal,
    "Tabloid" => Tabloid,
});

impl NamedPageSize {
    /// Portrait width and height in points (ISO 216 sizes rounded to 0.01 pt).
    #[must_use]
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::A0 => (2383.94, 3370.39),
            Self::A1 => (1683.78, 2383.94),
            Self::A2 => (1190.55, 1683.78),
            Self::A3 => (841.89, 1190.55),
            Self::A4 => (595.28, 841.89),
            Self::A5 => (419.53, 595.28),
            Self::A6 => (297.64, 419.53),
            Self::B4 => (708.66, 1000.63),
            Self::B5 => (498.9, 708.66),
            Self::Letter => (612.0, 792.0),
            Self::Legal => (612.0, 1008.0),
            Self::Tabloid => (792.0, 1224.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CustomPageSize {
    pub width: PageEdge,
    pub height: PageEdge,
}

wire_struct!(CustomPageSize {
    width: "width" => required,
    height: "height" => required,
});

/// The length of a page edge in points. The IR writes it as a number of
/// points or as a length with an absolute unit, such as `"100mm"`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageEdge(pub f32);

#[cfg(feature = "typescript")]
impl crate::typescript::TypeScript for PageEdge {
    fn reference() -> String {
        "number | string".to_owned()
    }
}

impl ReadJson for PageEdge {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        const EXPECTED: &str =
            "a number of points or a length such as \"100mm\" (mm, cm, in, pt or px)";
        match reader.peek() {
            Some(b'"') => {
                let text = reader.string()?;
                absolute_points(&text)
                    .map(Self)
                    .ok_or_else(|| reader.error(invalid_value(&quote(&text), EXPECTED)))
            }
            Some(b'-' | b'0'..=b'9') => reader.read().map(Self),
            _ => Err(reader.expected(EXPECTED)),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
pub enum Node {
    View(ViewNode),
    Text(TextNode),
    Image(ImageNode),
    Svg(SvgNode),
    Table(Box<TableNode>),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(Node {
    View: "t" = "view",
    Text: "t" = "text",
    Image: "t" = "image",
    Svg: "t" = "svg",
    Table: "t" = "table",
});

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
        tagged::read(reader, "t", |kind, payload| match kind {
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
pub struct ViewNode {
    pub children: Vec<Node>,
    /// Tailwind CSS v4 utility classes, for example `flex gap-4`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Box<Style>>,
    /// Index of an image or SVG in the asset buffers, drawn behind the
    /// content of the box, above its background color. The `bg-*` classes
    /// for size, position and repetition place it.
    pub background: Option<u32>,
    /// Structure role for tagged PDF: `section`, `article`, `part`, `div`,
    /// `blockquote`, `caption`, `figure` (with `alt`), `list`, `listitem`,
    /// `label`, `p`, `h1`–`h6`, `presentation` (no element of its own, the
    /// default) or `artifact` (decoration: the subtree is left out of the
    /// structure).
    pub role: Option<String>,
    /// Replacement text for assistive technology; describes a `figure`.
    pub alt: Option<String>,
    /// Language of this subtree as a BCP 47 tag.
    pub lang: Option<String>,
    /// Base direction of this subtree.
    pub dir: Option<Dir>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    pub id: Option<String>,
    /// Makes the box a link: `#id` jumps to the node with that `id`; an
    /// `http`, `https`, `mailto` or `tel` URI opens in the viewer's
    /// application. Each page fragment of the box is clickable.
    pub href: Option<String>,
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the box starts (`{ name, value }`), shown
    /// by `marker` placeholders in headers and footers.
    pub markers: Vec<MarkerSet>,
    /// `data-*` attributes, named without their prefix. The PDF never
    /// contains them; a live preview reports them for clicks.
    pub dataset: Option<Dataset>,
    /// Makes the box a field of a form. Only a button has children.
    pub field: Option<Box<Field>>,
    /// The number of the first item of a `role="list"`, by default 1.
    pub start: Option<i32>,
    /// Notes in the top right corner of the box.
    pub notes: Vec<NoteNode>,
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
    dataset: "dataset" => optional,
    field: "field" => optional,
    start: "start" => optional,
    background: "background" => optional,
    notes: "notes" => default,
});

/// A paragraph of text; `\n` starts a new line.
#[derive(Debug, Clone, PartialEq)]
pub struct TextNode {
    /// The text, or strings, inline spans and placeholders (`pageNumber`,
    /// `totalPages`, `marker`) that the engine fills per page.
    pub text: TextContent,
    /// Tailwind CSS v4 utility classes, for example `text-sm text-gray-600`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `p` (the default), `h1`–`h6`,
    /// `caption`, `blockquote`, `code`, `listitem` (an item of a `list`),
    /// `label` (a list item's bullet or number), `presentation` (the text
    /// belongs to the enclosing element) or `artifact` (decoration, left out
    /// of the structure).
    pub role: Option<String>,
    /// Language of this text as a BCP 47 tag.
    pub lang: Option<String>,
    /// Base direction of this text; `auto` detects it per line.
    pub dir: Option<Dir>,
    /// Replacement text for assistive technology.
    pub alt: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    pub id: Option<String>,
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the text starts; a marker without a value
    /// takes the text.
    pub markers: Vec<MarkerSet>,
    /// `data-*` attributes, named without their prefix. The PDF never
    /// contains them; a live preview reports them for clicks.
    pub dataset: Option<Dataset>,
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
    dataset: "dataset" => optional,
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
            dataset: None,
        }
    }
}

/// A raster image (PNG, JPEG, GIF or WebP), laid out as an atomic replaced
/// box like an HTML `<img>`: its natural size and aspect ratio come from
/// the image header (one image pixel is one CSS pixel, 0.75 pt).
#[derive(Debug, Clone, PartialEq)]
pub struct ImageNode {
    /// Index of the image bytes in the asset buffers passed next to the
    /// JSON; bytes never travel inside the IR (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-32 object-contain`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative image, which needs no `alt`.
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    pub id: Option<String>,
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the image starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    pub markers: Vec<MarkerSet>,
    /// `data-*` attributes, named without their prefix. The PDF never
    /// contains them; a live preview reports them for clicks.
    pub dataset: Option<Dataset>,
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
    dataset: "dataset" => optional,
});

/// An SVG drawn as vectors, laid out like an image: an atomic replaced box
/// whose natural size comes from the SVG's `width` and `height` (or its
/// `viewBox`), one SVG user unit per CSS pixel (0.75 pt). Text in the SVG
/// uses the engine's fonts; external files are never loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgNode {
    /// Index of the SVG markup (UTF-8) in the asset buffers passed next to
    /// the JSON (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-48 object-contain`.
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative graphic, which needs no `alt`.
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    pub id: Option<String>,
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the SVG starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    pub markers: Vec<MarkerSet>,
    /// `data-*` attributes, named without their prefix. The PDF never
    /// contains them; a live preview reports them for clicks.
    pub dataset: Option<Dataset>,
    /// Paints a drawing of one filled path, such as a QR code, with the text
    /// color of the node instead of its own.
    pub tinted: Option<bool>,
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
    dataset: "dataset" => optional,
    tinted: "tinted" => optional,
});
