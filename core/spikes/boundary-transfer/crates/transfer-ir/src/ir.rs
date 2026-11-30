//! Prototype document IR shared by all transfer formats.
//!
//! The serde attributes define the JSON key names (short keys keep payloads
//! small). Node and document decoding is hand-written in `wire.rs`.

use std::borrow::Cow;

use serde::Deserialize;

use crate::cow::optional_cow;

/// The only IR schema version this prototype accepts.
pub(crate) const IR_VERSION: u32 = 1;

/// Largest integer a JavaScript number represents exactly (2^53 − 1).
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// Integer minor units arrive as JavaScript numbers; reject fractions and
/// values outside the exactly representable range.
pub(crate) fn to_int(number: f64) -> Result<i64, String> {
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
        // Exact: the value is an integer within ±2^53.
        #[allow(clippy::cast_possible_truncation)]
        Ok(number as i64)
    } else {
        Err(format!("{number} is not a safe integer amount"))
    }
}

/// Checks the invariants every decoder must enforce on a document.
pub(crate) fn validate_document(document: &Document<'_>) -> Result<(), &'static str> {
    if document.version != IR_VERSION {
        return Err("unsupported IR version");
    }
    if document
        .pages
        .iter()
        .any(|page| !matches!(page, Node::Page(_)))
    {
        return Err("top-level nodes must be pages");
    }
    Ok(())
}

/// Checks that a table has columns of equal length.
pub(crate) fn validate_columns(columns: &[Column<'_>]) -> Result<(), &'static str> {
    let Some(first) = columns.first() else {
        return Err("a table needs at least one column");
    };
    let rows = first.values.len();
    if columns.iter().any(|column| column.values.len() != rows) {
        return Err("table columns differ in length");
    }
    Ok(())
}

/// A decoded document: metadata plus one node per page.
#[derive(Debug, Clone, PartialEq)]
pub struct Document<'a> {
    /// IR schema version (`v`).
    pub version: u32,
    pub title: Option<Cow<'a, str>>,
    pub pages: Vec<Node<'a>>,
}

/// Node type tag (`t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Page,
    View,
    Text,
    Table,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node<'a> {
    Page(Element<'a>),
    View(Element<'a>),
    Text(Text<'a>),
    Table(Box<Table<'a>>),
}

/// A container node (`page` or `view`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Element<'a> {
    /// `className` string (`cls`), parsed later by the style resolver.
    pub class_name: Option<Cow<'a, str>>,
    pub style: Option<Box<Style<'a>>>,
    pub role: Option<Role>,
    pub children: Vec<Node<'a>>,
}

/// A text leaf; `text` is the content (`x`).
#[derive(Debug, Clone, PartialEq)]
pub struct Text<'a> {
    pub class_name: Option<Cow<'a, str>>,
    pub style: Option<Box<Style<'a>>>,
    pub role: Option<Role>,
    pub text: Cow<'a, str>,
}

/// A data-driven table (`Table data columns`): cells are rendered in Rust.
#[derive(Debug, Clone, PartialEq)]
pub struct Table<'a> {
    pub class_name: Option<Cow<'a, str>>,
    pub style: Option<Box<Style<'a>>>,
    pub columns: Vec<Column<'a>>,
}

impl Table<'_> {
    /// Number of data rows; every column has the same length after decoding.
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.columns.first().map_or(0, |column| column.values.len())
    }
}

/// One table column with its header and all cell values (column-major).
#[derive(Debug, Clone, PartialEq)]
pub struct Column<'a> {
    pub header: Cow<'a, str>,
    pub width: Option<f32>,
    pub align: Option<Align>,
    pub values: ColumnValues<'a>,
}

/// Cell values of one column: text (`s`) or integer minor units (`i`).
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnValues<'a> {
    Text(Vec<Cow<'a, str>>),
    Int(Vec<i64>),
}

impl ColumnValues<'_> {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Text(values) => values.len(),
            Self::Int(values) => values.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    Start,
    Center,
    End,
}

/// Semantic role, carried from v0 for tagged PDF.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    H1,
    H2,
    H3,
    P,
    Figure,
    Artifact,
}

/// Typed style fields (lengths in points). `className` is the primary API;
/// `style` carries explicit values.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Style<'a> {
    #[serde(rename = "w")]
    pub width: Option<f32>,
    #[serde(rename = "h")]
    pub height: Option<f32>,
    #[serde(rename = "p")]
    pub padding: Option<f32>,
    #[serde(rename = "m")]
    pub margin: Option<f32>,
    #[serde(rename = "fs")]
    pub font_size: Option<f32>,
    #[serde(rename = "fw")]
    pub font_weight: Option<u16>,
    #[serde(default, borrow, deserialize_with = "optional_cow")]
    pub color: Option<Cow<'a, str>>,
    #[serde(rename = "bg", default, borrow, deserialize_with = "optional_cow")]
    pub background: Option<Cow<'a, str>>,
}
