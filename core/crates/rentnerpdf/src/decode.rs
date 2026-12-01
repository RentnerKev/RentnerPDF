//! Decodes IR JSON bytes and validates them against the limits and the
//! asset buffers that travel next to the JSON.

use crate::error::{Error, ErrorCode};
use crate::ir::{
    Document, IR_VERSION, MAX_NUMBERING_START, MarkerSet, Node, PageSize, Placeholder, TableChild,
    TableNode, TextContent, TextPart,
};
use crate::limits::Limits;
use crate::table::{MAX_COL_SPAN, MAX_MINOR_UNITS, MAX_ROW_SPAN, MAX_VALUE, TableGrid, row_cells};

/// The most columns a table has, as wide as the widest column span.
const MAX_TABLE_COLUMNS: usize = MAX_COL_SPAN as usize;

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
    /// Validating a header or footer, where markers have no effect.
    in_region: bool,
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
    let bounds = Bounds {
        limits,
        assets,
        in_region: false,
    };
    let region_bounds = Bounds {
        in_region: true,
        ..bounds
    };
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
        for (letterhead_path, letterhead) in page.letterheads(index) {
            check_asset(letterhead.asset, &letterhead_path, &bounds)?;
        }
        if let Some(start) = page
            .numbering
            .as_ref()
            .and_then(|numbering| numbering.start)
            && !(1..=MAX_NUMBERING_START).contains(&start)
        {
            return Err(invalid(
                format!("numbering.start is {start}, it must be 1 to {MAX_NUMBERING_START}"),
                format!("{path}.numbering.start"),
            ));
        }
        count_nodes(&page.children, &path, 1, &mut nodes, &bounds)?;
        for (slot, node) in page.regions() {
            let region_path = slot.path(index);
            count_node(|| region_path.clone(), 1, &mut nodes, limits)?;
            check_node(node, &region_path, 1, &mut nodes, &region_bounds)?;
        }
    }
    Ok(())
}

/// Class strings beyond the limits are errors, not warnings: they are never
/// written by hand and would cost parse time and cache memory.
fn check_class_name(class_name: Option<&str>, path: &str, limits: &Limits) -> Result<(), Error> {
    check_classes(class_name, || format!("{path}.className"), limits)
}

/// Checks a class string; `field` is its IR path.
fn check_classes(
    class_name: Option<&str>,
    field: impl Fn() -> String,
    limits: &Limits,
) -> Result<(), Error> {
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
        .at(field()));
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
        .at(field()));
    }
    Ok(())
}

/// Counts one node against the node and depth limits.
fn count_node(
    path: impl Fn() -> String,
    depth: usize,
    nodes: &mut usize,
    limits: &Limits,
) -> Result<(), Error> {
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
    Ok(())
}

fn count_nodes(
    children: &[Node],
    parent: &str,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    for (index, node) in children.iter().enumerate() {
        let path = || format!("{parent}.children[{index}]");
        count_node(path, depth, nodes, bounds.limits)?;
        check_node(node, &path(), depth, nodes, bounds)?;
    }
    Ok(())
}

/// Checks one node, counted already, and its subtree.
fn check_node(
    node: &Node,
    path: &str,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    match node {
        Node::View(view) => {
            check_class_name(view.class_name.as_deref(), path, limits)?;
            check_markers(&view.markers, false, path, bounds)?;
            count_nodes(&view.children, path, depth + 1, nodes, bounds)?;
        }
        Node::Text(text) => {
            check_class_name(text.class_name.as_deref(), path, limits)?;
            check_markers(&text.markers, true, path, bounds)?;
            check_placeholders(&text.text, path)?;
        }
        Node::Image(image) => {
            check_class_name(image.class_name.as_deref(), path, limits)?;
            check_asset(image.asset, path, bounds)?;
        }
        Node::Svg(svg) => {
            check_class_name(svg.class_name.as_deref(), path, limits)?;
            check_asset(svg.asset, path, bounds)?;
        }
        Node::Table(table) => check_table(table, path, depth, nodes, bounds)?,
    }
    Ok(())
}

/// Markers need a name and, except on text nodes, a value; headers and
/// footers cannot set them.
fn check_markers(
    markers: &[MarkerSet],
    is_text: bool,
    path: &str,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    if markers.is_empty() {
        return Ok(());
    }
    if bounds.in_region {
        return Err(invalid(
            "headers and footers cannot set markers; set them in the page content",
            format!("{path}.markers"),
        ));
    }
    for (index, marker) in markers.iter().enumerate() {
        if marker.name.is_empty() {
            return Err(invalid(
                "a marker needs a name",
                format!("{path}.markers[{index}].name"),
            ));
        }
        if marker.value.is_none() && !is_text {
            return Err(invalid(
                "a marker of a view needs a value; only text nodes default to their text",
                format!("{path}.markers[{index}].value"),
            ));
        }
    }
    Ok(())
}

/// `marker` placeholders need a name.
fn check_placeholders(text: &TextContent, path: &str) -> Result<(), Error> {
    let TextContent::Parts(parts) = text else {
        return Ok(());
    };
    for (index, part) in parts.iter().enumerate() {
        if let TextPart::Field(Placeholder::Marker(marker)) = part
            && marker.name.is_empty()
        {
            return Err(invalid(
                "a marker placeholder needs the name of a marker",
                format!("{path}.text[{index}].name"),
            ));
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

fn invalid(message: impl Into<String>, path: String) -> Error {
    Error::new(ErrorCode::InvalidDocument, message).at(path)
}

/// Validates a table: class strings, column formats, running totals that
/// have a column to sum, rows that are header or footer but not both,
/// spans and values in range, and the column count.
fn check_table(
    table: &TableNode,
    path: &str,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    check_class_name(table.class_name.as_deref(), path, limits)?;
    check_classes(
        table.cell_class_name.as_deref(),
        || format!("{path}.cellClassName"),
        limits,
    )?;
    if table.columns.len() > MAX_TABLE_COLUMNS {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "table has {} columns, the limit is {MAX_TABLE_COLUMNS}",
                table.columns.len()
            ),
        )
        .at(format!("{path}.columns")));
    }
    for (index, column) in table.columns.iter().enumerate() {
        if let Some(minor_units) = column.format.as_ref().and_then(|format| format.minor_units)
            && minor_units > MAX_MINOR_UNITS
        {
            return Err(invalid(
                format!("minorUnits is {minor_units}, at most {MAX_MINOR_UNITS} are supported"),
                format!("{path}.columns[{index}].format.minorUnits"),
            ));
        }
    }
    if let Some(totals) = &table.running_totals {
        let totals_path = format!("{path}.runningTotals");
        check_class_name(totals.class_name.as_deref(), &totals_path, limits)?;
        if !table.columns.iter().any(|column| column.sum == Some(true)) {
            return Err(invalid(
                "running totals need a column with `sum: true`",
                totals_path,
            ));
        }
    }
    for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
        let row_path = format!("{path}.children[{row_index}]");
        count_node(|| row_path.clone(), depth + 1, nodes, limits)?;
        check_class_name(row.class_name.as_deref(), &row_path, limits)?;
        if row.header == Some(true) && row.footer == Some(true) {
            return Err(invalid(
                "a row is a header or a footer row, not both",
                row_path,
            ));
        }
        let mut row_columns = 0_usize;
        for (cell_index, cell) in row_cells(row).enumerate() {
            let cell_path = format!("{row_path}.children[{cell_index}]");
            count_node(|| cell_path.clone(), depth + 2, nodes, limits)?;
            check_class_name(cell.class_name.as_deref(), &cell_path, limits)?;
            if let Some(span) = cell.col_span
                && !(1..=MAX_COL_SPAN).contains(&span)
            {
                return Err(invalid(
                    format!("colSpan is {span}, it must be 1 to {MAX_COL_SPAN}"),
                    format!("{cell_path}.colSpan"),
                ));
            }
            if let Some(span) = cell.row_span
                && !(1..=MAX_ROW_SPAN).contains(&span)
            {
                return Err(invalid(
                    format!("rowSpan is {span}, it must be 1 to {MAX_ROW_SPAN}"),
                    format!("{cell_path}.rowSpan"),
                ));
            }
            if let Some(value) = cell.value
                && !(-MAX_VALUE..=MAX_VALUE).contains(&value)
            {
                return Err(invalid(
                    format!(
                        "value {value} is not a safe integer; use minor units within ±{MAX_VALUE}"
                    ),
                    format!("{cell_path}.value"),
                ));
            }
            row_columns += usize::from(cell.col_span.unwrap_or(1));
            if row_columns > MAX_TABLE_COLUMNS {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("the row spans more than {MAX_TABLE_COLUMNS} columns"),
                )
                .at(row_path));
            }
            count_nodes(&cell.children, &cell_path, depth + 3, nodes, bounds)?;
        }
    }
    let columns = TableGrid::new(table).columns;
    if columns > MAX_TABLE_COLUMNS {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("table has {columns} columns, the limit is {MAX_TABLE_COLUMNS}"),
        )
        .at(path.to_owned()));
    }
    Ok(())
}
