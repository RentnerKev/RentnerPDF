//! Decodes IR JSON bytes and validates them against the limits.

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, IR_VERSION, Node, PageSize};
use crate::limits::Limits;

/// PDF page boxes must stay within 3–14,400 pt (ISO 32000-1, Annex C).
const PAGE_EDGE: std::ops::RangeInclusive<f32> = 3.0..=14_400.0;

pub(crate) fn decode(input: &[u8], limits: &Limits) -> Result<Document, Error> {
    if input.len() > limits.max_input_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "input has {} bytes, the limit is {}",
                input.len(),
                limits.max_input_bytes
            ),
        ));
    }
    let document: Document = serde_json::from_slice(input)
        .map_err(|error| Error::new(ErrorCode::InvalidDocument, error.to_string()))?;
    validate(&document, limits)?;
    Ok(document)
}

fn validate(document: &Document, limits: &Limits) -> Result<(), Error> {
    if document.v != IR_VERSION {
        return Err(Error::new(
            ErrorCode::InvalidDocument,
            format!(
                "IR version {} is not supported, this engine reads version {IR_VERSION}",
                document.v
            ),
        )
        .at("v"));
    }
    if document.pages.len() > limits.max_pages {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "document has {} pages, the limit is {}",
                document.pages.len(),
                limits.max_pages
            ),
        )
        .at("pages"));
    }
    let mut nodes = 0;
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        if let PageSize::Custom(custom) = page.size
            && !(PAGE_EDGE.contains(&custom.width) && PAGE_EDGE.contains(&custom.height))
        {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "page size {} × {} pt is outside 3–14400 pt",
                    custom.width, custom.height
                ),
            )
            .at(format!("{path}.size")));
        }
        count_nodes(&page.children, &path, 1, &mut nodes, limits)?;
    }
    Ok(())
}

fn count_nodes(
    children: &[Node],
    parent: &str,
    depth: usize,
    nodes: &mut usize,
    limits: &Limits,
) -> Result<(), Error> {
    for (index, node) in children.iter().enumerate() {
        let path = || format!("{parent}.children[{index}]");
        *nodes += 1;
        if *nodes > limits.max_nodes {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!("document has more than {} nodes", limits.max_nodes),
            )
            .at(path()));
        }
        if depth > limits.max_depth {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!("nodes are nested deeper than {} levels", limits.max_depth),
            )
            .at(path()));
        }
        if let Node::View(view) = node {
            count_nodes(&view.children, &path(), depth + 1, nodes, limits)?;
        }
    }
    Ok(())
}
