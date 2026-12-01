//! Decodes IR JSON bytes and validates them against the limits and the
//! asset buffers that travel next to the JSON.

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, IR_VERSION, Node, PageSize};
use crate::limits::Limits;

/// PDF page boxes must stay within 3–14,400 pt (ISO 32000-1, Annex C).
const PAGE_EDGE: std::ops::RangeInclusive<f32> = 3.0..=14_400.0;

pub(crate) fn decode(input: &[u8], assets: &[Vec<u8>], limits: &Limits) -> Result<Document, Error> {
    let asset_bytes = assets
        .iter()
        .map(Vec::len)
        .fold(0_usize, usize::saturating_add);
    if asset_bytes > limits.max_asset_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "assets have {asset_bytes} bytes, the limit is {}",
                limits.max_asset_bytes
            ),
        ));
    }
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
    validate(&document, assets.len(), limits)?;
    crate::metadata::validate(&document.meta)?;
    crate::navigation::validate(&document)?;
    Ok(document)
}

/// What validation checks every node against.
struct Bounds<'a> {
    limits: &'a Limits,
    assets: usize,
}

fn validate(document: &Document, assets: usize, limits: &Limits) -> Result<(), Error> {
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
    let bounds = Bounds { limits, assets };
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
        check_class_name(page.class_name.as_deref(), &path, limits)?;
        if let Some(letterhead) = &page.letterhead {
            check_asset(letterhead.asset, &format!("{path}.letterhead"), &bounds)?;
        }
        count_nodes(&page.children, &path, 1, &mut nodes, &bounds)?;
    }
    Ok(())
}

/// Class strings beyond the limits are errors, not warnings: they are never
/// written by hand and would cost parse time and cache memory.
fn check_class_name(class_name: Option<&str>, path: &str, limits: &Limits) -> Result<(), Error> {
    let Some(class_name) = class_name else {
        return Ok(());
    };
    if class_name.len() > limits.max_class_name_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "className has {} bytes, the limit is {}",
                class_name.len(),
                limits.max_class_name_bytes
            ),
        )
        .at(format!("{path}.className")));
    }
    let classes = class_name.split_whitespace().count();
    if classes > limits.max_classes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "className has {classes} classes, the limit is {}",
                limits.max_classes
            ),
        )
        .at(format!("{path}.className")));
    }
    Ok(())
}

fn count_nodes(
    children: &[Node],
    parent: &str,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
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
        match node {
            Node::View(view) => {
                check_class_name(view.class_name.as_deref(), &path(), limits)?;
                count_nodes(&view.children, &path(), depth + 1, nodes, bounds)?;
            }
            Node::Text(text) => check_class_name(text.class_name.as_deref(), &path(), limits)?,
            Node::Image(image) => {
                check_class_name(image.class_name.as_deref(), &path(), limits)?;
                check_asset(image.asset, &path(), bounds)?;
            }
            Node::Svg(svg) => {
                check_class_name(svg.class_name.as_deref(), &path(), limits)?;
                check_asset(svg.asset, &path(), bounds)?;
            }
        }
    }
    Ok(())
}

fn check_asset(asset: u32, path: &str, bounds: &Bounds<'_>) -> Result<(), Error> {
    if usize::try_from(asset).is_ok_and(|asset| asset < bounds.assets) {
        return Ok(());
    }
    Err(Error::new(
        ErrorCode::InvalidDocument,
        format!(
            "asset {asset} does not exist; the render has {} asset buffers",
            bounds.assets
        ),
    )
    .at(format!("{path}.asset")))
}
