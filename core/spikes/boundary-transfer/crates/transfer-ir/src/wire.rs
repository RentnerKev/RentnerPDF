//! serde decoding shared by the self-describing formats: JSON, JSON with a
//! columnar channel, and MessagePack.
//!
//! Nodes are decoded by hand-written visitors instead of
//! `#[serde(tag = "t")]`, which would buffer every node into an intermediate
//! value. The encoder always writes `t` first, so the node kind is known
//! before the remaining fields arrive.

use std::borrow::Cow;
use std::fmt;

use serde::Deserialize;
use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::cow::{Str, optional_cow};
use crate::ir::{
    Align, Column, ColumnValues, Document, Element, Kind, Node, Role, Style, Table, Text, to_int,
    validate_columns, validate_document,
};

/// Resolves column references (`{"at": n, "len": n}`) against data that
/// travels outside the structural payload.
pub(crate) trait ColumnSource<'de> {
    fn text(&self, at: usize, len: usize) -> Result<Vec<Cow<'de, str>>, String>;
    fn int(&self, at: usize, len: usize) -> Result<Vec<i64>, String>;
}

/// Decoding context; `source` is `None` for self-contained payloads.
#[derive(Clone, Copy)]
pub(crate) struct Context<'c, 'de> {
    pub(crate) source: Option<&'c dyn ColumnSource<'de>>,
}

/// Integer cell in minor units. msgpackr writes integers beyond 32 bits as
/// float64, so integral floats within ±2^53 are accepted as well.
struct Int(i64);

impl<'de> Deserialize<'de> for Int {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(IntVisitor)
    }
}

struct IntVisitor;

impl Visitor<'_> for IntVisitor {
    type Value = Int;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an integer amount")
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        Ok(Int(value))
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        i64::try_from(value)
            .map(Int)
            .map_err(|_| E::custom("integer amount out of range"))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Self::Value, E> {
        to_int(value).map(Int).map_err(E::custom)
    }
}

pub(crate) struct DocumentSeed<'c, 'de>(pub(crate) Context<'c, 'de>);

impl<'de> DeserializeSeed<'de> for DocumentSeed<'_, 'de> {
    type Value = Document<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(DocumentVisitor(self.0))
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum DocumentKey {
    V,
    Meta,
    Pages,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Meta<'a> {
    #[serde(default, borrow, deserialize_with = "optional_cow")]
    title: Option<Cow<'a, str>>,
}

struct DocumentVisitor<'c, 'de>(Context<'c, 'de>);

impl<'de> Visitor<'de> for DocumentVisitor<'_, 'de> {
    type Value = Document<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a document object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut version = None;
        let mut title = None;
        let mut pages = Vec::new();
        while let Some(key) = map.next_key()? {
            match key {
                DocumentKey::V => version = Some(map.next_value::<u32>()?),
                DocumentKey::Meta => title = map.next_value::<Meta<'de>>()?.title,
                DocumentKey::Pages => pages = map.next_value_seed(NodesSeed(self.0))?,
                DocumentKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let document = Document {
            version: version.ok_or_else(|| de::Error::missing_field("v"))?,
            title,
            pages,
        };
        validate_document(&document).map_err(de::Error::custom)?;
        Ok(document)
    }
}

struct NodesSeed<'c, 'de>(Context<'c, 'de>);

impl<'de> DeserializeSeed<'de> for NodesSeed<'_, 'de> {
    type Value = Vec<Node<'de>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for NodesSeed<'_, 'de> {
    type Value = Vec<Node<'de>>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an array of nodes")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut nodes = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(node) = seq.next_element_seed(NodeSeed(self.0))? {
            nodes.push(node);
        }
        Ok(nodes)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum NodeKey {
    T,
    Cls,
    Style,
    Role,
    X,
    C,
    Cols,
    #[serde(other)]
    Other,
}

struct NodeSeed<'c, 'de>(Context<'c, 'de>);

impl<'de> DeserializeSeed<'de> for NodeSeed<'_, 'de> {
    type Value = Node<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for NodeSeed<'_, 'de> {
    type Value = Node<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a node object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let kind = match map.next_key()? {
            Some(NodeKey::T) => map.next_value::<Kind>()?,
            _ => return Err(de::Error::custom("node type `t` must be the first field")),
        };
        let mut class_name = None;
        let mut style = None;
        let mut role = None;
        let mut text = None;
        let mut children = None;
        let mut columns = None;
        while let Some(key) = map.next_key()? {
            match key {
                NodeKey::T => return Err(de::Error::duplicate_field("t")),
                NodeKey::Cls => class_name = Some(map.next_value::<Str<'de>>()?.0),
                NodeKey::Style => style = Some(Box::new(map.next_value::<Style<'de>>()?)),
                NodeKey::Role => role = Some(map.next_value::<Role>()?),
                NodeKey::X => text = Some(map.next_value::<Str<'de>>()?.0),
                NodeKey::C => children = Some(map.next_value_seed(NodesSeed(self.0))?),
                NodeKey::Cols => columns = Some(map.next_value_seed(ColumnsSeed(self.0))?),
                NodeKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        match kind {
            Kind::Page | Kind::View => {
                let element = Element {
                    class_name,
                    style,
                    role,
                    children: children.unwrap_or_default(),
                };
                Ok(if kind == Kind::Page {
                    Node::Page(element)
                } else {
                    Node::View(element)
                })
            }
            Kind::Text => {
                if children.is_some() || columns.is_some() {
                    return Err(de::Error::custom("text nodes have no children or columns"));
                }
                Ok(Node::Text(Text {
                    class_name,
                    style,
                    role,
                    text: text.ok_or_else(|| de::Error::missing_field("x"))?,
                }))
            }
            Kind::Table => {
                if children.is_some() || text.is_some() {
                    return Err(de::Error::custom("table nodes have no children or text"));
                }
                let columns = columns.ok_or_else(|| de::Error::missing_field("cols"))?;
                validate_columns(&columns).map_err(de::Error::custom)?;
                Ok(Node::Table(Box::new(Table {
                    class_name,
                    style,
                    columns,
                })))
            }
        }
    }
}

struct ColumnsSeed<'c, 'de>(Context<'c, 'de>);

impl<'de> DeserializeSeed<'de> for ColumnsSeed<'_, 'de> {
    type Value = Vec<Column<'de>>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ColumnsSeed<'_, 'de> {
    type Value = Vec<Column<'de>>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an array of table columns")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let mut columns = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(64));
        while let Some(column) = seq.next_element_seed(ColumnSeed(self.0))? {
            columns.push(column);
        }
        Ok(columns)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum ColumnKey {
    H,
    W,
    A,
    S,
    I,
    #[serde(other)]
    Other,
}

struct ColumnSeed<'c, 'de>(Context<'c, 'de>);

impl<'de> DeserializeSeed<'de> for ColumnSeed<'_, 'de> {
    type Value = Column<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_map(self)
    }
}

impl<'de> Visitor<'de> for ColumnSeed<'_, 'de> {
    type Value = Column<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a table column object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut header = None;
        let mut width = None;
        let mut align = None;
        let mut values = None;
        while let Some(key) = map.next_key()? {
            match key {
                ColumnKey::H => header = Some(map.next_value::<Str<'de>>()?.0),
                ColumnKey::W => width = Some(map.next_value::<f32>()?),
                ColumnKey::A => align = Some(map.next_value::<Align>()?),
                ColumnKey::S | ColumnKey::I if values.is_some() => {
                    return Err(de::Error::custom("a column has either `s` or `i` values"));
                }
                ColumnKey::S | ColumnKey::I => {
                    values = Some(map.next_value_seed(ValuesSeed {
                        context: self.0,
                        int: matches!(key, ColumnKey::I),
                    })?);
                }
                ColumnKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(Column {
            header: header.ok_or_else(|| de::Error::missing_field("h"))?,
            width,
            align,
            values: values.ok_or_else(|| de::Error::missing_field("s` or `i"))?,
        })
    }
}

/// Column values: an inline array, or a reference into the column source.
struct ValuesSeed<'c, 'de> {
    context: Context<'c, 'de>,
    int: bool,
}

impl<'de> DeserializeSeed<'de> for ValuesSeed<'_, 'de> {
    type Value = ColumnValues<'de>;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Self::Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier, rename_all = "lowercase")]
enum RefKey {
    At,
    Len,
    #[serde(other)]
    Other,
}

impl<'de> Visitor<'de> for ValuesSeed<'_, 'de> {
    type Value = ColumnValues<'de>;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an array of column values or a channel reference")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
        let capacity = seq.size_hint().unwrap_or(0).min(1 << 16);
        if self.int {
            let mut values = Vec::with_capacity(capacity);
            while let Some(Int(value)) = seq.next_element()? {
                values.push(value);
            }
            Ok(ColumnValues::Int(values))
        } else {
            let mut values = Vec::with_capacity(capacity);
            while let Some(value) = seq.next_element::<Str<'de>>()? {
                values.push(value.0);
            }
            Ok(ColumnValues::Text(values))
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let Some(source) = self.context.source else {
            return Err(de::Error::custom(
                "column reference without a columnar channel",
            ));
        };
        let mut at = None;
        let mut len = None;
        while let Some(key) = map.next_key()? {
            match key {
                RefKey::At => at = Some(map.next_value::<usize>()?),
                RefKey::Len => len = Some(map.next_value::<usize>()?),
                RefKey::Other => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        let at = at.ok_or_else(|| de::Error::missing_field("at"))?;
        let len = len.ok_or_else(|| de::Error::missing_field("len"))?;
        if self.int {
            source
                .int(at, len)
                .map(ColumnValues::Int)
                .map_err(de::Error::custom)
        } else {
            source
                .text(at, len)
                .map(ColumnValues::Text)
                .map_err(de::Error::custom)
        }
    }
}
