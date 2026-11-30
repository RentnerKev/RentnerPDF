//! Normalization and validation shared by both decoders.
//!
//! Rules (applied identically to JSON and markup input):
//! - adjacent text runs merge (React separates them with `<!-- -->`);
//! - in block containers (page areas, `view`, `cell`) a run of inline content
//!   becomes an anonymous `text` node, like a CSS anonymous block box; runs
//!   that contain only whitespace are dropped;
//! - `text` and `span` accept inline content only;
//! - tables contain rows, rows contain cells, and cell spans must add up to the
//!   column count; data sets must match the column count;
//! - asset and data indices must exist.

use std::fmt;

use super::{Child, DataSet, Document, Node, NodeKind, NodeProps};
use crate::error::Error;

struct Context<'a> {
    data: &'a [DataSet],
    asset_count: usize,
}

/// A node path kept on the stack; formatted only when an error occurs.
#[derive(Clone, Copy)]
struct Path<'a> {
    parent: Option<&'a Path<'a>>,
    name: &'static str,
    index: Option<usize>,
}

impl<'a> Path<'a> {
    /// The path of element `index` in the list this path points to.
    fn at(&'a self, index: usize) -> Path<'a> {
        self.child("", Some(index))
    }

    /// The path of a node's children list.
    fn children(&'a self) -> Path<'a> {
        self.child("c", None)
    }

    fn child(&'a self, name: &'static str, index: Option<usize>) -> Path<'a> {
        Path {
            parent: Some(self),
            name,
            index,
        }
    }
}

impl fmt::Display for Path<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(parent) = self.parent {
            write!(f, "{parent}")?;
            if !self.name.is_empty() {
                f.write_str(".")?;
            }
        }
        f.write_str(self.name)?;
        if let Some(index) = self.index {
            write!(f, "[{index}]")?;
        }
        Ok(())
    }
}

fn fail(path: &Path<'_>, message: impl Into<String>) -> Error {
    Error::invalid(message).at_path(&path.to_string())
}

/// Normalizes and validates a decoded document in place.
pub fn normalize(document: &mut Document) -> Result<(), Error> {
    let Document {
        pages,
        data,
        assets,
        ..
    } = document;
    let context = Context {
        data,
        asset_count: assets.len(),
    };
    for (index, page) in pages.iter_mut().enumerate() {
        let path = Path {
            parent: None,
            name: "pages",
            index: Some(index),
        };
        block(&mut page.header, &path.child("header", None), &context)?;
        block(&mut page.footer, &path.child("footer", None), &context)?;
        block(&mut page.c, &path.child("c", None), &context)?;
    }
    Ok(())
}

fn is_inline(child: &Child) -> bool {
    match child {
        Child::Text(_) => true,
        Child::Node(node) => node.kind.is_inline(),
    }
}

fn is_blank(children: &[Child]) -> bool {
    children
        .iter()
        .all(|child| matches!(child, Child::Text(text) if text.trim().is_empty()))
}

fn push_merged(out: &mut Vec<Child>, child: Child) {
    if let Child::Text(text) = &child
        && let Some(Child::Text(last)) = out.last_mut()
    {
        last.push_str(text);
        return;
    }
    out.push(child);
}

fn flush_run(run: &mut Vec<Child>, out: &mut Vec<Child>) {
    if run.is_empty() {
        return;
    }
    if is_blank(run) {
        run.clear();
        return;
    }
    let mut text = Node::new(NodeKind::Text);
    text.c = std::mem::take(run);
    out.push(Child::Node(text));
}

/// Block container: wraps inline runs into anonymous text nodes.
fn block(children: &mut Vec<Child>, path: &Path<'_>, context: &Context<'_>) -> Result<(), Error> {
    if !children.iter().any(is_inline) {
        for (index, child) in children.iter_mut().enumerate() {
            if let Child::Node(node) = child {
                block_child(node, &path.at(index), context)?;
            }
        }
        return Ok(());
    }
    if children.iter().all(is_inline) {
        // Common for cells and simple views: one anonymous text, no run buffer.
        if is_blank(children) {
            children.clear();
            return Ok(());
        }
        inline(children, path, context)?;
        let mut text = Node::new(NodeKind::Text);
        text.c = std::mem::take(children);
        children.push(Child::Node(text));
        return Ok(());
    }
    let mut out = Vec::with_capacity(children.len());
    let mut run = Vec::new();
    for (index, child) in std::mem::take(children).into_iter().enumerate() {
        let child_path = path.at(index);
        match child {
            Child::Node(mut node) if node.kind.is_inline() => {
                inline_node(&mut node, &child_path, context)?;
                run.push(Child::Node(node));
            }
            Child::Node(mut node) => {
                flush_run(&mut run, &mut out);
                block_child(&mut node, &child_path, context)?;
                out.push(Child::Node(node));
            }
            text => push_merged(&mut run, text),
        }
    }
    flush_run(&mut run, &mut out);
    *children = out;
    Ok(())
}

fn block_child(node: &mut Node, path: &Path<'_>, context: &Context<'_>) -> Result<(), Error> {
    match node.kind {
        NodeKind::View => block(&mut node.c, &path.children(), context),
        NodeKind::Text => inline(&mut node.c, &path.children(), context),
        NodeKind::Image => {
            leaf(node, path)?;
            if let NodeProps::Image { asset, .. } = node.props
                && asset as usize >= context.asset_count
            {
                return Err(fail(path, format!("asset {asset} does not exist")));
            }
            Ok(())
        }
        NodeKind::Table => table(node, path, context),
        kind => Err(fail(
            path,
            format!("`{kind:?}` is not allowed in a block container"),
        )),
    }
}

/// Inline container (`text`, `span`): merges text, rejects blocks.
fn inline(children: &mut Vec<Child>, path: &Path<'_>, context: &Context<'_>) -> Result<(), Error> {
    let needs_merge = children
        .windows(2)
        .any(|pair| matches!(pair, [Child::Text(_), Child::Text(_)]));
    if needs_merge {
        let mut out = Vec::with_capacity(children.len());
        for child in std::mem::take(children) {
            push_merged(&mut out, child);
        }
        *children = out;
    }
    for (index, child) in children.iter_mut().enumerate() {
        if let Child::Node(node) = child {
            let child_path = path.at(index);
            if !node.kind.is_inline() {
                return Err(fail(
                    &child_path,
                    format!("`{:?}` is not allowed inside text", node.kind),
                ));
            }
            inline_node(node, &child_path, context)?;
        }
    }
    Ok(())
}

fn inline_node(node: &mut Node, path: &Path<'_>, context: &Context<'_>) -> Result<(), Error> {
    match node.kind {
        NodeKind::Span => inline(&mut node.c, &path.children(), context),
        _ => leaf(node, path),
    }
}

fn leaf(node: &mut Node, path: &Path<'_>) -> Result<(), Error> {
    if !is_blank(&node.c) {
        return Err(fail(
            path,
            format!("`{:?}` cannot have children", node.kind),
        ));
    }
    node.c.clear();
    Ok(())
}

fn table(node: &mut Node, path: &Path<'_>, context: &Context<'_>) -> Result<(), Error> {
    let NodeProps::Table { columns, data, .. } = &node.props else {
        return Err(fail(path, "table without table attributes"));
    };
    let width = columns.len();
    if width == 0 {
        return Err(fail(path, "table needs at least one column"));
    }
    if let Some(index) = *data {
        let Some(set) = context.data.get(index as usize) else {
            return Err(fail(path, format!("data set {index} does not exist")));
        };
        if let Some(row) = set.rows.iter().position(|row| row.len() != width) {
            return Err(fail(
                path,
                format!("data set {index} row {row} does not have {width} cells"),
            ));
        }
    }
    let rows_path = path.children();
    retain_nodes(&mut node.c, &rows_path, NodeKind::Row)?;
    for (index, child) in node.c.iter_mut().enumerate() {
        let Child::Node(row) = child else { continue };
        let row_path = rows_path.at(index);
        let cells_path = row_path.children();
        retain_nodes(&mut row.c, &cells_path, NodeKind::Cell)?;
        let mut span = 0;
        for (cell_index, cell) in row.c.iter_mut().enumerate() {
            let Child::Node(cell) = cell else { continue };
            if let NodeProps::Cell { col_span } = cell.props {
                span += col_span.unwrap_or(1) as usize;
            }
            block(&mut cell.c, &cells_path.at(cell_index).children(), context)?;
        }
        if span != width {
            return Err(fail(
                &row_path,
                format!("row spans {span} columns, table has {width}"),
            ));
        }
    }
    Ok(())
}

/// Keeps only nodes of `kind`; whitespace text is dropped, anything else fails.
fn retain_nodes(children: &mut Vec<Child>, path: &Path<'_>, kind: NodeKind) -> Result<(), Error> {
    for (index, child) in children.iter().enumerate() {
        let valid = match child {
            Child::Text(text) => text.trim().is_empty(),
            Child::Node(node) => node.kind == kind,
        };
        if !valid {
            return Err(fail(
                &path.at(index),
                format!("only `{kind:?}` children are allowed here"),
            ));
        }
    }
    children.retain(|child| matches!(child, Child::Node(_)));
    Ok(())
}
