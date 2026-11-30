//! Parser for the React static-render dialect (D-09 option D).
//!
//! Element vocabulary (all emitted by the RentnerPDF React components):
//!
//! | Element | Attributes |
//! | --- | --- |
//! | `rpdf-document` | `title`, `lang`, `author` |
//! | `rpdf-page` | `size`, `orientation`, `class`, `style`, `id` |
//! | `rpdf-slot` | `name` (`header` or `footer`), inside a page |
//! | `rpdf-view`, `rpdf-text`, `rpdf-span` | `class`, `style`, `role`, `id` |
//! | `rpdf-image` | common + `asset` (registry index), `alt` |
//! | `rpdf-table` | common + `columns` (JSON), `data` (registry index), `repeat-header` |
//! | `rpdf-row` | common + `header` |
//! | `rpdf-cell` | common + `colspan` |
//! | `rpdf-page-number`, `rpdf-total-pages` | none |
//!
//! React's markers are handled as follows: `<!-- -->` text separators and the
//! completed-boundary markers `<!--$-->`/`<!--/$-->` are ignored (adjacent text
//! merges across them); error boundaries `<!--$!-->` and pending boundaries
//! `<!--$?-->` are rejected, as is any non-`rpdf-` element such as the
//! `<template>` and `<script>` React adds to incomplete renders.

mod entities;
mod tokenizer;

use crate::error::Error;
use crate::ir::decode::columns_from_json;
use crate::ir::{Child, Common, Document, Meta, Node, NodeKind, NodeProps, Page};
use crate::style::Style;
use tokenizer::{Attributes, Token, Tokenizer};

enum Slot {
    Header,
    Footer,
}

enum FrameKind {
    Document { meta: Meta, pages: Vec<Page> },
    Page(Box<Page>),
    Slot(Slot),
    Node(Node),
}

struct Frame<'a> {
    tag: &'a str,
    kind: FrameKind,
    children: Vec<Child>,
}

/// Parses markup into an IR document (not yet normalized).
pub fn parse(markup: &[u8]) -> Result<Document, Error> {
    let src = std::str::from_utf8(markup)
        .map_err(|error| Error::invalid("markup is not UTF-8").at_offset(error.valid_up_to()))?;
    let mut tokenizer = Tokenizer::new(src);
    let mut stack: Vec<Frame<'_>> = Vec::with_capacity(32);
    let mut document: Option<Document> = None;
    while let Some((offset, token)) = tokenizer.next_token()? {
        match token {
            Token::Comment(body) => check_comment(body, offset)?,
            Token::Text(raw) => push_text(&mut stack, raw, offset)?,
            Token::Start {
                name,
                attributes,
                self_closing,
            } => {
                if document.is_some() && stack.is_empty() {
                    return Err(unsupported_or(
                        name,
                        "content after </rpdf-document>",
                        offset,
                    ));
                }
                let kind = open(name, attributes, stack.last(), offset)?;
                stack.push(Frame {
                    tag: name,
                    kind,
                    children: Vec::new(),
                });
                if self_closing {
                    close(&mut stack, &mut document, name, offset)?;
                }
            }
            Token::End(name) => close(&mut stack, &mut document, name, offset)?,
        }
    }
    if let Some(frame) = stack.last() {
        return Err(Error::invalid(format!("unclosed <{}>", frame.tag)).at_offset(src.len()));
    }
    document.ok_or_else(|| Error::invalid("markup contains no <rpdf-document>").at_offset(0))
}

fn check_comment(body: &str, offset: usize) -> Result<(), Error> {
    if body.starts_with("$!") {
        return Err(Error::incomplete(
            "React rendered an error boundary: a component threw inside <Suspense>",
            offset,
        ));
    }
    if body.starts_with("$?") {
        return Err(Error::incomplete(
            "React left a Suspense boundary pending: the render was aborted",
            offset,
        ));
    }
    Ok(())
}

fn unsupported_or(name: &str, message: &str, offset: usize) -> Error {
    if name.starts_with("rpdf-") {
        Error::invalid(message).at_offset(offset)
    } else {
        Error::invalid(format!("unsupported element <{name}>")).at_offset(offset)
    }
}

fn push_text(stack: &mut [Frame<'_>], raw: &str, offset: usize) -> Result<(), Error> {
    let Some(frame) = stack.last_mut() else {
        if raw.trim().is_empty() {
            return Ok(());
        }
        return Err(Error::invalid("text outside <rpdf-document>").at_offset(offset));
    };
    match frame.kind {
        FrameKind::Document { .. } => {
            if raw.trim().is_empty() {
                return Ok(());
            }
            Err(Error::invalid("text directly inside <rpdf-document>").at_offset(offset))
        }
        _ => {
            let text = entities::decode(raw, offset)?;
            if let Some(Child::Text(last)) = frame.children.last_mut() {
                last.push_str(&text);
            } else {
                frame.children.push(Child::Text(text.into_owned()));
            }
            Ok(())
        }
    }
}

fn node_kind(tag: &str) -> Option<NodeKind> {
    Some(match tag {
        "rpdf-view" => NodeKind::View,
        "rpdf-text" => NodeKind::Text,
        "rpdf-span" => NodeKind::Span,
        "rpdf-image" => NodeKind::Image,
        "rpdf-table" => NodeKind::Table,
        "rpdf-row" => NodeKind::Row,
        "rpdf-cell" => NodeKind::Cell,
        "rpdf-page-number" => NodeKind::PageNumber,
        "rpdf-total-pages" => NodeKind::TotalPages,
        _ => return None,
    })
}

fn open(
    tag: &str,
    attributes: Attributes<'_>,
    parent: Option<&Frame<'_>>,
    offset: usize,
) -> Result<FrameKind, Error> {
    let parent_kind = parent.map(|frame| &frame.kind);
    let misplaced = || Error::invalid(format!("<{tag}> is not allowed here")).at_offset(offset);
    match tag {
        "rpdf-document" => {
            if parent.is_some() {
                return Err(misplaced());
            }
            let mut meta = Meta::default();
            for_each_attribute(tag, attributes, offset, |name, value| {
                match name {
                    "title" => meta.title = Some(value.into()),
                    "lang" => meta.lang = Some(value.into()),
                    "author" => meta.author = Some(value.into()),
                    _ => return Ok(false),
                }
                Ok(true)
            })?;
            Ok(FrameKind::Document {
                meta,
                pages: Vec::new(),
            })
        }
        "rpdf-page" => {
            if !matches!(parent_kind, Some(FrameKind::Document { .. })) {
                return Err(misplaced());
            }
            let mut page = Page::default();
            for_each_attribute(tag, attributes, offset, |name, value| {
                match name {
                    "size" => page.size = Some(value.into()),
                    "orientation" => page.orientation = Some(value.into()),
                    "role" => return Ok(false),
                    _ => return common_attribute(&mut page.common, name, value),
                }
                Ok(true)
            })?;
            Ok(FrameKind::Page(Box::new(page)))
        }
        "rpdf-slot" => {
            if !matches!(parent_kind, Some(FrameKind::Page(_))) {
                return Err(misplaced());
            }
            let mut slot = None;
            for_each_attribute(tag, attributes, offset, |name, value| {
                if name != "name" {
                    return Ok(false);
                }
                slot = match value {
                    "header" => Some(Slot::Header),
                    "footer" => Some(Slot::Footer),
                    _ => return Err(Error::invalid(format!("unknown slot `{value}`"))),
                };
                Ok(true)
            })?;
            let slot =
                slot.ok_or_else(|| Error::invalid("<rpdf-slot> needs a name").at_offset(offset))?;
            Ok(FrameKind::Slot(slot))
        }
        _ => {
            let Some(kind) = node_kind(tag) else {
                return Err(unsupported_or(tag, "unknown rpdf element", offset));
            };
            if matches!(parent_kind, None | Some(FrameKind::Document { .. })) {
                return Err(misplaced());
            }
            open_node(tag, kind, attributes, offset).map(FrameKind::Node)
        }
    }
}

fn open_node(
    tag: &str,
    kind: NodeKind,
    attributes: Attributes<'_>,
    offset: usize,
) -> Result<Node, Error> {
    let mut node = Node::new(kind);
    let mut asset = None;
    let mut alt = None;
    let mut columns = None;
    let mut data = None;
    let mut repeat_header = false;
    let mut header = false;
    let mut col_span = None;
    for_each_attribute(tag, attributes, offset, |name, value| {
        match (kind, name) {
            (NodeKind::PageNumber | NodeKind::TotalPages, _) => return Ok(false),
            (NodeKind::Image, "asset") => asset = Some(parse_index(name, value)?),
            (NodeKind::Image, "alt") => alt = Some(value.to_owned()),
            (NodeKind::Table, "columns") => columns = Some(columns_from_json(value)?),
            (NodeKind::Table, "data") => data = Some(parse_index(name, value)?),
            (NodeKind::Table, "repeat-header") => repeat_header = true,
            (NodeKind::Row, "header") => header = true,
            (NodeKind::Cell, "colspan") => col_span = Some(parse_index(name, value)?),
            _ => return common_attribute(&mut node.common, name, value),
        }
        Ok(true)
    })?;
    node.props = match kind {
        NodeKind::Image => NodeProps::Image {
            asset: asset
                .ok_or_else(|| Error::invalid("<rpdf-image> needs `asset`").at_offset(offset))?,
            alt,
        },
        NodeKind::Table => NodeProps::Table {
            columns: columns
                .ok_or_else(|| Error::invalid("<rpdf-table> needs `columns`").at_offset(offset))?,
            data,
            repeat_header,
        },
        NodeKind::Row => NodeProps::Row { header },
        NodeKind::Cell => NodeProps::Cell { col_span },
        _ => NodeProps::None,
    };
    Ok(node)
}

fn common_attribute(common: &mut Common, name: &str, value: &str) -> Result<bool, Error> {
    match name {
        "class" => common.cls = Some(value.to_owned()),
        "style" => {
            let style = Style::from_css(value)?;
            common.style = (!style.is_empty()).then_some(style);
        }
        "role" => common.role = Some(value.to_owned()),
        "id" => common.id = Some(value.to_owned()),
        _ => return Ok(false),
    }
    Ok(true)
}

fn parse_index(name: &str, value: &str) -> Result<u32, Error> {
    value.parse().map_err(|_| {
        Error::invalid(format!(
            "`{name}` must be a non-negative integer, got `{value}`"
        ))
    })
}

/// Decodes every attribute and hands it to `apply`, which returns `false` for
/// attributes the element does not know.
fn for_each_attribute(
    tag: &str,
    attributes: Attributes<'_>,
    offset: usize,
    mut apply: impl FnMut(&str, &str) -> Result<bool, Error>,
) -> Result<(), Error> {
    for attribute in attributes {
        let attribute = attribute?;
        let value = entities::decode(attribute.value.unwrap_or(""), offset)?;
        let known = apply(attribute.name, &value).map_err(|error| {
            if error.offset.is_some() {
                error
            } else {
                error.at_offset(offset)
            }
        })?;
        if !known {
            return Err(Error::invalid(format!(
                "unknown attribute `{}` on <{tag}>",
                attribute.name
            ))
            .at_offset(offset));
        }
    }
    Ok(())
}

fn close<'a>(
    stack: &mut Vec<Frame<'a>>,
    document: &mut Option<Document>,
    tag: &str,
    offset: usize,
) -> Result<(), Error> {
    let Some(frame) = stack.pop() else {
        return Err(Error::invalid(format!("unexpected </{tag}>")).at_offset(offset));
    };
    if frame.tag != tag {
        return Err(
            Error::invalid(format!("expected </{}>, found </{tag}>", frame.tag)).at_offset(offset),
        );
    }
    let children = frame.children;
    match frame.kind {
        FrameKind::Document { meta, pages } => {
            *document = Some(Document {
                meta,
                pages,
                ..Document::default()
            });
        }
        FrameKind::Page(mut page) => {
            page.c = children;
            if let Some(FrameKind::Document { pages, .. }) = stack.last_mut().map(|f| &mut f.kind) {
                pages.push(*page);
            }
        }
        FrameKind::Slot(slot) => {
            if let Some(FrameKind::Page(page)) = stack.last_mut().map(|f| &mut f.kind) {
                match slot {
                    Slot::Header => page.header = children,
                    Slot::Footer => page.footer = children,
                }
            }
        }
        FrameKind::Node(mut node) => {
            node.c = children;
            if let Some(parent) = stack.last_mut() {
                parent.children.push(Child::Node(node));
            }
        }
    }
    Ok(())
}
