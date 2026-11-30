//! Reference only: direct N-API object conversion. napi-rs reads the
//! JavaScript tree property by property into owned Rust values, which are
//! then moved into the shared IR. Native-only by design.

use std::borrow::Cow;

use napi_derive::napi;
use transfer_ir::{Align, Column, ColumnValues, Document, Element, Node, Role, Style, Table, Text};

#[napi(object)]
pub struct JsDocument {
    pub v: u32,
    pub meta: Option<JsMeta>,
    pub pages: Vec<JsNode>,
}

#[napi(object)]
pub struct JsMeta {
    pub title: Option<String>,
}

#[napi(object)]
pub struct JsNode {
    pub t: String,
    pub cls: Option<String>,
    pub style: Option<JsStyle>,
    pub role: Option<String>,
    pub x: Option<String>,
    pub c: Option<Vec<JsNode>>,
    pub cols: Option<Vec<JsColumn>>,
}

#[napi(object)]
pub struct JsStyle {
    pub w: Option<f64>,
    pub h: Option<f64>,
    pub p: Option<f64>,
    pub m: Option<f64>,
    pub fs: Option<f64>,
    pub fw: Option<u32>,
    pub color: Option<String>,
    pub bg: Option<String>,
}

#[napi(object)]
pub struct JsColumn {
    pub h: String,
    pub w: Option<f64>,
    pub a: Option<String>,
    pub s: Option<Vec<String>>,
    pub i: Option<Vec<f64>>,
}

fn invalid(message: impl Into<String>) -> napi::Error {
    napi::Error::from_reason(format!("invalid document: {}", message.into()))
}

/// Moves the converted JavaScript tree into the shared IR.
pub fn into_document(document: JsDocument) -> napi::Result<Document<'static>> {
    if document.v != 1 {
        return Err(invalid("unsupported IR version"));
    }
    let pages = document
        .pages
        .into_iter()
        .map(into_node)
        .collect::<napi::Result<Vec<_>>>()?;
    if pages.iter().any(|page| !matches!(page, Node::Page(_))) {
        return Err(invalid("top-level nodes must be pages"));
    }
    Ok(Document {
        version: document.v,
        title: document.meta.and_then(|meta| meta.title).map(Cow::Owned),
        pages,
    })
}

#[allow(clippy::cast_possible_truncation)]
fn length(value: Option<f64>) -> Option<f32> {
    value.map(|value| value as f32)
}

fn into_style(style: JsStyle) -> napi::Result<Style<'static>> {
    Ok(Style {
        width: length(style.w),
        height: length(style.h),
        padding: length(style.p),
        margin: length(style.m),
        font_size: length(style.fs),
        font_weight: style
            .fw
            .map(|weight| u16::try_from(weight).map_err(|_| invalid("font weight out of range")))
            .transpose()?,
        color: style.color.map(Cow::Owned),
        background: style.bg.map(Cow::Owned),
    })
}

fn into_role(role: &str) -> napi::Result<Role> {
    Ok(match role {
        "h1" => Role::H1,
        "h2" => Role::H2,
        "h3" => Role::H3,
        "p" => Role::P,
        "figure" => Role::Figure,
        "artifact" => Role::Artifact,
        _ => return Err(invalid(format!("unknown role `{role}`"))),
    })
}

fn into_node(node: JsNode) -> napi::Result<Node<'static>> {
    let class_name = node.cls.map(Cow::Owned);
    let style = node.style.map(into_style).transpose()?.map(Box::new);
    let role = node.role.as_deref().map(into_role).transpose()?;
    match node.t.as_str() {
        "page" | "view" => {
            let children = node
                .c
                .unwrap_or_default()
                .into_iter()
                .map(into_node)
                .collect::<napi::Result<Vec<_>>>()?;
            let element = Element {
                class_name,
                style,
                role,
                children,
            };
            Ok(if node.t == "page" {
                Node::Page(element)
            } else {
                Node::View(element)
            })
        }
        "text" => Ok(Node::Text(Text {
            class_name,
            style,
            role,
            text: Cow::Owned(node.x.ok_or_else(|| invalid("text node without `x`"))?),
        })),
        "table" => {
            let columns = node
                .cols
                .ok_or_else(|| invalid("table node without `cols`"))?
                .into_iter()
                .map(into_column)
                .collect::<napi::Result<Vec<_>>>()?;
            let rows = columns.first().map_or(0, |column| column.values.len());
            if columns.is_empty() || columns.iter().any(|column| column.values.len() != rows) {
                return Err(invalid("table columns differ in length"));
            }
            Ok(Node::Table(Box::new(Table {
                class_name,
                style,
                columns,
            })))
        }
        other => Err(invalid(format!("unknown node type `{other}`"))),
    }
}

#[allow(clippy::cast_possible_truncation)]
fn into_int(number: f64) -> napi::Result<i64> {
    if number.fract() == 0.0 && number.abs() <= 9_007_199_254_740_991.0 {
        Ok(number as i64)
    } else {
        Err(invalid(format!("{number} is not a safe integer amount")))
    }
}

fn into_column(column: JsColumn) -> napi::Result<Column<'static>> {
    let values = match (column.s, column.i) {
        (Some(values), None) => ColumnValues::Text(values.into_iter().map(Cow::Owned).collect()),
        (None, Some(values)) => ColumnValues::Int(
            values
                .into_iter()
                .map(into_int)
                .collect::<napi::Result<Vec<_>>>()?,
        ),
        _ => return Err(invalid("a column has either `s` or `i` values")),
    };
    let align = match column.a.as_deref() {
        None => None,
        Some("start") => Some(Align::Start),
        Some("center") => Some(Align::Center),
        Some("end") => Some(Align::End),
        Some(other) => return Err(invalid(format!("unknown alignment `{other}`"))),
    };
    Ok(Column {
        header: Cow::Owned(column.h),
        width: length(column.w),
        align,
        values,
    })
}
