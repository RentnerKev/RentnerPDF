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

use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Unexpected, Visitor};
use serde::{Deserialize, Deserializer};

pub use fields::{
    MarkerField, MarkerSelect, MarkerSet, PageNumberField, PageNumberFormat, PageReferenceField,
    PageScope, Placeholder, TextContent, TextPart, TotalPagesField,
};
pub use form::{FormField, FormRect};
pub use hyphenation::Hyphenation;
pub use standard::{Attachment, FacturX, FacturXLevel, Relationship, Standard};
pub use style::{
    AlignItems, AlignSelf, BorderStyle, BreakBetween, BreakInside, Display, FlexDirection,
    FlexWrap, FontStretch, FontStyle, FontSynthesis, Hyphens, JustifyContent, LineHeight,
    ObjectFit, ObjectPosition, Style, StyleLength, TextAlign, TextDecoration, TextTransform,
    TextWrapStyle, VerticalAlign,
};
pub use table::{
    CellNode, ChannelRange, HeaderScope, NumberFormat, RowChild, RowNode, RunningTotals,
    TableChild, TableColumn, TableNode, TableTotals,
};
pub(crate) use template::{MAX_NUMBERING_START, RegionKind, VariantKind};
pub use template::{Override, PageNumbering, PageVariant};
pub use xmp::{XmpProperty, XmpSchema, XmpValue};

/// IR version this engine reads.
pub const IR_VERSION: u32 = 1;

mod present {
    use serde::{Deserialize, Deserializer, de::Error};

    // Missing fields get their default, while only page variant overrides
    // interpret an explicit null as a value.
    pub(super) fn deserialize<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
    where
        D: Deserializer<'de>,
        T: Deserialize<'de>,
    {
        let value = Option::deserialize(deserializer)?;
        value
            .map(Some)
            .ok_or_else(|| D::Error::custom("omit the optional IR field instead of passing null"))
    }
}

/// A complete document: metadata and pages in order.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// IR version; must equal [`IR_VERSION`].
    pub v: u32,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Meta>", optional))]
    pub meta: Meta,
    pub pages: Vec<Page>,
    /// Document-local limits and exceptions for automatic hyphenation.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub hyphenation: Option<Hyphenation>,
    /// The columnar channel with the cells of data-driven tables.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub channel: Option<DataChannel>,
    /// Standards the PDF conforms to, at most one of each family, for
    /// example `["pdf-a-3b"]`.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Standard>>", optional))]
    pub standards: Vec<Standard>,
    /// Files embedded in the PDF, in the order viewers list them.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Attachment>>", optional))]
    pub attachments: Vec<Attachment>,
    /// Text and checkbox widgets on 1-based physical output pages. Within
    /// each page they follow its links, in declaration order.
    #[serde(default, rename = "formFields")]
    #[cfg_attr(
        feature = "typescript",
        ts(as = "Option<Vec<FormField>>", rename = "formFields", optional)
    )]
    pub form_fields: Vec<FormField>,
    /// The Factur-X / ZUGFeRD descriptor in the XMP metadata.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "facturX")]
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "facturX", optional))]
    pub factur_x: Option<FacturX>,
    /// Writes a tagged PDF: a structure tree in reading order (headings,
    /// paragraphs, lists, tables with their headers, figures with alt
    /// text, links), with headers, footers, page numbers and decoration
    /// marked as artifacts. Defaults to true for documents with form fields
    /// and false otherwise. The standards `pdf-ua-1`,
    /// `pdf-a-1a`, `pdf-a-2a` and `pdf-a-3a` imply it.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub tagged: Option<bool>,
}

impl Document {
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct DataChannel {
    /// Asset index of the text cells, concatenated as one UTF-8 buffer.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub text: Option<u32>,
    /// Asset index of one `u32` per text cell: where it ends in `text`,
    /// in UTF-16 code units (JavaScript string lengths) from the start.
    /// A cell starts where the previous one ends.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub ends: Option<u32>,
    /// Asset index of one `f64` per number cell: an integer in minor units
    /// within ±(2^53 − 1), or NaN for an empty cell.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub values: Option<u32>,
}

/// Document information written to the PDF info dictionary and XMP metadata.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Meta {
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub title: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub author: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub subject: Option<String>,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<String>>", optional))]
    pub keywords: Vec<String>,
    /// Natural language of the document as a BCP 47 tag, for example `de-DE`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of every page, like `dir` on HTML's root element;
    /// nodes inherit it unless they set their own.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// The application that created the content, for example `Billing 4.2`.
    /// The producer is always `RentnerPDF` with its version.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub creator: Option<String>,
    /// Creation date, for example `2026-12-01T09:30:00Z`: a date
    /// (`YYYY-MM-DD`) or a date and time (`THH:MM`, optional `:SS` and
    /// fraction, which is dropped) with `Z` or an offset (`+01:00`). There is
    /// no default, so the same input always gives the same bytes.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "creationDate")]
    #[cfg_attr(feature = "typescript", ts(as = "_", rename = "creationDate"))]
    pub creation_date: Option<String>,
    /// Custom XMP metadata: properties of the caller's own namespaces.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<XmpSchema>>", optional))]
    pub xmp: Vec<XmpSchema>,
}

/// An entry of the document outline (bookmarks). Text nodes with a heading
/// role (`h1`–`h6`) get one automatically, titled with their text, at the
/// heading's level; `bookmark` adds one to any node or changes it. Entries
/// nest by level in document order and point at the node's first fragment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    /// The entry's text; text nodes default to their text, other nodes
    /// need one.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub title: Option<String>,
    /// Nesting level from 1; defaults to the heading level of a heading,
    /// else 1.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub level: Option<u8>,
}

/// A node's `bookmark` field: an outline entry, or `false` for none, for
/// example for a heading that should not get its automatic entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BookmarkSetting {
    /// `false`: no outline entry, not even a heading's automatic one.
    Off,
    /// An entry, or changes to a heading's automatic one.
    Entry(Bookmark),
}

impl<'de> Deserialize<'de> for BookmarkSetting {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct SettingVisitor;

        impl<'de> Visitor<'de> for SettingVisitor {
            type Value = BookmarkSetting;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("`false` or a bookmark `{ title, level }`")
            }

            fn visit_bool<E: serde::de::Error>(self, value: bool) -> Result<Self::Value, E> {
                if value {
                    Err(E::invalid_value(Unexpected::Bool(true), &self))
                } else {
                    Ok(BookmarkSetting::Off)
                }
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Bookmark::deserialize(MapAccessDeserializer::new(map)).map(BookmarkSetting::Entry)
            }
        }

        deserializer.deserialize_any(SettingVisitor)
    }
}

/// A page template (a section); content that does not fit continues on
/// further pages of the same size. The header sits at the top and the
/// footer at the bottom of every page's content box; the content takes the
/// space between them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Page {
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<PageSize>", optional))]
    pub size: PageSize,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Orientation>", optional))]
    pub orientation: Orientation,
    /// Tailwind CSS v4 utility classes for the page box, for example `p-page`
    /// for the page margins or `bg-paper`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "className")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub style: Option<Box<Style>>,
    /// A page of an existing PDF drawn behind the content of every page of
    /// this template, for example company stationery.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub letterhead: Option<Letterhead>,
    /// Content at the top of every page's content box, laid out at the
    /// content width; placeholders in it show each page's values.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub header: Option<Box<Node>>,
    /// Content at the bottom of every page's content box.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub footer: Option<Box<Node>>,
    /// Overrides for the template's first page.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub first: Option<Box<PageVariant>>,
    /// Overrides for odd pages (page 1, 3, … of the document).
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub odd: Option<Box<PageVariant>>,
    /// Overrides for even pages of the document.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub even: Option<Box<PageVariant>>,
    /// Overrides for the template's last page, the page where its content
    /// ends.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub last: Option<Box<PageVariant>>,
    /// Restarts or restyles the page numbers from this template on.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub numbering: Option<PageNumbering>,
    /// Mirrors the margins for double-sided printing: on even pages of the
    /// document, the left and right padding of the page swap places, so the
    /// inner (binding) margin is on the right; headers, footers and content
    /// keep their width and move with it. Default `false`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "mirrorMargins")]
    #[cfg_attr(feature = "typescript", ts(as = "_", optional))]
    pub mirror_margins: Option<bool>,
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
}

/// A page of a PDF used as page background (stationery). It is drawn at its
/// own size from the page's top left corner, above the `bg-*` color and
/// below the content; the page's padding is unaffected.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct Letterhead {
    /// Index of the PDF file in the asset buffers passed next to the JSON
    /// (D-06).
    pub asset: u32,
    /// Page of the PDF, from 0; default 0.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub page: Option<u32>,
}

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
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(untagged)]
pub enum PageSize {
    Named(NamedPageSize),
    Custom(CustomPageSize),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub enum NamedPageSize {
    A3,
    A4,
    A5,
    Letter,
    Legal,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CustomPageSize {
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

/// Base direction of a subtree, as the HTML `dir` attribute: the paragraph
/// direction of its text (where `start` alignment begins, how bidi text is
/// ordered), the direction of flex rows, grid and table columns and logical
/// sides (`ps-*`, `ms-*`, `start-*`), and the `rtl:`/`ltr:` variants. `auto`
/// takes the direction of the first strong character: per line of a text
/// node, and from the first text inside for a container. Without any `dir`,
/// layout runs left to right and each line of text detects its own
/// direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Ltr,
    Rtl,
    Auto,
}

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
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum NodeKind {
    View,
    Text,
    Image,
    Svg,
    Table,
}

impl<'de> Deserialize<'de> for Node {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        tagged::deserialize(deserializer)
    }
}

impl tagged::Tagged for Node {
    type Kind = NodeKind;

    const EXPECTING: &'static str = "a node such as {\"t\":\"view\"}";

    fn read<'de, D: Deserializer<'de>>(kind: NodeKind, fields: D) -> Result<Self, D::Error> {
        Ok(match kind {
            NodeKind::View => Self::View(ViewNode::deserialize(fields)?),
            NodeKind::Text => Self::Text(TextNode::deserialize(fields)?),
            NodeKind::Image => Self::Image(ImageNode::deserialize(fields)?),
            NodeKind::Svg => Self::Svg(SvgNode::deserialize(fields)?),
            NodeKind::Table => Self::Table(Box::deserialize(fields)?),
        })
    }
}

/// A generic box that groups children; with `href` it is a link.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct ViewNode {
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<Node>>", optional))]
    pub children: Vec<Node>,
    /// Tailwind CSS v4 utility classes, for example `flex gap-4`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "className")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `section`, `article`, `part`, `div`,
    /// `blockquote`, `caption`, `figure` (with `alt`), `list`, `listitem`,
    /// `label`, `p`, `h1`–`h6`, `presentation` (no element of its own, the
    /// default) or `artifact` (decoration: the subtree is left out of the
    /// structure).
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Replacement text for assistive technology; describes a `figure`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Language of this subtree as a BCP 47 tag.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of this subtree.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    /// Makes the box a link: `#id` jumps to the node with that `id`; an
    /// `http`, `https`, `mailto` or `tel` URI opens in the viewer's
    /// application. Each page fragment of the box is clickable.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub href: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the box starts (`{ name, value }`), shown
    /// by `marker` placeholders in headers and footers.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

/// A paragraph of text; `\n` starts a new line.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct TextNode {
    /// The text, or strings and placeholders (`pageNumber`, `totalPages`,
    /// `marker`) that the engine fills per page.
    pub text: TextContent,
    /// Tailwind CSS v4 utility classes, for example `text-sm text-gray-600`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "className")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `p` (the default), `h1`–`h6`,
    /// `caption`, `blockquote`, `code`, `label` (a list item's bullet or
    /// number), `presentation` (the text belongs to the enclosing element)
    /// or `artifact` (decoration, left out of the structure).
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Language of this text as a BCP 47 tag.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub lang: Option<String>,
    /// Base direction of this text; `auto` detects it per line.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub dir: Option<Dir>,
    /// Replacement text for assistive technology.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the text starts; a marker without a value
    /// takes the text.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

/// A raster image (PNG, JPEG, GIF or WebP), laid out as an atomic replaced
/// box like an HTML `<img>`: its natural size and aspect ratio come from
/// the image header (one image pixel is one CSS pixel, 0.75 pt).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct ImageNode {
    /// Index of the image bytes in the asset buffers passed next to the
    /// JSON; bytes never travel inside the IR (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-32 object-contain`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "className")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative image, which needs no `alt`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the image starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}

/// An SVG drawn as vectors, laid out like an image: an atomic replaced box
/// whose natural size comes from the SVG's `width` and `height` (or its
/// `viewBox`), one SVG user unit per CSS pixel (0.75 pt). Text in the SVG
/// uses the engine's fonts; external files are never loaded.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct SvgNode {
    /// Index of the SVG markup (UTF-8) in the asset buffers passed next to
    /// the JSON (D-06).
    pub asset: u32,
    /// Replacement text for assistive technology.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub alt: Option<String>,
    /// Tailwind CSS v4 utility classes, for example `w-48 object-contain`.
    #[serde(default, with = "crate::ir::present")]
    #[serde(rename = "className")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub class_name: Option<String>,
    /// Typed style properties; they win over `className` like inline styles.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `figure` (the default) or
    /// `artifact` for a decorative graphic, which needs no `alt`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub role: Option<String>,
    /// Anchor name that links (`#id`) and the outline point to; unique in
    /// the document.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub id: Option<String>,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(type = "false | Bookmark", optional))]
    pub bookmark: Option<BookmarkSetting>,
    /// Running markers set where the SVG starts (`{ name, value }`),
    /// shown by `marker` placeholders in headers and footers.
    #[serde(default)]
    #[cfg_attr(feature = "typescript", ts(as = "Option<Vec<MarkerSet>>", optional))]
    pub markers: Vec<MarkerSet>,
}
