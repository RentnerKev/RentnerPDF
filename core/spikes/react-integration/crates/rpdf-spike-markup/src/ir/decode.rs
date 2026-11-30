//! JSON decoding for the IR (paths A and B) and the markup side channel.

use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use super::{
    Asset, CellValue, Child, Column, Common, DataSet, Document, IR_VERSION, Meta, Node, NodeKind,
    NodeProps, Page,
};
use crate::error::Error;
use crate::style::Style;

/// The per-render registry that travels next to React markup.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideChannel {
    /// Data sets for data-driven tables.
    #[serde(default)]
    pub data: Vec<DataSet>,
    /// Asset metadata; bytes travel as separate buffers.
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDocument {
    v: u32,
    #[serde(default)]
    meta: Meta,
    pages: Vec<RawPage>,
    #[serde(default)]
    data: Vec<DataSet>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPage {
    size: Option<String>,
    orientation: Option<String>,
    cls: Option<String>,
    style: Option<Style>,
    id: Option<String>,
    #[serde(default)]
    header: Vec<Child>,
    #[serde(default)]
    footer: Vec<Child>,
    #[serde(default)]
    c: Vec<Child>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNode {
    t: NodeKind,
    cls: Option<String>,
    style: Option<Style>,
    role: Option<String>,
    id: Option<String>,
    asset: Option<u32>,
    alt: Option<String>,
    columns: Option<Vec<Column>>,
    data: Option<u32>,
    #[serde(rename = "repeatHeader")]
    repeat_header: Option<bool>,
    header: Option<bool>,
    #[serde(rename = "colSpan")]
    col_span: Option<u32>,
    #[serde(default)]
    c: Vec<Child>,
}

/// Decodes a complete JSON IR document (not yet normalized).
pub fn document_from_json(json: &str) -> Result<Document, Error> {
    let raw: RawDocument = serde_json::from_str(json).map_err(json_error)?;
    if raw.v != IR_VERSION {
        return Err(Error::invalid(format!(
            "unsupported IR version {} (expected {IR_VERSION})",
            raw.v
        )));
    }
    Ok(Document {
        meta: raw.meta,
        pages: raw.pages.into_iter().map(page_from_raw).collect(),
        data: raw.data,
        assets: raw.assets,
    })
}

/// Decodes the side channel of a React render.
pub fn side_channel_from_json(json: &str) -> Result<SideChannel, Error> {
    if json.is_empty() {
        return Ok(SideChannel::default());
    }
    serde_json::from_str(json).map_err(json_error)
}

/// Decodes the `columns` attribute of a table element.
pub fn columns_from_json(json: &str) -> Result<Vec<Column>, Error> {
    serde_json::from_str(json).map_err(json_error)
}

fn json_error(error: serde_json::Error) -> Error {
    Error::invalid(format!("JSON: {error}"))
}

fn page_from_raw(raw: RawPage) -> Page {
    Page {
        size: raw.size,
        orientation: raw.orientation,
        common: Common {
            cls: raw.cls,
            style: raw.style,
            role: None,
            id: raw.id,
        },
        header: raw.header,
        footer: raw.footer,
        c: raw.c,
    }
}

fn node_from_raw(raw: RawNode) -> Result<Node, String> {
    let foreign = [
        ("asset", raw.asset.is_some() && raw.t != NodeKind::Image),
        ("alt", raw.alt.is_some() && raw.t != NodeKind::Image),
        ("columns", raw.columns.is_some() && raw.t != NodeKind::Table),
        ("data", raw.data.is_some() && raw.t != NodeKind::Table),
        (
            "repeatHeader",
            raw.repeat_header.is_some() && raw.t != NodeKind::Table,
        ),
        ("header", raw.header.is_some() && raw.t != NodeKind::Row),
        ("colSpan", raw.col_span.is_some() && raw.t != NodeKind::Cell),
    ];
    if let Some((name, _)) = foreign.iter().find(|(_, misplaced)| *misplaced) {
        return Err(format!("`{name}` is not allowed on a `{:?}` node", raw.t));
    }
    let props = match raw.t {
        NodeKind::Image => NodeProps::Image {
            asset: raw.asset.ok_or("image node needs `asset`")?,
            alt: raw.alt,
        },
        NodeKind::Table => NodeProps::Table {
            columns: raw.columns.ok_or("table node needs `columns`")?,
            data: raw.data,
            repeat_header: raw.repeat_header.unwrap_or(false),
        },
        NodeKind::Row => NodeProps::Row {
            header: raw.header.unwrap_or(false),
        },
        NodeKind::Cell => NodeProps::Cell {
            col_span: raw.col_span,
        },
        _ => NodeProps::None,
    };
    Ok(Node {
        kind: raw.t,
        common: Common {
            cls: raw.cls,
            style: raw.style,
            role: raw.role,
            id: raw.id,
        },
        props,
        c: raw.c,
    })
}

impl<'de> Deserialize<'de> for Child {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(ChildVisitor)
    }
}

struct ChildVisitor;

impl<'de> Visitor<'de> for ChildVisitor {
    type Value = Child;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a text string or a node object")
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<Child, E> {
        Ok(Child::Text(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<Child, E> {
        Ok(Child::Text(text))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Child, A::Error> {
        let raw = RawNode::deserialize(MapAccessDeserializer::new(map))?;
        node_from_raw(raw)
            .map(Child::Node)
            .map_err(de::Error::custom)
    }
}

impl<'de> Deserialize<'de> for CellValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(CellVisitor)
    }
}

struct CellVisitor;

impl<'de> Visitor<'de> for CellVisitor {
    type Value = CellValue;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a string, a number or null")
    }

    fn visit_unit<E: de::Error>(self) -> Result<CellValue, E> {
        Ok(CellValue::Null)
    }

    fn visit_none<E: de::Error>(self) -> Result<CellValue, E> {
        Ok(CellValue::Null)
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<CellValue, E> {
        Ok(CellValue::Number(value.into()))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<CellValue, E> {
        Ok(CellValue::Number(value.into()))
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<CellValue, E> {
        serde_json::Number::from_f64(value)
            .map(CellValue::Number)
            .ok_or_else(|| E::custom("non-finite number"))
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<CellValue, E> {
        Ok(CellValue::Text(text.to_owned()))
    }

    fn visit_string<E: de::Error>(self, text: String) -> Result<CellValue, E> {
        Ok(CellValue::Text(text))
    }
}
