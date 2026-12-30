//! The dialect's vocabulary: element names, where they may appear, and how
//! their attributes map to IR fields.

use std::fmt;

use crate::decode::wire::wire_struct;

use super::values::{self, ValueError};
use crate::error::{Error, ErrorCode};
use crate::ir::{
    CellNode, CustomPageSize, Document, IR_VERSION, ImageNode, InlineRun, Letterhead, MarkerField,
    Meta, NoteNode, Override, Page, PageNumberField, PageReferenceField, PageSize, PageVariant,
    Placeholder, RowNode, SvgNode, TableNode, TextContent, TextNode, TotalPagesField, ViewNode,
};
use crate::ir::{RegionKind, RegionSlot, VariantKind};

/// An element of the dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Document,
    Page,
    Slot,
    View,
    ListItem,
    Text,
    Span,
    Image,
    Svg,
    Table,
    Row,
    Cell,
    PageNumber,
    PageReference,
    TotalPages,
    Marker,
    Note,
}

impl Kind {
    pub(super) fn from_tag(tag: &str) -> Option<Self> {
        Some(match tag {
            "rpdf-document" => Self::Document,
            "rpdf-page" => Self::Page,
            "rpdf-slot" => Self::Slot,
            "rpdf-view" => Self::View,
            "rpdf-list-item" => Self::ListItem,
            "rpdf-text" => Self::Text,
            "rpdf-span" => Self::Span,
            "rpdf-image" => Self::Image,
            "rpdf-svg" => Self::Svg,
            "rpdf-table" => Self::Table,
            "rpdf-row" => Self::Row,
            "rpdf-cell" => Self::Cell,
            "rpdf-page-number" => Self::PageNumber,
            "rpdf-page-reference" => Self::PageReference,
            "rpdf-total-pages" => Self::TotalPages,
            "rpdf-marker" => Self::Marker,
            "rpdf-note" => Self::Note,
            _ => return None,
        })
    }

    pub(super) fn tag(self) -> &'static str {
        match self {
            Self::Document => "rpdf-document",
            Self::Page => "rpdf-page",
            Self::Slot => "rpdf-slot",
            Self::View => "rpdf-view",
            Self::ListItem => "rpdf-list-item",
            Self::Text => "rpdf-text",
            Self::Span => "rpdf-span",
            Self::Image => "rpdf-image",
            Self::Svg => "rpdf-svg",
            Self::Table => "rpdf-table",
            Self::Row => "rpdf-row",
            Self::Cell => "rpdf-cell",
            Self::PageNumber => "rpdf-page-number",
            Self::PageReference => "rpdf-page-reference",
            Self::TotalPages => "rpdf-total-pages",
            Self::Marker => "rpdf-marker",
            Self::Note => "rpdf-note",
        }
    }

    /// The component that renders the element, for messages: `<View>`.
    /// `Link`, `Anchor`, `PageBreak` and `Keep` render `<View>`s too.
    pub(super) fn component(self) -> &'static str {
        match self {
            Self::Document => "<Document>",
            Self::Page => "<Page>",
            Self::Slot => "a <Page> header or footer",
            Self::View => "<View>",
            Self::ListItem => "<ListItem>",
            Self::Text => "<Text>",
            Self::Span => "an inline <Text> or <Link>",
            Self::Image => "<Image>",
            Self::Svg => "<Svg>",
            Self::Table => "<Table>",
            Self::Row => "<Row>",
            Self::Cell => "<Cell>",
            Self::PageNumber => "<PageNumber>",
            Self::PageReference => "<PageReference>",
            Self::TotalPages => "<TotalPages>",
            Self::Marker => "<Marker>",
            Self::Note => "<Note>",
        }
    }

    /// Content nodes: what pages, views, cells, headers and footers hold.
    pub(super) fn is_content(self) -> bool {
        matches!(
            self,
            Self::View | Self::ListItem | Self::Text | Self::Image | Self::Svg | Self::Table
        )
    }

    pub(super) fn is_placeholder(self) -> bool {
        matches!(
            self,
            Self::PageNumber | Self::PageReference | Self::TotalPages | Self::Marker
        )
    }

    /// Elements that hold no children: blank text inside is ignored.
    pub(super) fn is_empty(self) -> bool {
        matches!(self, Self::Image | Self::Svg) || self.is_placeholder()
    }
}

/// Where a page slot's content goes, from its name: the template's or a
/// variant's header or footer.
fn parse_slot(name: &str) -> Option<RegionSlot> {
    let (variant, region) = match name.split_once('.') {
        Some((variant, region)) => (
            Some(
                VariantKind::ALL
                    .into_iter()
                    .find(|kind| kind.name() == variant)?,
            ),
            region,
        ),
        None => (None, name),
    };
    let kind = match region {
        "header" => RegionKind::Header,
        "footer" => RegionKind::Footer,
        _ => return None,
    };
    Some(RegionSlot { variant, kind })
}

/// A bit per slot, to find duplicates on a page.
pub(super) fn slot_bit(slot: RegionSlot) -> u16 {
    let variant = slot.variant.map_or(0, |variant| match variant {
        VariantKind::First => 1,
        VariantKind::Odd => 2,
        VariantKind::Even => 3,
        VariantKind::Last => 4,
    });
    let region = match slot.kind {
        RegionKind::Header => 0,
        RegionKind::Footer => 1,
    };
    1 << (variant * 2 + region)
}

/// The slot's name: `header`, `first.footer`, …; its IR path segment is
/// the name after a `.`.
pub(super) fn slot_name(slot: RegionSlot) -> impl fmt::Display {
    let region = slot.kind.name();
    fmt::from_fn(move |f| match slot.variant {
        Some(variant) => write!(f, "{}.{region}", variant.name()),
        None => f.write_str(region),
    })
}

/// The component that writes the slot, for messages: `<Header on="first">`.
pub(super) fn slot_component(slot: RegionSlot) -> impl fmt::Display {
    let component = match slot.kind {
        RegionKind::Header => "Header",
        RegionKind::Footer => "Footer",
    };
    fmt::from_fn(move |f| match slot.variant {
        Some(variant) => write!(f, "<{component} on=\"{}\">", variant.name()),
        None => write!(f, "<{component}>"),
    })
}

/// A debug id from React's development build (`debug="17"`).
pub(super) type Debug<'a> = Option<&'a str>;

type Attributes<'a, 'b> = &'b [(&'a str, &'a str)];

fn invalid(message: String) -> Error {
    Error::new(ErrorCode::InvalidDocument, message)
}

type AttributeResult = Option<Result<(), ValueError>>;

/// Reads an element's attributes: `field` sets the IR field of a known
/// name and returns `None` for unknown names. Share duplicate and error
/// handling across all element types.
#[inline(never)]
fn read<'a>(
    kind: Kind,
    attributes: Attributes<'a, '_>,
    field: &mut dyn FnMut(&str, &'a str) -> AttributeResult,
) -> Result<Debug<'a>, Error> {
    let tag = kind.tag();
    let mut debug = None;
    for (index, &(name, value)) in attributes.iter().enumerate() {
        let repeated = attributes
            .get(..index)
            .is_some_and(|before| before.iter().any(|(other, _)| *other == name));
        if repeated {
            return Err(invalid(format!("<{tag}> has the attribute `{name}` twice")));
        }
        let result = if name == "debug" {
            values::debug_id(value).map(|id| debug = Some(id))
        } else {
            match field(name, value) {
                Some(result) => result,
                None => {
                    return Err(invalid(format!("<{tag}> has no attribute `{name}`")));
                }
            }
        };
        result.map_err(|reason| invalid(format!("attribute `{name}` of <{tag}>: {reason}")))?;
    }
    Ok(debug)
}

fn set<T>(slot: &mut Option<T>, value: Result<T, ValueError>) -> Result<(), ValueError> {
    *slot = Some(value?);
    Ok(())
}

/// The attributes every element must have.
fn require<T>(kind: Kind, value: Option<T>, name: &str) -> Result<T, Error> {
    value.ok_or_else(|| invalid(format!("<{}> needs the attribute `{name}`", kind.tag())))
}

/// The document's metadata, options, standards, attachments and Factur-X
/// descriptor; its pages follow as child elements.
pub(super) fn document<'a>(attributes: Attributes<'a, '_>) -> Result<(Document, Debug<'a>), Error> {
    let mut meta = Meta::default();
    let mut document = Document {
        v: IR_VERSION,
        meta: Meta::default(),
        pages: Vec::new(),
        hyphenation: None,
        channel: None,
        standards: Vec::new(),
        attachments: Vec::new(),
        form_fields: Vec::new(),
        factur_x: None,
        tagged: None,
        debug_layout: None,
        initial_view: None,
    };
    let debug = read(Kind::Document, attributes, &mut |name, value| {
        Some(match name {
            "tagged" => set(&mut document.tagged, values::boolean(value)),
            "debug-layout" => set(&mut document.debug_layout, values::boolean(value)),
            "hyphenation" => set(&mut document.hyphenation, values::json(value)),
            "initial-view" => set(&mut document.initial_view, values::json(value)),
            "title" => set(&mut meta.title, values::string(value)),
            "author" => set(&mut meta.author, values::string(value)),
            "subject" => set(&mut meta.subject, values::string(value)),
            "keywords" => values::json(value).map(|keywords| meta.keywords = keywords),
            "lang" => set(&mut meta.lang, values::string(value)),
            "dir" => set(&mut meta.dir, values::keyword(value)),
            "creator" => set(&mut meta.creator, values::string(value)),
            "creation-date" => set(&mut meta.creation_date, values::string(value)),
            "modification-date" => set(&mut meta.modification_date, values::string(value)),
            "standards" => values::json(value).map(|standards| document.standards = standards),
            "form-fields" => values::json(value).map(|fields| document.form_fields = fields),
            "attachments" => {
                values::json(value).map(|attachments| document.attachments = attachments)
            }
            "factur-x" => set(&mut document.factur_x, values::json(value)),
            "xmp" => values::json(value).map(|xmp| meta.xmp = xmp),
            _ => return None,
        })
    })?;
    document.meta = meta;
    Ok((document, debug))
}

/// A variant's letterhead; its header and footer come from slots.
struct VariantAttribute {
    letterhead: Override<Letterhead>,
}

wire_struct!(VariantAttribute { letterhead: "letterhead" => default });

fn variant(value: &str) -> Result<Box<PageVariant>, ValueError> {
    let VariantAttribute { letterhead } = values::json(value)?;
    Ok(Box::new(PageVariant {
        letterhead,
        ..PageVariant::default()
    }))
}

fn page_size(value: &str) -> Result<PageSize, ValueError> {
    if value.starts_with('{') {
        values::json::<CustomPageSize>(value).map(PageSize::Custom)
    } else {
        PageSize::named(&values::decode(value)?)
    }
}

pub(super) fn page<'a>(attributes: Attributes<'a, '_>) -> Result<(Page, Debug<'a>), Error> {
    let mut page = Page {
        size: PageSize::default(),
        orientation: crate::ir::Orientation::default(),
        class_name: None,
        style: None,
        background: None,
        letterhead: None,
        header: None,
        footer: None,
        first: None,
        odd: None,
        even: None,
        last: None,
        numbering: None,
        mirror_margins: None,
        notes: Vec::new(),
        children: Vec::new(),
    };
    let debug = read(Kind::Page, attributes, &mut |name, value| {
        Some(match name {
            "size" => page_size(value).map(|size| page.size = size),
            "orientation" => {
                values::keyword(value).map(|orientation| page.orientation = orientation)
            }
            "class" => set(&mut page.class_name, values::string(value)),
            "style-json" => set(&mut page.style, values::json(value)),
            "background" => set(&mut page.background, values::integer(value, false)),
            "letterhead" => set(&mut page.letterhead, values::json(value)),
            "numbering" => set(&mut page.numbering, values::json(value)),
            "first" => set(&mut page.first, variant(value)),
            "odd" => set(&mut page.odd, variant(value)),
            "even" => set(&mut page.even, variant(value)),
            "last" => set(&mut page.last, variant(value)),
            "mirror-margins" => set(&mut page.mirror_margins, values::boolean(value)),
            _ => return None,
        })
    })?;
    Ok((page, debug))
}

pub(super) fn slot(attributes: Attributes<'_, '_>) -> Result<RegionSlot, Error> {
    let mut slot = None;
    read(Kind::Slot, attributes, &mut |name, value| {
        Some(match name {
            "name" => parse_slot(value)
                .map(|name| slot = Some(name))
                .ok_or_else(|| {
                    format!(
                        "{} is not a slot; slots are `header`, `footer` and `first.header` … `last.footer`",
                        values::quote(value)
                    )
                }),
            _ => return None,
        })
    })?;
    require(Kind::Slot, slot, "name")
}

/// A view, or a list item, for which `inline` says whether its `<Text>`s
/// and `<Link>`s belong to the text around them.
pub(super) fn view<'a>(
    kind: Kind,
    attributes: Attributes<'a, '_>,
    inline: &mut Option<bool>,
) -> Result<(ViewNode, Debug<'a>), Error> {
    let mut view = ViewNode::default();
    let debug = read(kind, attributes, &mut |name, value| {
        Some(match name {
            "class" => set(&mut view.class_name, values::string(value)),
            "style-json" => set(&mut view.style, values::json(value)),
            "background" => set(&mut view.background, values::integer(value, false)),
            "role" => set(&mut view.role, values::string(value)),
            "alt" => set(&mut view.alt, values::string(value)),
            "lang" => set(&mut view.lang, values::string(value)),
            "dir" => set(&mut view.dir, values::keyword(value)),
            "id" => set(&mut view.id, values::string(value)),
            "href" => set(&mut view.href, values::string(value)),
            "bookmark" => set(&mut view.bookmark, values::json(value)),
            "markers" => values::json(value).map(|markers| view.markers = markers),
            "dataset" => set(&mut view.dataset, values::json(value)),
            "field" => set(&mut view.field, values::json(value)),
            "start" => set(&mut view.start, values::json(value)),
            "inline" if kind == Kind::ListItem => set(inline, values::boolean(value)),
            _ => return None,
        })
    })?;
    Ok((view, debug))
}

pub(super) fn text<'a>(attributes: Attributes<'a, '_>) -> Result<(TextNode, Debug<'a>), Error> {
    let mut text = TextNode::new(TextContent::default());
    let debug = read(Kind::Text, attributes, &mut |name, value| {
        Some(match name {
            "class" => set(&mut text.class_name, values::string(value)),
            "style-json" => set(&mut text.style, values::json(value)),
            "role" => set(&mut text.role, values::string(value)),
            "lang" => set(&mut text.lang, values::string(value)),
            "dir" => set(&mut text.dir, values::keyword(value)),
            "alt" => set(&mut text.alt, values::string(value)),
            "id" => set(&mut text.id, values::string(value)),
            "bookmark" => set(&mut text.bookmark, values::json(value)),
            "markers" => values::json(value).map(|markers| text.markers = markers),
            "dataset" => set(&mut text.dataset, values::json(value)),
            _ => return None,
        })
    })?;
    Ok((text, debug))
}

/// The attributes of a box or a paragraph that an inline run cannot have,
/// with the names of their props.
const BLOCK_ATTRIBUTES: [(&str, &str); 6] = [
    ("id", "id"),
    ("bookmark", "bookmark"),
    ("markers", "marker"),
    ("dir", "dir"),
    ("alt", "alt"),
    ("background", "background"),
];

pub(super) fn span<'a>(attributes: Attributes<'a, '_>) -> Result<(InlineRun, Debug<'a>), Error> {
    let mut span = InlineRun::default();
    let is_link = attributes.iter().any(|(name, _)| *name == "href");
    let block = BLOCK_ATTRIBUTES
        .iter()
        .find(|(block, _)| attributes.iter().any(|(name, _)| name == block));
    if let Some((_, prop)) = block {
        let component = if is_link { "Link" } else { "Text" };
        return Err(invalid(format!(
            "<{component}> does not accept `{prop}` inside <Text>"
        )));
    }
    let debug = read(Kind::Span, attributes, &mut |name, value| {
        Some(match name {
            "class" => set(&mut span.class_name, values::string(value)),
            "style-json" => set(&mut span.style, values::json(value)),
            "role" => set(&mut span.role, values::string(value)),
            "href" => set(&mut span.href, values::string(value)),
            "lang" => set(&mut span.lang, values::string(value)),
            "dataset" => set(&mut span.dataset, values::json(value)),
            _ => return None,
        })
    })?;
    Ok((span, debug))
}

pub(super) fn note<'a>(attributes: Attributes<'a, '_>) -> Result<(NoteNode, Debug<'a>), Error> {
    let mut note = NoteNode::default();
    let debug = read(Kind::Note, attributes, &mut |name, value| {
        Some(match name {
            "title" => set(&mut note.title, values::string(value)),
            "color" => set(&mut note.color, values::string(value)),
            "date" => set(&mut note.date, values::string(value)),
            _ => return None,
        })
    })?;
    Ok((note, debug))
}

/// The fields image and SVG nodes share.
#[derive(Default)]
struct Replaced {
    asset: Option<u32>,
    alt: Option<String>,
    class_name: Option<String>,
    style: Option<Box<crate::ir::Style>>,
    role: Option<String>,
    id: Option<String>,
    bookmark: Option<crate::ir::BookmarkSetting>,
    markers: Vec<crate::ir::MarkerSet>,
    dataset: Option<crate::ir::Dataset>,
    /// Only on SVG nodes.
    tinted: Option<bool>,
}

fn replaced<'a>(
    kind: Kind,
    attributes: Attributes<'a, '_>,
) -> Result<(Replaced, Debug<'a>), Error> {
    let mut node = Replaced::default();
    let debug = read(kind, attributes, &mut |name, value| {
        Some(match name {
            "asset" => set(&mut node.asset, values::integer(value, false)),
            "alt" => set(&mut node.alt, values::string(value)),
            "class" => set(&mut node.class_name, values::string(value)),
            "style-json" => set(&mut node.style, values::json(value)),
            "role" => set(&mut node.role, values::string(value)),
            "id" => set(&mut node.id, values::string(value)),
            "bookmark" => set(&mut node.bookmark, values::json(value)),
            "markers" => values::json(value).map(|markers| node.markers = markers),
            "dataset" => set(&mut node.dataset, values::json(value)),
            "tinted" if kind == Kind::Svg => set(&mut node.tinted, values::boolean(value)),
            _ => return None,
        })
    })?;
    require(kind, node.asset, "asset")?;
    Ok((node, debug))
}

pub(super) fn image<'a>(attributes: Attributes<'a, '_>) -> Result<(ImageNode, Debug<'a>), Error> {
    let (node, debug) = replaced(Kind::Image, attributes)?;
    Ok((
        ImageNode {
            asset: node.asset.unwrap_or_default(),
            alt: node.alt,
            class_name: node.class_name,
            style: node.style,
            role: node.role,
            id: node.id,
            bookmark: node.bookmark,
            markers: node.markers,
            dataset: node.dataset,
        },
        debug,
    ))
}

pub(super) fn svg<'a>(attributes: Attributes<'a, '_>) -> Result<(SvgNode, Debug<'a>), Error> {
    let (node, debug) = replaced(Kind::Svg, attributes)?;
    Ok((
        SvgNode {
            asset: node.asset.unwrap_or_default(),
            alt: node.alt,
            class_name: node.class_name,
            style: node.style,
            role: node.role,
            id: node.id,
            bookmark: node.bookmark,
            markers: node.markers,
            dataset: node.dataset,
            tinted: node.tinted,
        },
        debug,
    ))
}

pub(super) fn table<'a>(attributes: Attributes<'a, '_>) -> Result<(TableNode, Debug<'a>), Error> {
    let mut table = TableNode::default();
    let debug = read(Kind::Table, attributes, &mut |name, value| {
        Some(match name {
            "class" => set(&mut table.class_name, values::string(value)),
            "style-json" => set(&mut table.style, values::json(value)),
            "role" => set(&mut table.role, values::string(value)),
            "lang" => set(&mut table.lang, values::string(value)),
            "dir" => set(&mut table.dir, values::keyword(value)),
            "id" => set(&mut table.id, values::string(value)),
            "bookmark" => set(&mut table.bookmark, values::json(value)),
            "markers" => values::json(value).map(|markers| table.markers = markers),
            "columns" => values::json(value).map(|columns| table.columns = columns),
            "cell-class-name" => set(&mut table.cell_class_name, values::string(value)),
            "repeat-header" => set(&mut table.repeat_header, values::boolean(value)),
            "repeat-footer" => set(&mut table.repeat_footer, values::boolean(value)),
            "split-rows" => set(&mut table.split_rows, values::boolean(value)),
            "running-totals" => set(&mut table.running_totals, values::json(value)),
            "rows" => set(&mut table.rows, values::integer(value, false)),
            "row-class-name" => set(&mut table.row_class_name, values::string(value)),
            "header-class-name" => set(&mut table.header_class_name, values::string(value)),
            "totals" => set(&mut table.totals, values::json(value)),
            "dataset" => set(&mut table.dataset, values::json(value)),
            _ => return None,
        })
    })?;
    Ok((table, debug))
}

pub(super) fn row<'a>(attributes: Attributes<'a, '_>) -> Result<(RowNode, Debug<'a>), Error> {
    let mut row = RowNode::default();
    let debug = read(Kind::Row, attributes, &mut |name, value| {
        Some(match name {
            "header" => set(&mut row.header, values::boolean(value)),
            "footer" => set(&mut row.footer, values::boolean(value)),
            "class" => set(&mut row.class_name, values::string(value)),
            "style-json" => set(&mut row.style, values::json(value)),
            "background" => set(&mut row.background, values::integer(value, false)),
            "before" => set(&mut row.before, values::integer(value, false)),
            "dataset" => set(&mut row.dataset, values::json(value)),
            _ => return None,
        })
    })?;
    Ok((row, debug))
}

/// A cell and, for a custom cell directly inside a data table, its
/// `column`.
pub(super) fn cell<'a>(
    attributes: Attributes<'a, '_>,
) -> Result<(CellNode, Option<u32>, Debug<'a>), Error> {
    let mut cell = CellNode::default();
    let mut column = None;
    let debug = read(Kind::Cell, attributes, &mut |name, value| {
        Some(match name {
            "column" => set(&mut column, values::integer(value, false)),
            "col-span" => set(&mut cell.col_span, values::integer(value, false)),
            "row-span" => set(&mut cell.row_span, values::integer(value, false)),
            "value" => set(&mut cell.value, values::integer(value, true)),
            "class" => set(&mut cell.class_name, values::string(value)),
            "style-json" => set(&mut cell.style, values::json(value)),
            "background" => set(&mut cell.background, values::integer(value, false)),
            "role" => set(&mut cell.role, values::string(value)),
            "scope" => set(&mut cell.scope, values::keyword(value)),
            "lang" => set(&mut cell.lang, values::string(value)),
            "dir" => set(&mut cell.dir, values::keyword(value)),
            "dataset" => set(&mut cell.dataset, values::json(value)),
            _ => return None,
        })
    })?;
    Ok((cell, column, debug))
}

pub(super) fn placeholder<'a>(
    kind: Kind,
    attributes: Attributes<'a, '_>,
) -> Result<(Placeholder, Debug<'a>), Error> {
    match kind {
        Kind::PageNumber => {
            let mut field = PageNumberField::default();
            let debug = read(kind, attributes, &mut |name, value| {
                Some(match name {
                    "format" => set(&mut field.format, values::keyword(value)),
                    _ => return None,
                })
            })?;
            Ok((Placeholder::PageNumber(field), debug))
        }
        Kind::PageReference => {
            let (mut reference_target, mut format) = (None, None);
            let debug = read(kind, attributes, &mut |name, value| {
                Some(match name {
                    "target" => set(&mut reference_target, values::string(value)),
                    "format" => set(&mut format, values::keyword(value)),
                    _ => return None,
                })
            })?;
            let target = require(kind, reference_target, "target")?;
            Ok((
                Placeholder::PageReference(PageReferenceField { target, format }),
                debug,
            ))
        }
        Kind::TotalPages => {
            let mut field = TotalPagesField::default();
            let debug = read(kind, attributes, &mut |name, value| {
                Some(match name {
                    "scope" => set(&mut field.scope, values::keyword(value)),
                    "format" => set(&mut field.format, values::keyword(value)),
                    _ => return None,
                })
            })?;
            Ok((Placeholder::TotalPages(field), debug))
        }
        _ => {
            let (mut marker_name, mut select) = (None, None);
            let debug = read(kind, attributes, &mut |name, value| {
                Some(match name {
                    "name" => set(&mut marker_name, values::string(value)),
                    "select" => set(&mut select, values::keyword(value)),
                    _ => return None,
                })
            })?;
            let name = require(kind, marker_name, "name")?;
            Ok((Placeholder::Marker(MarkerField { name, select }), debug))
        }
    }
}
