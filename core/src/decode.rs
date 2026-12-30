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

mod forms;
mod table;
pub(crate) mod wire;

use std::cell::RefCell;
use std::fmt::Display;

use crate::channel::{END_BYTES, VALUE_BYTES};
use crate::error::{Error, ErrorCode, invalid};
use crate::ir::{
    DataChannel, Document, IR_VERSION, MAX_NUMBERING_START, MarkerSet, Node, NoteNode, PageSize,
    Placeholder, TextContent, TextPart,
};
use crate::limits::Limits;
use crate::notes;
use forms::FieldNames;
use table::check_table;

/// PDF page boxes must stay within 3–14,400 pt (ISO 32000-1, Annex C).
const PAGE_EDGE: std::ops::RangeInclusive<f32> = 3.0..=14_400.0;

/// Decodes IR JSON and validates it.
pub(crate) fn decode(
    input: &[u8],
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<Document, Error> {
    check_sizes(input, assets, limits)?;
    let mut document = Document::from_json(input)?;
    check(&mut document, assets, limits)?;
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
    check(&mut document, assets, limits)?;
    Ok(document)
}

fn check_sizes(input: &[u8], assets: &[impl AsRef<[u8]>], limits: &Limits) -> Result<(), Error> {
    limits.check_input_sizes(input.len(), assets.iter().map(|asset| asset.as_ref().len()))
}

/// The checks both input formats share once they are a document.
fn check(
    document: &mut Document,
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<(), Error> {
    if validate(document, assets, limits)? {
        // Assistive technology needs the labels of the fields.
        document.tagged.get_or_insert(true);
    }
    crate::metadata::validate(&document.meta)?;
    crate::navigation::validate(document)?;
    crate::attachments::validate(&document.attachments)?;
    crate::standard::validate(document)
}

/// What validation checks every node against.
#[derive(Clone, Copy)]
struct Bounds<'a> {
    limits: &'a Limits,
    assets: usize,
    channel: ChannelSizes,
    /// Validating a header or footer, where markers have no effect.
    in_region: bool,
    /// Validating the content of a button in a form.
    in_button: bool,
    fields: &'a RefCell<FieldNames>,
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

/// Checks everything but what the parts of a document are to each other;
/// returns whether there are form fields.
fn validate(
    document: &Document,
    assets: &[impl AsRef<[u8]>],
    limits: &Limits,
) -> Result<bool, Error> {
    // `read_ir` checked the IR version already, and markup always produces the current one.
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
    let mut names = FieldNames::default();
    let mut nodes = 0;
    count_parts(
        document.form_fields.len(),
        &mut nodes,
        &"formFields",
        limits,
    )?;
    forms::check_form_fields(&document.form_fields, &mut names, limits)?;
    let fields = &RefCell::new(names);
    let bounds = Bounds {
        limits,
        assets: assets.len(),
        channel,
        in_region: false,
        in_button: false,
        fields,
    };
    let region_bounds = Bounds {
        in_region: true,
        ..bounds
    };
    for (index, page) in document.pages.iter().enumerate() {
        let path = &format_args!("pages[{index}]");
        if let PageSize::Custom(custom) = page.size
            && !(PAGE_EDGE.contains(&custom.width.0) && PAGE_EDGE.contains(&custom.height.0))
        {
            return Err(Error::new(
                ErrorCode::InvalidDocument,
                format!(
                    "page size {} × {} pt is outside 3–14400 pt",
                    custom.width.0, custom.height.0
                ),
            )
            .at(format!("{path}.size")));
        }
        check_class_name(page.class_name.as_deref(), path, limits)?;
        check_style(page.style.as_deref(), path, limits)?;
        check_background(page.background, path, &bounds)?;
        check_notes(&page.notes, path, &bounds, &mut nodes)?;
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
            let region_path = &slot.display_path(index);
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
    Ok(!fields.borrow().is_empty())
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
    check_depth(path, depth, limits)
}

fn check_depth(path: &dyn Display, depth: usize, limits: &Limits) -> Result<(), Error> {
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
            check_background(view.background, path, bounds)?;
            check_markers(&view.markers, false, path, bounds, nodes)?;
            check_notes(&view.notes, path, bounds, nodes)?;
            if bounds.in_button {
                forms::check_in_button(view, path)?;
            }
            let bounds = &if let Some(field) = &view.field {
                let names = &mut bounds.fields.borrow_mut();
                forms::check_view(view, field, names, path, limits)?;
                Bounds {
                    in_button: true,
                    ..*bounds
                }
            } else {
                *bounds
            };
            count_nodes(&view.children, path, depth + 1, nodes, bounds)?;
        }
        Node::Text(text) => {
            check_class_name(text.class_name.as_deref(), path, limits)?;
            check_style(text.style.as_deref(), path, limits)?;
            check_markers(&text.markers, true, path, bounds, nodes)?;
            TextBounds {
                limits,
                nodes,
                bytes: 0,
                in_button: bounds.in_button,
            }
            .check(&text.text, path, depth)?;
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

/// A paragraph shares one byte budget across all its inline spans.
struct TextBounds<'a> {
    limits: &'a Limits,
    nodes: &'a mut usize,
    bytes: usize,
    in_button: bool,
}

impl TextBounds<'_> {
    fn check(&mut self, text: &TextContent, path: &dyn Display, depth: usize) -> Result<(), Error> {
        let parts = match text {
            TextContent::Plain(text) => return self.literal(text, path),
            TextContent::Parts(parts) => parts,
        };
        count_parts(parts.len(), self.nodes, path, self.limits)?;
        for (index, part) in parts.iter().enumerate() {
            let part_path = &format_args!("{path}.text[{index}]");
            match part {
                TextPart::Text(text) => self.literal(text, path)?,
                TextPart::Field(Placeholder::Marker(marker)) => {
                    check_marker_field(&marker.name, part_path, self.limits)?;
                }
                TextPart::Field(_) => {}
                TextPart::Span(span) => {
                    check_depth(part_path, depth + 1, self.limits)?;
                    check_class_name(span.class_name.as_deref(), part_path, self.limits)?;
                    check_style(span.style.as_deref(), part_path, self.limits)?;
                    if self.in_button && span.href.is_some() {
                        return Err(forms::content_of_button("href", part_path));
                    }
                    self.check(&span.text, part_path, depth + 1)?;
                }
                TextPart::Note(note) => {
                    if self.in_button {
                        return Err(forms::content_of_button("text", part_path));
                    }
                    notes::validate(note, part_path, self.limits)?;
                }
            }
        }
        Ok(())
    }

    fn literal(&mut self, text: &str, path: &dyn Display) -> Result<(), Error> {
        self.bytes = self.bytes.saturating_add(text.len());
        crate::text::check_text_bytes(self.bytes, self.limits.max_text_bytes)
            .map_err(|error| error.at(path.to_string()))
    }
}

fn check_notes(
    notes: &[NoteNode],
    path: &dyn Display,
    bounds: &Bounds<'_>,
    nodes: &mut usize,
) -> Result<(), Error> {
    if notes.is_empty() {
        return Ok(());
    }
    if bounds.in_button {
        return Err(forms::content_of_button("notes", path));
    }
    count_parts(notes.len(), nodes, path, bounds.limits)?;
    for (index, note) in notes.iter().enumerate() {
        notes::validate(note, &format_args!("{path}.notes[{index}]"), bounds.limits)?;
    }
    Ok(())
}

fn check_marker_field(name: &str, path: &dyn Display, limits: &Limits) -> Result<(), Error> {
    if name.len() > limits.max_class_name_bytes {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            "marker name exceeds the name byte limit",
        )
        .at(format!("{path}.name")));
    }
    if name.is_empty() {
        return Err(invalid(
            "a marker placeholder needs the name of a marker",
            format!("{path}.name"),
        ));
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
    check_asset_at(asset, &format_args!("{path}.asset"), bounds)
}

fn check_background(
    asset: Option<u32>,
    path: &dyn Display,
    bounds: &Bounds<'_>,
) -> Result<(), Error> {
    match asset {
        Some(asset) => check_asset_at(asset, &format_args!("{path}.background"), bounds),
        None => Ok(()),
    }
}

fn check_asset_at(asset: u32, path: &dyn Display, bounds: &Bounds<'_>) -> Result<(), Error> {
    if bounds.channel.indices.contains(&Some(asset)) {
        return Err(invalid(
            format!("asset {asset} holds the columnar channel's table cells"),
            path.to_string(),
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
    .at(path.to_string()))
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
