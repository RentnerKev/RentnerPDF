//! Decodes IR JSON bytes, or the React path's markup, and validates the
//! document against the limits and the asset buffers that travel next to
//! it. Both formats share the validation.
//!
//! Forward compatibility (04 – Architecture, "IR versioning"): the IR
//! version `v` is negotiated first, so a document of another version fails
//! with its version rather than with the first field this engine does not
//! know; within a version, unknown fields and node kinds are errors, never
//! silently dropped. Such errors name the IR path of the field they are
//! about (`pages[0].children[1].colour`).

pub(crate) mod wire;

use std::fmt::Display;

use crate::channel::{END_BYTES, VALUE_BYTES};
use crate::error::{Error, ErrorCode};
use crate::ir::{
    ChannelRange, DataChannel, Document, IR_VERSION, MAX_NUMBERING_START, MarkerSet, Node,
    PageSize, Placeholder, RegionKind, RowChild, TableChild, TableNode, TextContent, TextPart,
};
use crate::limits::Limits;
use crate::table::{
    MAX_COL_SPAN, MAX_MINOR_UNITS, MAX_ROW_SPAN, MAX_VALUE, Section, row_cells, table_columns,
};

/// The most columns a table has, as wide as the widest column span.
const MAX_TABLE_COLUMNS: usize = MAX_COL_SPAN as usize;

/// PDF page boxes must stay within 3–14,400 pt (ISO 32000-1, Annex C).
const PAGE_EDGE: std::ops::RangeInclusive<f32> = 3.0..=14_400.0;

/// Decodes IR JSON and validates it.
pub(crate) fn decode(
    input: &[u8],
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<Document, Error> {
    check_sizes(input, assets, limits)?;
    let document = Document::from_json(input)?;
    check(&document, assets, limits)?;
    Ok(document)
}

pub(crate) fn read_ir(input: &[u8]) -> Result<Document, Error> {
    let document: Document = wire::from_slice(input)
        .map_err(|error| other_version(input).unwrap_or_else(|| json_error(input, &error)))?;
    if document.v != IR_VERSION {
        return Err(unsupported_version(document.v));
    }
    Ok(document)
}

fn json_error(input: &[u8], error: &wire::ReadError) -> Error {
    let decoded = Error::new(ErrorCode::InvalidDocument, error.message(input));
    match error.path() {
        Some(path) => decoded.at(path),
        None => decoded,
    }
}

/// If typed reading fails, check whether a different IR version would
/// explain the failure. Unknown values are skipped during version negotiation.
fn other_version(input: &[u8]) -> Option<Error> {
    let mut reader = wire::Reader::new(input);
    let version = match reader.peek() {
        Some(b'{') => reader.object(|reader| {
            let mut version = None;
            while let Some(field) = reader.next_field()? {
                if field == "v" {
                    if version.is_some() {
                        return Err(reader.error("duplicate field `v`"));
                    }
                    version = Some(reader.read::<Option<u64>>()?);
                } else {
                    reader.skip()?;
                }
            }
            Ok(version.flatten())
        }),
        Some(b'[') => reader.array(|reader| {
            if reader.next_item()? {
                reader.read::<Option<u64>>()
            } else {
                Ok(None)
            }
        }),
        _ => return None,
    }
    .ok()??;
    reader.finish().ok()?;
    (version != u64::from(IR_VERSION)).then(|| unsupported_version(version))
}

fn unsupported_version(v: impl std::fmt::Display) -> Error {
    Error::new(
        ErrorCode::InvalidDocument,
        format!("IR version {v} is not supported, this engine reads version {IR_VERSION}"),
    )
    .at("v")
}

/// Decodes the React path's markup and validates it like JSON input; the
/// columnar channel's buffers come next to the markup.
pub(crate) fn decode_markup(
    input: &[u8],
    channel: Option<DataChannel>,
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<Document, Error> {
    check_sizes(input, assets, limits)?;
    let mut document = crate::markup::to_document(input, limits)?;
    document.channel = channel;
    check(&document, assets, limits)?;
    Ok(document)
}

fn check_form_fields(fields: &[crate::ir::FormField], limits: &Limits) -> Result<(), Error> {
    let mut field_names = std::collections::HashSet::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let (name, label, page, rect) = field.placement();
        let path = format!("formFields[{index}]");
        if name.trim().is_empty() || name.contains('.') || name.chars().any(char::is_control) {
            return Err(invalid(
                "a form field needs a nonblank name without periods or control characters",
                format!("{path}.name"),
            ));
        }
        if !field_names.insert(name) {
            return Err(invalid("duplicate form field name", format!("{path}.name")));
        }
        if label.trim().is_empty() || label.chars().any(char::is_control) {
            return Err(invalid(
                "a form field needs an accessible label without control characters",
                format!("{path}.label"),
            ));
        }
        if page == 0 {
            return Err(invalid(
                "physical page numbers start at 1",
                format!("{path}.page"),
            ));
        }
        if !(rect.x >= 0.0
            && rect.y >= 0.0
            && rect.width > 0.0
            && rect.height > 0.0
            && rect.x + rect.width > rect.x
            && rect.y + rect.height > rect.y)
        {
            return Err(invalid(
                "a field rectangle needs nonnegative coordinates and positive dimensions",
                format!("{path}.rect"),
            ));
        }
        if let crate::ir::FormField::Text { value, .. } = field {
            if value.len() > limits.max_text_bytes {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    "form field value exceeds the text byte limit",
                )
                .at(format!("{path}.value")));
            }
            if value.chars().any(char::is_control) {
                return Err(invalid(
                    "a single-line text field value cannot contain control characters",
                    format!("{path}.value"),
                ));
            }
        }
    }
    Ok(())
}

fn check_sizes(input: &[u8], assets: &[impl AsRef<[u8]>], limits: &Limits) -> Result<(), Error> {
    limits.check_input_sizes(input.len(), assets.iter().map(|asset| asset.as_ref().len()))
}

/// The checks both input formats share once they are a document.
fn check(document: &Document, assets: &[impl AsRef<[u8]>], limits: &Limits) -> Result<(), Error> {
    validate(document, assets, limits)?;
    crate::metadata::validate(&document.meta)?;
    crate::navigation::validate(document)?;
    crate::attachments::validate(&document.attachments)?;
    crate::standard::validate(document)
}

/// What validation checks every node against.
struct Bounds<'a> {
    limits: &'a Limits,
    assets: usize,
    channel: ChannelSizes,
    /// Validating a header or footer, where markers have no effect.
    in_region: bool,
}

/// The columnar channel's buffers: their asset indices, so no node uses
/// them as images, and how many cells each holds.
#[derive(Debug, Clone, Copy, Default)]
struct ChannelSizes {
    indices: [Option<u32>; 3],
    /// Text cells: entries of `ends`; `None` without `text` and `ends`.
    text: Option<usize>,
    /// Number cells: entries of `values`; `None` without `values`.
    values: Option<usize>,
}

fn validate(
    document: &Document,
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<(), Error> {
    if document.v != IR_VERSION {
        return Err(unsupported_version(document.v));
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
    let channel = match &document.channel {
        Some(channel) => check_channel(channel, assets.len(), |index| {
            assets.get(index).map(|asset| asset.as_ref().len())
        })?,
        None => ChannelSizes::default(),
    };
    let bounds = Bounds {
        limits,
        assets: assets.len(),
        channel,
        in_region: false,
    };
    let region_bounds = Bounds {
        in_region: true,
        ..bounds
    };
    let mut nodes = 0;
    count_parts(
        document.form_fields.len(),
        &mut nodes,
        &"formFields",
        limits,
    )?;
    check_form_fields(&document.form_fields, limits)?;
    for (index, page) in document.pages.iter().enumerate() {
        let path = &format_args!("pages[{index}]");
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
        check_class_name(page.class_name.as_deref(), path, limits)?;
        check_style(page.style.as_deref(), path, limits)?;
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
        count_nodes(&page.children, path, 1, &mut nodes, &bounds)?;
        for (slot, node) in page.regions() {
            let field = match slot.kind {
                RegionKind::Header => "header",
                RegionKind::Footer => "footer",
            };
            let (variant, dot) = slot
                .variant
                .map_or(("", ""), |variant| (variant.name(), "."));
            let region_path = &format_args!("{path}.{variant}{dot}{field}");
            count_node(region_path, 1, &mut nodes, limits)?;
            check_node(node, region_path, 1, &mut nodes, &region_bounds)?;
        }
    }
    for (index, attachment) in document.attachments.iter().enumerate() {
        check_asset(
            attachment.asset,
            &format_args!("attachments[{index}]"),
            &bounds,
        )?;
    }
    Ok(())
}

/// Class strings beyond the limits are errors, not warnings: they are never
/// written by hand and would cost parse time and cache memory.
fn check_class_name(
    class_name: Option<&str>,
    path: &dyn Display,
    limits: &Limits,
) -> Result<(), Error> {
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
    // Each class needs at least one byte, with at least one byte between classes.
    if class_name.len().div_ceil(2) <= limits.max_classes {
        return Ok(());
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

/// Validates CSS strings before inline parsing and warning construction.
fn check_style(
    style: Option<&crate::ir::Style>,
    path: &dyn Display,
    limits: &Limits,
) -> Result<(), Error> {
    let Some(style) = style else { return Ok(()) };
    let oversized = style
        .css_values()
        .any(|value| value.len() > limits.max_class_name_bytes);
    if oversized {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "an inline CSS value exceeds {} bytes",
                limits.max_class_name_bytes
            ),
        )
        .at(format!("{path}.style")));
    }
    Ok(())
}

/// Counts one node against the node and depth limits.
fn count_node(
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    limits: &Limits,
) -> Result<(), Error> {
    // A data table can add `usize::MAX` on 32-bit targets (WebAssembly).
    *nodes = nodes.saturating_add(1);
    if *nodes > limits.max_nodes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("document has more than {} nodes", limits.max_nodes),
        )
        .at(path.to_string()));
    }
    if depth > limits.max_depth {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("nodes are nested deeper than {} levels", limits.max_depth),
        )
        .at(path.to_string()));
    }
    Ok(())
}

fn count_nodes(
    children: &[Node],
    parent: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    for (index, node) in children.iter().enumerate() {
        let path = &format_args!("{parent}.children[{index}]");
        count_node(path, depth, nodes, bounds.limits)?;
        check_node(node, path, depth, nodes, bounds)?;
    }
    Ok(())
}

/// Checks one node, counted already, and its subtree.
fn check_node(
    node: &Node,
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    match node {
        Node::View(view) => {
            check_class_name(view.class_name.as_deref(), path, limits)?;
            check_style(view.style.as_deref(), path, limits)?;
            check_markers(&view.markers, false, path, bounds, nodes)?;
            count_nodes(&view.children, path, depth + 1, nodes, bounds)?;
        }
        Node::Text(text) => {
            check_class_name(text.class_name.as_deref(), path, limits)?;
            check_style(text.style.as_deref(), path, limits)?;
            check_markers(&text.markers, true, path, bounds, nodes)?;
            check_placeholders(&text.text, path, limits, nodes)?;
        }
        Node::Image(image) => {
            check_class_name(image.class_name.as_deref(), path, limits)?;
            check_style(image.style.as_deref(), path, limits)?;
            check_asset(image.asset, path, bounds)?;
            check_markers(&image.markers, false, path, bounds, nodes)?;
        }
        Node::Svg(svg) => {
            check_class_name(svg.class_name.as_deref(), path, limits)?;
            check_style(svg.style.as_deref(), path, limits)?;
            check_asset(svg.asset, path, bounds)?;
            check_markers(&svg.markers, false, path, bounds, nodes)?;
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
    path: &dyn Display,
    bounds: &Bounds<'_>,
    nodes: &mut usize,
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
    count_parts(markers.len(), nodes, path, bounds.limits)?;
    for (index, marker) in markers.iter().enumerate() {
        if marker.name.len() > bounds.limits.max_class_name_bytes {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "marker name exceeds the name byte limit",
            )
            .at(format!("{path}.markers[{index}].name")));
        }
        if marker
            .value
            .as_ref()
            .is_some_and(|value| value.len() > bounds.limits.max_text_bytes)
        {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "marker value exceeds the text byte limit",
            )
            .at(format!("{path}.markers[{index}].value")));
        }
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
fn check_placeholders(
    text: &TextContent,
    path: &dyn Display,
    limits: &Limits,
    nodes: &mut usize,
) -> Result<(), Error> {
    let TextContent::Parts(parts) = text else {
        if let TextContent::Plain(text) = text {
            crate::text::check_text_bytes(text.len(), limits.max_text_bytes)
                .map_err(|error| error.at(path.to_string()))?;
        }
        return Ok(());
    };
    count_parts(parts.len(), nodes, path, limits)?;
    let mut bytes = 0_usize;
    for (index, part) in parts.iter().enumerate() {
        if let TextPart::Text(text) = part {
            bytes = bytes.saturating_add(text.len());
            crate::text::check_text_bytes(bytes, limits.max_text_bytes)
                .map_err(|error| error.at(path.to_string()))?;
        }
        if let TextPart::Field(Placeholder::Marker(marker)) = part
            && marker.name.len() > limits.max_class_name_bytes
        {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "marker name exceeds the name byte limit",
            )
            .at(format!("{path}.text[{index}].name")));
        }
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

fn count_parts(
    count: usize,
    nodes: &mut usize,
    path: &dyn Display,
    limits: &Limits,
) -> Result<(), Error> {
    *nodes = nodes.saturating_add(count);
    if *nodes > limits.max_nodes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "document has more than {} nodes including markers and text parts",
                limits.max_nodes
            ),
        )
        .at(path.to_string()));
    }
    Ok(())
}

fn check_asset(asset: u32, path: &dyn Display, bounds: &Bounds<'_>) -> Result<(), Error> {
    if bounds.channel.indices.contains(&Some(asset)) {
        return Err(invalid(
            format!("asset {asset} holds the columnar channel's table cells"),
            format!("{path}.asset"),
        ));
    }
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

impl DataChannel {
    /// Validates channel indices and buffer lengths before copying assets.
    ///
    /// # Errors
    ///
    /// Returns `InvalidDocument` for missing, repeated or misaligned buffers.
    pub fn check_buffers(
        &self,
        count: usize,
        length: impl Fn(usize) -> Option<usize>,
    ) -> Result<(), Error> {
        check_channel(self, count, length).map(|_| ())
    }
}

/// Checks the channel's asset indices and buffer sizes; its contents are
/// validated when the render takes its buffers (`channel`).
fn check_channel(
    channel: &DataChannel,
    count: usize,
    length: impl Fn(usize) -> Option<usize>,
) -> Result<ChannelSizes, Error> {
    let buffer = |index: Option<u32>, field: &str| -> Result<Option<usize>, Error> {
        let Some(index) = index else {
            return Ok(None);
        };
        usize::try_from(index)
            .ok()
            .and_then(&length)
            .map(Some)
            .ok_or_else(|| {
                invalid(
                    format!(
                        "asset {index} does not exist; the render has {} asset buffers",
                        count
                    ),
                    format!("channel.{field}"),
                )
            })
    };
    let fields = [
        ("text", channel.text),
        ("ends", channel.ends),
        ("values", channel.values),
    ];
    for (position, (field, index)) in fields.iter().enumerate() {
        if index.is_some() && fields[..position].iter().any(|(_, other)| other == index) {
            return Err(invalid(
                "the channel's buffers must be different assets",
                format!("channel.{field}"),
            ));
        }
    }
    let text = buffer(channel.text, "text")?;
    let ends = buffer(channel.ends, "ends")?;
    let values = buffer(channel.values, "values")?;
    if text.is_some() != ends.is_some() {
        return Err(invalid(
            "the channel needs both `text` and `ends`, or neither",
            "channel".to_owned(),
        ));
    }
    let entries = |bytes: Option<usize>, size: usize, field: &str| match bytes {
        Some(bytes) if bytes % size != 0 => Err(invalid(
            format!("{bytes} bytes are not a whole number of {size}-byte entries"),
            format!("channel.{field}"),
        )),
        bytes => Ok(bytes.map(|bytes| bytes / size)),
    };
    Ok(ChannelSizes {
        indices: [channel.text, channel.ends, channel.values],
        text: entries(ends, END_BYTES, "ends")?,
        values: entries(values, VALUE_BYTES, "values")?,
    })
}

/// Validates a table: class strings, column formats, running totals that
/// have a column to sum, rows that are header or footer but not both,
/// spans and values in range, and the column count.
fn check_table(
    table: &TableNode,
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    check_class_name(table.class_name.as_deref(), path, limits)?;
    check_style(table.style.as_deref(), path, limits)?;
    check_markers(&table.markers, false, path, bounds, nodes)?;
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
        if let Some(crate::ir::StyleLength::Css(width)) = &column.width
            && width.len() > limits.max_class_name_bytes
        {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "column width exceeds the CSS value byte limit",
            )
            .at(format!("{path}.columns[{index}].width")));
        }
        if let Some(format) = &column.format {
            let max = limits.max_text_bytes.min(256);
            for (name, value) in [
                ("decimal", &format.decimal),
                ("group", &format.group),
                ("prefix", &format.prefix),
                ("suffix", &format.suffix),
            ] {
                if value.as_ref().is_some_and(|value| value.len() > max) {
                    return Err(Error::new(
                        ErrorCode::LimitExceeded,
                        format!("number format {name} exceeds {max} bytes"),
                    )
                    .at(format!("{path}.columns[{index}].format.{name}")));
                }
            }
        }
        if let Some(minor_units) = column.format.as_ref().and_then(|format| format.minor_units)
            && minor_units > MAX_MINOR_UNITS
        {
            return Err(invalid(
                format!("minorUnits is {minor_units}, at most {MAX_MINOR_UNITS} are supported"),
                format!("{path}.columns[{index}].format.minorUnits"),
            ));
        }
    }
    check_data_fields(table, path, depth, nodes, bounds)?;
    let has_sum = table.columns.iter().any(|column| column.sum == Some(true));
    if let Some(totals) = &table.running_totals {
        let totals_path = &format_args!("{path}.runningTotals");
        check_class_name(totals.class_name.as_deref(), totals_path, limits)?;
        if !has_sum {
            return Err(invalid(
                "running totals need a column with `sum: true`",
                totals_path.to_string(),
            ));
        }
    }
    if let Some(totals) = &table.totals {
        let totals_path = &format_args!("{path}.totals");
        check_class_name(totals.class_name.as_deref(), totals_path, limits)?;
        if !has_sum {
            return Err(invalid(
                "a totals row needs a column with `sum: true`",
                totals_path.to_string(),
            ));
        }
    }
    let mut has_row_spans = false;
    for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
        let row_path = &format_args!("{path}.children[{row_index}]");
        count_node(row_path, depth + 1, nodes, limits)?;
        check_class_name(row.class_name.as_deref(), row_path, limits)?;
        check_style(row.style.as_deref(), row_path, limits)?;
        if row.header == Some(true) && row.footer == Some(true) {
            return Err(invalid(
                "a row is a header or a footer row, not both",
                row_path.to_string(),
            ));
        }
        let mut row_columns = 0_usize;
        for (cell_index, cell) in row_cells(row).enumerate() {
            let cell_path = &format_args!("{row_path}.children[{cell_index}]");
            count_node(cell_path, depth + 2, nodes, limits)?;
            check_class_name(cell.class_name.as_deref(), cell_path, limits)?;
            check_style(cell.style.as_deref(), cell_path, limits)?;
            if let Some(span) = cell.col_span
                && !(1..=MAX_COL_SPAN).contains(&span)
            {
                return Err(invalid(
                    format!("colSpan is {span}, it must be 1 to {MAX_COL_SPAN}"),
                    format!("{cell_path}.colSpan"),
                ));
            }
            if let Some(span) = cell.row_span {
                if !(1..=MAX_ROW_SPAN).contains(&span) {
                    return Err(invalid(
                        format!("rowSpan is {span}, it must be 1 to {MAX_ROW_SPAN}"),
                        format!("{cell_path}.rowSpan"),
                    ));
                }
                has_row_spans |= span > 1;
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
                .at(row_path.to_string()));
            }
            count_nodes(&cell.children, cell_path, depth + 3, nodes, bounds)?;
        }
    }
    if !has_row_spans {
        return Ok(());
    }
    let columns = table_columns(table);
    if columns > MAX_TABLE_COLUMNS {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("table has {columns} columns, the limit is {MAX_TABLE_COLUMNS}"),
        )
        .at(path.to_string()));
    }
    Ok(())
}

/// Validates what is particular to data-driven tables: cells in the
/// channel within its buffers, one data kind per column, element rows
/// without row spans placed within the data rows, one custom cell per row,
/// the rows and cells against the node limit. Element tables must not use
/// the data fields.
fn check_data_fields(
    table: &TableNode,
    path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    let limits = bounds.limits;
    let Some(rows) = table.rows else {
        return check_element_fields(table, path);
    };
    let rows_count = usize::try_from(rows).unwrap_or(usize::MAX);
    check_element_rows(table, rows, path)?;
    check_classes(
        table.row_class_name.as_deref(),
        || format!("{path}.rowClassName"),
        limits,
    )?;
    check_classes(
        table.header_class_name.as_deref(),
        || format!("{path}.headerClassName"),
        limits,
    )?;
    for (index, column) in table.columns.iter().enumerate() {
        let column_path = &format_args!("{path}.columns[{index}]");
        check_class_name(column.class_name.as_deref(), column_path, limits)?;
        match (column.text, column.values) {
            (Some(_), Some(_)) => {
                return Err(invalid(
                    "a column holds `text` or `values` cells, not both",
                    column_path.to_string(),
                ));
            }
            (Some(range), None) => {
                if let Some(field) = number_field(column) {
                    return Err(invalid(
                        format!("`{field}` needs number cells (`values`), this column has text"),
                        format!("{column_path}.{field}"),
                    ));
                }
                let cells = Cells {
                    rows: rows_count,
                    available: bounds.channel.text,
                    buffer: "ends",
                };
                cells.check(range, &format_args!("{column_path}.text"))?;
            }
            (None, Some(range)) => {
                let cells = Cells {
                    rows: rows_count,
                    available: bounds.channel.values,
                    buffer: "values",
                };
                cells.check(range, &format_args!("{column_path}.values"))?;
            }
            (None, None) => {
                if column.sum == Some(true) {
                    return Err(invalid(
                        "`sum` needs number cells (`values`)",
                        format!("{column_path}.sum"),
                    ));
                }
            }
        }
        check_custom_cells(column, rows_count, column_path, depth, nodes, bounds)?;
    }
    // The header row, the body rows and the totals row with their cells
    // count like element rows, before anything is allocated for them.
    let cells_per_row = table.columns.len().saturating_add(1);
    let generated = usize::from(table.columns.iter().any(|column| column.header.is_some()))
        + usize::from(table.totals.is_some());
    let added = rows_count
        .saturating_add(generated)
        .saturating_mul(cells_per_row);
    *nodes = nodes.saturating_add(added);
    if *nodes > limits.max_nodes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "document has more than {} nodes; the data table adds {added}",
                limits.max_nodes
            ),
        )
        .at(format!("{path}.rows")));
    }
    if depth + 2 > limits.max_depth {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("nodes are nested deeper than {} levels", limits.max_depth),
        )
        .at(path.to_string()));
    }
    Ok(())
}

/// Element rows of a data table: `before` places body rows within the
/// data rows, and row spans would cross data rows.
fn check_element_rows(table: &TableNode, rows: u32, path: &dyn Display) -> Result<(), Error> {
    for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
        let row_path = format_args!("{path}.children[{index}]");
        if let Some(before) = row.before {
            if Section::of(row) != Section::Body {
                return Err(invalid(
                    "`before` places body rows; header and footer rows keep their sections",
                    format!("{row_path}.before"),
                ));
            }
            if before > rows {
                return Err(invalid(
                    format!("before is {before}, the table has {rows} data rows"),
                    format!("{row_path}.before"),
                ));
            }
        }
        for (cell_index, cell) in row_cells(row).enumerate() {
            if cell.row_span.is_some_and(|span| span > 1) {
                return Err(invalid(
                    "cells of the element rows of a data table span one row",
                    format!("{row_path}.children[{cell_index}].rowSpan"),
                ));
            }
        }
    }
    Ok(())
}

/// A column's custom cells: one per data row, placed and filled by the
/// column; their content counts like element content.
fn check_custom_cells(
    column: &crate::ir::TableColumn,
    rows: usize,
    column_path: &dyn Display,
    depth: usize,
    nodes: &mut usize,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    if column.cells.is_empty() {
        return Ok(());
    }
    let limits = bounds.limits;
    if column.cells.len() != rows {
        return Err(invalid(
            format!(
                "the column has {} cells, the table has {rows} rows",
                column.cells.len()
            ),
            format!("{column_path}.cells"),
        ));
    }
    for (row, RowChild::Cell(cell)) in column.cells.iter().enumerate() {
        let cell_path = &format_args!("{column_path}.cells[{row}]");
        check_class_name(cell.class_name.as_deref(), cell_path, limits)?;
        check_style(cell.style.as_deref(), cell_path, limits)?;
        let field = [
            ("colSpan", cell.col_span.is_some()),
            ("rowSpan", cell.row_span.is_some()),
            ("value", cell.value.is_some()),
        ]
        .into_iter()
        .find_map(|(field, set)| set.then_some(field));
        if let Some(field) = field {
            return Err(invalid(
                format!(
                    "the cells of a data table column take no `{field}`; the column places them and holds their values"
                ),
                format!("{cell_path}.{field}"),
            ));
        }
        count_nodes(&cell.children, cell_path, depth + 3, nodes, bounds)?;
    }
    Ok(())
}

/// The first field of a column that only number cells can have.
fn number_field(column: &crate::ir::TableColumn) -> Option<&'static str> {
    if column.sum == Some(true) {
        Some("sum")
    } else if column.format.is_some() {
        Some("format")
    } else {
        None
    }
}

/// Element tables must not use the fields of data-driven tables.
fn check_element_fields(table: &TableNode, path: &dyn Display) -> Result<(), Error> {
    let field = [
        ("rowClassName", table.row_class_name.is_some()),
        ("headerClassName", table.header_class_name.is_some()),
        ("totals", table.totals.is_some()),
    ]
    .into_iter()
    .find_map(|(field, set)| set.then_some(field));
    if let Some(field) = field {
        return Err(invalid(
            format!("`{field}` belongs to data-driven tables, which have `rows`"),
            format!("{path}.{field}"),
        ));
    }
    for (index, TableChild::Row(row)) in table.children.iter().enumerate() {
        if row.before.is_some() {
            return Err(invalid(
                "`before` places rows among the data rows of data-driven tables, which have `rows`",
                format!("{path}.children[{index}].before"),
            ));
        }
    }
    for (index, column) in table.columns.iter().enumerate() {
        let field = [
            ("header", column.header.is_some()),
            ("className", column.class_name.is_some()),
            ("text", column.text.is_some()),
            ("values", column.values.is_some()),
            ("cells", !column.cells.is_empty()),
        ]
        .into_iter()
        .find_map(|(field, set)| set.then_some(field));
        if let Some(field) = field {
            return Err(invalid(
                format!("`{field}` belongs to columns of data-driven tables, which have `rows`"),
                format!("{path}.columns[{index}].{field}"),
            ));
        }
    }
    Ok(())
}

/// What a column's cell range is checked against.
struct Cells {
    rows: usize,
    /// Entries in the channel buffer; `None` if the document has none.
    available: Option<usize>,
    buffer: &'static str,
}

impl Cells {
    /// One cell per row, within the channel buffer.
    fn check(&self, range: ChannelRange, field_path: &dyn Display) -> Result<(), Error> {
        let len = usize::try_from(range.len).unwrap_or(usize::MAX);
        if len != self.rows {
            return Err(invalid(
                format!(
                    "the column has {len} cells, the table has {} rows",
                    self.rows
                ),
                field_path.to_string(),
            ));
        }
        let Some(available) = self.available else {
            return Err(invalid(
                format!("the document's channel has no `{}` buffer", self.buffer),
                field_path.to_string(),
            ));
        };
        let end = usize::try_from(range.at)
            .unwrap_or(usize::MAX)
            .saturating_add(len);
        if end > available {
            return Err(invalid(
                format!(
                    "cells {} to {end} are outside the channel's `{}`, which has {available}",
                    range.at, self.buffer
                ),
                field_path.to_string(),
            ));
        }
        Ok(())
    }
}
