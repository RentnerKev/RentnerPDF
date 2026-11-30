//! Prototype document IR: the single model both decoders produce.
//!
//! The serialized form (canonical JSON) follows the planned contract
//! `{ v: 1, meta, pages, data, assets }` with short node keys (`t`, `cls`,
//! `c`). It is used for snapshot tests and cross-path equivalence checks.

pub mod decode;
pub mod normalize;

use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::style::Style;

/// IR schema version produced by this prototype.
pub const IR_VERSION: u32 = 1;

/// A complete document.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    /// Document metadata.
    pub meta: Meta,
    /// Pages in order.
    pub pages: Vec<Page>,
    /// Data sets referenced by data-driven tables.
    pub data: Vec<DataSet>,
    /// Asset table; bytes travel as separate buffers.
    pub assets: Vec<Asset>,
}

impl Serialize for Document {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(5))?;
        map.serialize_entry("v", &IR_VERSION)?;
        map.serialize_entry("meta", &self.meta)?;
        map.serialize_entry("pages", &self.pages)?;
        map.serialize_entry("data", &self.data)?;
        map.serialize_entry("assets", &self.assets)?;
        map.end()
    }
}

/// Document metadata.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// Document title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// BCP 47 language tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
    /// Author.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
}

/// One page template with its flow content.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Page {
    /// Paper size name such as `A4`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// `portrait` or `landscape`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orientation: Option<String>,
    /// Shared box attributes.
    #[serde(flatten)]
    pub common: Common,
    /// Header content repeated on every page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<Child>,
    /// Footer content repeated on every page.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub footer: Vec<Child>,
    /// Flow content.
    pub c: Vec<Child>,
}

/// Attributes every box can carry.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Common {
    /// Raw `className` string; parsed later by the style resolver.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cls: Option<String>,
    /// Normalized inline style.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    /// Semantic role (h1–h6, p, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Anchor id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

/// A child of a container: text or a node.
#[derive(Debug, Clone, PartialEq)]
pub enum Child {
    /// A text run (already entity-decoded).
    Text(String),
    /// An element node.
    Node(Node),
}

impl Serialize for Child {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Text(text) => serializer.serialize_str(text),
            Self::Node(node) => node.serialize(serializer),
        }
    }
}

/// Node types of the prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    /// Generic block box.
    View,
    /// Paragraph.
    Text,
    /// Inline run inside text.
    Span,
    /// Raster image (asset reference).
    Image,
    /// Table (element-based rows and/or a data set).
    Table,
    /// Table row.
    Row,
    /// Table cell.
    Cell,
    /// Current page number placeholder.
    PageNumber,
    /// Total page count placeholder.
    TotalPages,
}

impl NodeKind {
    /// Whether the node participates in inline (text) content.
    #[must_use]
    pub fn is_inline(self) -> bool {
        matches!(self, Self::Span | Self::PageNumber | Self::TotalPages)
    }
}

/// An element node.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Node type.
    pub kind: NodeKind,
    /// Shared box attributes.
    pub common: Common,
    /// Type-specific attributes.
    pub props: NodeProps,
    /// Children.
    pub c: Vec<Child>,
}

impl Node {
    /// A node without attributes or children.
    #[must_use]
    pub fn new(kind: NodeKind) -> Self {
        Self {
            kind,
            common: Common::default(),
            props: NodeProps::None,
            c: Vec::new(),
        }
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("t", &self.kind)?;
        let common = &self.common;
        if let Some(cls) = &common.cls {
            map.serialize_entry("cls", cls)?;
        }
        if let Some(style) = &common.style {
            map.serialize_entry("style", style)?;
        }
        if let Some(role) = &common.role {
            map.serialize_entry("role", role)?;
        }
        if let Some(id) = &common.id {
            map.serialize_entry("id", id)?;
        }
        match &self.props {
            NodeProps::None => {}
            NodeProps::Image { asset, alt } => {
                map.serialize_entry("asset", asset)?;
                if let Some(alt) = alt {
                    map.serialize_entry("alt", alt)?;
                }
            }
            NodeProps::Table {
                columns,
                data,
                repeat_header,
            } => {
                map.serialize_entry("columns", columns)?;
                if let Some(data) = data {
                    map.serialize_entry("data", data)?;
                }
                if *repeat_header {
                    map.serialize_entry("repeatHeader", &true)?;
                }
            }
            NodeProps::Row { header } => {
                if *header {
                    map.serialize_entry("header", &true)?;
                }
            }
            NodeProps::Cell { col_span } => {
                if let Some(col_span) = col_span {
                    map.serialize_entry("colSpan", col_span)?;
                }
            }
        }
        if !self.c.is_empty() {
            map.serialize_entry("c", &self.c)?;
        }
        map.end()
    }
}

/// Type-specific node attributes.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum NodeProps {
    /// No extra attributes.
    #[default]
    None,
    /// Image attributes.
    Image {
        /// Index into [`Document::assets`].
        asset: u32,
        /// Alternative text.
        alt: Option<String>,
    },
    /// Table attributes.
    Table {
        /// Column definitions.
        columns: Vec<Column>,
        /// Index into [`Document::data`] for data-driven rows.
        data: Option<u32>,
        /// Repeat header rows on every page.
        repeat_header: bool,
    },
    /// Row attributes.
    Row {
        /// Header row.
        header: bool,
    },
    /// Cell attributes.
    Cell {
        /// Number of columns the cell spans.
        col_span: Option<u32>,
    },
}

/// A table column definition (serializable, no functions).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Column {
    /// Property name in each data row.
    pub key: String,
    /// Header label.
    pub header: String,
    /// Track size such as `1fr` or `30mm`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    /// Horizontal alignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    /// Number format applied in Rust.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<NumberFormat>,
    /// Sum the column for running totals.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sum: bool,
}

/// Number format pattern for integer minor units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NumberFormat {
    /// Number of minor-unit digits (2 for cents).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minor_units: Option<u8>,
    /// Decimal separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimal: Option<String>,
    /// Group separator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Text before the number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Text after the number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
}

/// Row-major table data; cell order follows the table's columns.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataSet {
    /// Rows of cells.
    pub rows: Vec<Vec<CellValue>>,
}

/// One data cell.
#[derive(Debug, Clone, PartialEq)]
pub enum CellValue {
    /// Empty cell.
    Null,
    /// Number (integers stay exact, money uses minor units).
    Number(serde_json::Number),
    /// Text.
    Text(String),
}

impl Serialize for CellValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Number(number) => number.serialize(serializer),
            Self::Text(text) => serializer.serialize_str(text),
        }
    }
}

/// Asset table entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    /// Asset kind.
    pub kind: AssetKind,
    /// Byte length of the separate buffer, filled in by the decoder.
    #[serde(default)]
    pub len: u64,
}

/// Asset kinds of the prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    /// Raster image bytes.
    Image,
}

/// Size counters used by benchmarks and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Stats {
    /// Page count.
    pub pages: usize,
    /// Node count, including anonymous text nodes created by normalization.
    pub nodes: usize,
    /// UTF-8 bytes of all text runs.
    pub text_bytes: usize,
    /// Rows across all data sets.
    pub data_rows: usize,
    /// Asset count.
    pub assets: usize,
}

impl Document {
    /// Counts pages, nodes, text bytes, data rows and assets.
    #[must_use]
    pub fn stats(&self) -> Stats {
        let mut stats = Stats {
            pages: self.pages.len(),
            data_rows: self.data.iter().map(|set| set.rows.len()).sum(),
            assets: self.assets.len(),
            ..Stats::default()
        };
        for page in &self.pages {
            for children in [&page.header, &page.footer, &page.c] {
                count_children(children, &mut stats);
            }
        }
        stats
    }

    /// Canonical JSON form used by snapshot and equivalence tests.
    ///
    /// # Panics
    ///
    /// Never in practice: the IR contains only JSON-compatible values.
    #[must_use]
    pub fn to_canonical_json(&self) -> String {
        serde_json::to_string(self).expect("IR serializes to JSON")
    }
}

fn count_children(children: &[Child], stats: &mut Stats) {
    for child in children {
        match child {
            Child::Text(text) => stats.text_bytes += text.len(),
            Child::Node(node) => {
                stats.nodes += 1;
                count_children(&node.c, stats);
            }
        }
    }
}

/// Fills in asset byte lengths from the separately transferred buffers.
pub(crate) fn attach_assets(document: &mut Document, lengths: &[usize]) -> Result<(), Error> {
    if document.assets.len() != lengths.len() {
        return Err(Error::invalid(format!(
            "asset table lists {} assets but {} buffers were passed",
            document.assets.len(),
            lengths.len()
        )));
    }
    for (asset, len) in document.assets.iter_mut().zip(lengths) {
        asset.len = *len as u64;
    }
    Ok(())
}
