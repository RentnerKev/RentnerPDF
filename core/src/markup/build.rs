//! Builds the IR from the token stream with an explicit stack of open
//! elements, applying the tree rules of the own JSX runtime: where each
//! element may appear, blank text between boxes, text runs merged into
//! paragraphs, text-only cells, and headers and footers from slots.

use std::fmt::Write as _;
use std::mem;
use std::ops::Range;

use super::element::{self, Debug, Kind};
use super::lexer::{Lexer, Token};
use super::values;
use crate::error::{Error, ErrorCode};
use crate::ir::{
    CellNode, Document, InlineRun, Node, NoteNode, Override, Page, Placeholder, RegionKind,
    RegionSlot, RowChild, RowNode, TableChild, TableNode, TextContent, TextNode, TextPart,
    VariantKind, ViewNode,
};
use crate::limits::Limits;

/// Elements nest at most this deep, whatever the limits say, so dropping
/// and validating the IR never recurses too far.
const MAX_ELEMENT_DEPTH: usize = 256;

/// An element with a debug id and the IR path it decoded to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugPath {
    /// IR path: `""` for the document, `pages[0]`, `pages[0].children[2]`,
    /// `pages[0].first.footer`, `pages[0].children[1].text[1]` (a
    /// placeholder), …
    pub path: String,
    /// The element's `debug` attribute.
    pub debug: String,
}

/// Text runs and placeholders, merged like the own runtime's `text()`
/// factory: adjacent strings join, empty strings drop.
#[derive(Default)]
struct TextParts {
    run: String,
    parts: Vec<TextPart>,
}

impl TextParts {
    /// Appends raw text; returns where the decoded text starts in the run.
    fn push_text(&mut self, raw: &str) -> Result<usize, String> {
        let start = self.run.len();
        values::decode_into(raw, &mut self.run)?;
        Ok(start)
    }

    /// The part index the next span or placeholder gets.
    fn next_index(&self) -> usize {
        self.parts.len() + usize::from(!self.run.is_empty())
    }

    fn push_part(&mut self, part: TextPart) {
        if !self.run.is_empty() {
            self.parts.push(TextPart::Text(mem::take(&mut self.run)));
        }
        self.parts.push(part);
    }

    fn text_at(&self, part: usize, range: Range<usize>) -> Option<&str> {
        let run = match self.parts.get(part) {
            Some(TextPart::Text(text)) => text,
            None if part == self.parts.len() => &self.run,
            _ => return None,
        };
        run.get(range)
    }

    fn finish(mut self) -> TextContent {
        if self.parts.is_empty() {
            return TextContent::Plain(self.run);
        }
        if !self.run.is_empty() {
            self.parts.push(TextPart::Text(self.run));
        }
        TextContent::Parts(self.parts)
    }
}

/// A cell's content until it ends: nodes, or text and placeholders.
#[derive(Default)]
struct CellContent {
    text: TextParts,
    /// The first non-blank token's part index and byte range within its run.
    /// Appending a placeholder moves the run to that index in `parts`.
    first_text: Option<(usize, Range<usize>)>,
    /// The first placeholder, for the same error.
    first_field: Option<Kind>,
    /// Notes are parts of the text until the cell turns out to have none.
    notes: usize,
    /// Index of the cell's first debug path, fixed up when it ends.
    debug_from: usize,
}

impl CellContent {
    /// Whether the cell holds text; notes alone are in its corner.
    fn has_text(&self) -> bool {
        self.first_text.is_some() || self.first_field.is_some()
    }

    fn push_text(&mut self, raw: &str) -> Result<(), String> {
        let start = self.text.push_text(raw)?;
        let added = self.text.run.get(start..).unwrap_or_default();
        if self.first_text.is_none() && !values::is_blank(added) {
            self.first_text = Some((self.text.parts.len(), start..self.text.run.len()));
        }
        Ok(())
    }
}

/// The paragraph that direct text of a list item forms, until a box or the
/// end of the item ends it.
#[derive(Default)]
struct Paragraph {
    text: TextParts,
    /// Whether it has more than blank text, which alone is no paragraph.
    has_content: bool,
    /// Whether `<Text>` and `<Link>` belong to it, because the item has text
    /// of its own.
    is_inline: bool,
}

impl Paragraph {
    fn push_text(&mut self, raw: &str) -> Result<(), String> {
        let start = self.text.push_text(raw)?;
        let added = self.text.run.get(start..).unwrap_or_default();
        self.has_content |= !values::is_blank(added);
        Ok(())
    }

    fn push_part(&mut self, part: TextPart) {
        self.text.push_part(part);
        self.has_content = true;
    }

    /// Ends the paragraph and puts it into the item.
    fn end(&mut self, item: &mut ViewNode) {
        let text = mem::take(&mut self.text);
        if mem::take(&mut self.has_content) {
            item.children.push(Node::Text(TextNode::new(text.finish())));
        }
    }
}

/// What an open element has collected so far.
enum State {
    /// The document's fields and options; pages are added as they end.
    Document(Box<Document>),
    Page {
        page: Page,
        slots: u16,
    },
    Slot {
        name: RegionSlot,
        nodes: Vec<Node>,
        notes: Vec<NoteNode>,
        /// Index of the slot's first debug path, fixed up when it ends.
        debug_from: usize,
    },
    View(ViewNode),
    ListItem(ViewNode, Paragraph),
    Text(TextNode, TextParts),
    Span(InlineRun, TextParts),
    Image(crate::ir::ImageNode),
    Svg(crate::ir::SvgNode),
    Table(Box<TableNode>),
    Row(RowNode),
    Cell(CellNode, CellContent),
    Field(Placeholder),
    Note(NoteNode),
}

/// How an element appears in its parent's IR path.
#[derive(Debug, Clone, Copy)]
enum Segment {
    Document,
    Page(usize),
    Child(usize),
    Slot(RegionSlot),
    /// A span or placeholder in a paragraph or span: `.text[k]`.
    TextPart(usize),
    /// A placeholder in a text-only cell: `.children[0].text[k]`.
    CellTextPart(usize),
    /// A part of a paragraph of a list item: `.children[i].text[k]`.
    ParagraphPart {
        child: usize,
        part: usize,
    },
    /// A note of a box: `.notes[i]`.
    Note(usize),
    /// A custom cell of a data table: `.columns[c].cells[r]`.
    ColumnCell {
        column: usize,
        row: usize,
    },
}

enum Placement<'a> {
    Segment(Segment),
    Slot,
    ColumnCell(&'a TableNode),
}

struct Frame {
    kind: Kind,
    /// The kind whose tag ends the element.
    tag: Kind,
    segment: Segment,
    state: State,
}

pub(super) struct Builder<'a> {
    lexer: Lexer<'a>,
    frames: Vec<Frame>,
    limits: &'a Limits,
    max_depth: usize,
    /// Content nodes, rows and cells so far, against `max_nodes`.
    nodes: usize,
    document: Option<Document>,
    /// Debug paths, collected only when asked for.
    debug: Option<Vec<DebugPath>>,
}

impl<'a> Builder<'a> {
    pub(super) fn new(source: &'a str, limits: &'a Limits, track_debug: bool) -> Self {
        Self {
            lexer: Lexer::new(source),
            frames: Vec::new(),
            limits,
            max_depth: limits.max_depth.saturating_add(4).min(MAX_ELEMENT_DEPTH),
            nodes: 0,
            document: None,
            debug: track_debug.then(Vec::new),
        }
    }

    /// The debug paths collected so far (also after an error).
    pub(super) fn take_debug(&mut self) -> Vec<DebugPath> {
        self.debug.take().unwrap_or_default()
    }

    /// Reads the whole markup into a document.
    pub(super) fn run(&mut self) -> Result<Document, Error> {
        while let Some(token) = self
            .lexer
            .next_token()
            .map_err(|error| self.locate(error))?
        {
            match token {
                Token::Start(tag) => self.start(tag)?,
                Token::End(tag) => self.end(tag)?,
                Token::Text(raw) => self.text(raw)?,
            }
        }
        if let Some(frame) = self.frames.last() {
            return Err(self.invalid(format!(
                "the markup ends inside <{}>; the render output is truncated",
                frame.kind.tag()
            )));
        }
        self.document.take().ok_or_else(|| {
            Error::new(
                ErrorCode::InvalidDocument,
                "The root element must render one <Document>; the markup has no <rpdf-document>, so the render produced nothing",
            )
        })
    }

    // --- paths and errors ---------------------------------------------

    fn path_of(frames: &[Frame], segment: Option<Segment>) -> String {
        let mut path = String::new();
        let segments = frames.iter().map(|frame| frame.segment).chain(segment);
        for segment in segments {
            let _ = match segment {
                Segment::Document => Ok(()),
                Segment::Page(index) => write!(path, "pages[{index}]"),
                Segment::Child(index) => write!(path, ".children[{index}]"),
                Segment::Slot(slot) => write!(path, ".{}", element::slot_name(slot)),
                Segment::TextPart(index) => write!(path, ".text[{index}]"),
                Segment::CellTextPart(index) => write!(path, ".children[0].text[{index}]"),
                Segment::ParagraphPart { child, part } => {
                    write!(path, ".children[{child}].text[{part}]")
                }
                Segment::Note(index) => write!(path, ".notes[{index}]"),
                Segment::ColumnCell { column, row } => {
                    write!(path, ".columns[{column}].cells[{row}]")
                }
            };
        }
        path
    }

    /// Adds the IR path of the innermost open element to an error.
    fn locate(&self, error: Error) -> Error {
        if error.path().is_some() {
            return error;
        }
        Self::at(error, Self::path_of(&self.frames, None))
    }

    /// The document has no path of its own.
    fn at(error: Error, path: String) -> Error {
        if path.is_empty() {
            error
        } else {
            error.at(path)
        }
    }

    fn invalid(&self, message: impl Into<String>) -> Error {
        self.locate(Error::new(ErrorCode::InvalidDocument, message))
    }

    // --- start tags -------------------------------------------------------

    fn start(&mut self, tag: &str) -> Result<(), Error> {
        let Some(kind) = Kind::from_tag(tag) else {
            return Err(self.invalid(format!(
                "<{tag}> is not an element of RentnerPDF's markup; only the rpdf-* elements of @rentnerkev/pdf/react are allowed"
            )));
        };
        let tag = kind;
        let kind = self.kind_in_item(tag);
        let attributes = self.lexer.attributes();
        let (segment, custom_cell) = match self.place(kind)? {
            Placement::Segment(segment) => (segment, None),
            Placement::Slot => {
                let name = element::slot(attributes).map_err(|error| self.locate(error))?;
                (Segment::Slot(name), None)
            }
            Placement::ColumnCell(table) => {
                let (cell, column, debug) =
                    element::cell(attributes).map_err(|error| self.locate(error))?;
                let Some(column) = column.and_then(|column| usize::try_from(column).ok()) else {
                    return Err(self.invalid(
                        "a <Cell> directly inside a data table needs `column`, the column it fills",
                    ));
                };
                let Some(cells) = table.columns.get(column).map(|column| column.cells.len()) else {
                    return Err(self.invalid(format!(
                        "the custom cell's column {column} is not one of the table's {} columns",
                        table.columns.len()
                    )));
                };
                (
                    Segment::ColumnCell { column, row: cells },
                    Some((cell, debug)),
                )
            }
        };
        if self.frames.len() >= self.max_depth {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!(
                    "markup elements are nested deeper than {} levels",
                    self.max_depth
                ),
            )
            .at(Self::path_of(&self.frames, Some(segment))));
        }
        if let Segment::Page(index) = segment
            && index >= self.limits.max_pages
        {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                format!("document has more than {} pages", self.limits.max_pages),
            )
            .at("pages"));
        }
        if kind.is_content() || matches!(kind, Kind::Row | Kind::Cell | Kind::Note) {
            self.nodes += 1;
            if self.nodes > self.limits.max_nodes {
                return Err(Error::new(
                    ErrorCode::LimitExceeded,
                    format!("document has more than {} nodes", self.limits.max_nodes),
                )
                .at(Self::path_of(&self.frames, Some(segment))));
            }
        }
        let at = |error: Error| Self::at(error, Self::path_of(&self.frames, Some(segment)));
        let (state, debug): (State, Debug<'a>) = match kind {
            Kind::Document => {
                let (document, debug) = element::document(attributes).map_err(at)?;
                (State::Document(Box::new(document)), debug)
            }
            Kind::Page => {
                let (page, debug) = element::page(attributes).map_err(at)?;
                let state = State::Page { page, slots: 0 };
                (state, debug)
            }
            Kind::Slot => {
                // A slot is not an IR node; its debug id is not recorded.
                let Segment::Slot(name) = segment else {
                    return Err(misfit());
                };
                if let Some(Frame {
                    state: State::Page { slots, .. },
                    ..
                }) = self.frames.last_mut()
                {
                    let bit = element::slot_bit(name);
                    if *slots & bit != 0 {
                        return Err(Error::new(
                            ErrorCode::InvalidDocument,
                            format!(
                                "<Page> has two {}s for the same pages. Keep one {}, and leave out the prop `{}` of <Page>.",
                                name.kind.name(),
                                element::slot_component(name),
                                element::slot_name(name)
                            ),
                        )
                        .at(Self::path_of(&self.frames, Some(segment))));
                    }
                    *slots |= bit;
                }
                let debug_from = self.debug.as_ref().map_or(0, Vec::len);
                let state = State::Slot {
                    name,
                    nodes: Vec::new(),
                    notes: Vec::new(),
                    debug_from,
                };
                (state, None)
            }
            Kind::View => {
                let (view, debug) = element::view(kind, attributes, &mut None).map_err(at)?;
                (State::View(view), debug)
            }
            Kind::ListItem => {
                let mut inline = None;
                let (item, debug) = element::view(kind, attributes, &mut inline).map_err(at)?;
                let paragraph = Paragraph {
                    is_inline: inline.unwrap_or(false),
                    ..Paragraph::default()
                };
                (State::ListItem(item, paragraph), debug)
            }
            Kind::Text => {
                let (text, debug) = element::text(attributes).map_err(at)?;
                (State::Text(text, TextParts::default()), debug)
            }
            Kind::Span => {
                let (span, debug) = element::span(attributes).map_err(at)?;
                (State::Span(span, TextParts::default()), debug)
            }
            Kind::Image => {
                let (image, debug) = element::image(attributes).map_err(at)?;
                (State::Image(image), debug)
            }
            Kind::Svg => {
                let (svg, debug) = element::svg(attributes).map_err(at)?;
                (State::Svg(svg), debug)
            }
            Kind::Table => {
                let (table, debug) = element::table(attributes).map_err(at)?;
                (State::Table(Box::new(table)), debug)
            }
            Kind::Row => {
                let (row, debug) = element::row(attributes).map_err(at)?;
                (State::Row(row), debug)
            }
            Kind::Cell => {
                let (cell, debug) = if let Some(parsed) = custom_cell {
                    parsed
                } else {
                    let (cell, column, debug) = element::cell(attributes).map_err(at)?;
                    if column.is_some() {
                        return Err(at(Error::new(
                            ErrorCode::InvalidDocument,
                            "`column` places a custom cell directly inside a data table (`rows`); cells of a <Row> have none",
                        )));
                    }
                    (cell, debug)
                };
                let content = CellContent {
                    debug_from: self.debug.as_ref().map_or(0, Vec::len),
                    ..CellContent::default()
                };
                (State::Cell(cell, content), debug)
            }
            Kind::PageNumber | Kind::PageReference | Kind::TotalPages | Kind::Marker => {
                let (field, debug) = element::placeholder(kind, attributes).map_err(at)?;
                (State::Field(field), debug)
            }
            Kind::Note => {
                let (note, debug) = element::note(attributes).map_err(at)?;
                (State::Note(note), debug)
            }
        };
        if let (Some(debug), Some(paths)) = (debug, self.debug.as_mut()) {
            paths.push(DebugPath {
                path: Self::path_of(&self.frames, Some(segment)),
                debug: debug.to_owned(),
            });
        }
        self.frames.push(Frame {
            kind,
            tag,
            segment,
            state,
        });
        Ok(())
    }

    /// What an element is inside the open one. In a list item with text of
    /// its own, `<Text>` and `<Link>` belong to that text, also inside each
    /// other; other boxes end the paragraph.
    fn kind_in_item(&mut self, kind: Kind) -> Kind {
        let is_run = kind == Kind::Text
            || (kind == Kind::View
                && self
                    .lexer
                    .attributes()
                    .iter()
                    .any(|(name, _)| *name == "href"));
        let Some(frame) = self.frames.last_mut() else {
            return kind;
        };
        match &mut frame.state {
            State::ListItem(_, paragraph) if paragraph.is_inline && is_run => Kind::Span,
            State::Span(..) if frame.tag != Kind::Span && is_run => Kind::Span,
            State::ListItem(item, paragraph) if kind.is_content() => {
                paragraph.end(item);
                kind
            }
            _ => kind,
        }
    }

    /// Checks that `kind` may appear in the open element and returns its
    /// path segment there.
    fn place(&self, kind: Kind) -> Result<Placement<'_>, Error> {
        let placed = |segment| Ok(Placement::Segment(segment));
        let Some(parent) = self.frames.last() else {
            if kind != Kind::Document {
                return Err(self.invalid(format!(
                    "The root element must render one <Document>; found {}",
                    kind.component()
                )));
            }
            if self.document.is_some() {
                return Err(self.invalid(
                    "The root element must render one <Document>; found a second <Document>",
                ));
            }
            return placed(Segment::Document);
        };
        let misplaced = |message: String| Err(self.invalid(message));
        if kind == Kind::Document {
            return misplaced(format!(
                "<Document> must be the root element; found it inside {}",
                parent.kind.component()
            ));
        }
        if kind == Kind::Page && parent.kind != Kind::Document {
            return misplaced(format!(
                "<Page> must be a direct child of <Document>; found it inside {}",
                parent.kind.component()
            ));
        }
        if kind == Kind::Slot && parent.kind != Kind::Page {
            return Err(self.misplaced_slot(parent.kind));
        }
        if kind == Kind::Row && parent.kind != Kind::Table {
            return misplaced(format!(
                "<Row> must be a direct child of <Table>; found it inside {}",
                parent.kind.component()
            ));
        }
        if kind == Kind::Cell && !matches!(parent.kind, Kind::Row | Kind::Table) {
            return misplaced(format!(
                "<Cell> must be a direct child of <Row>; found it inside {}",
                parent.kind.component()
            ));
        }
        if parent.kind.is_empty() {
            return misplaced(format!(
                "{} has no children; found {}",
                parent.kind.component(),
                kind.component()
            ));
        }
        match (&parent.state, kind) {
            (State::Document(document), Kind::Page) => placed(Segment::Page(document.pages.len())),
            (State::Document(_), _) => misplaced(format!(
                "{} must be inside a <Page>; found it directly inside <Document>",
                kind.component()
            )),
            (State::Page { .. }, Kind::Slot) => Ok(Placement::Slot),
            (State::Table(table), Kind::Row) => placed(Segment::Child(table.children.len())),
            (State::Table(table), Kind::Cell) if table.rows.is_some() => {
                Ok(Placement::ColumnCell(table))
            }
            (State::Table(_), _) => misplaced(format!(
                "<Table> children are <Row> elements; found {}",
                kind.component()
            )),
            (State::Row(row), Kind::Cell) => placed(Segment::Child(row.children.len())),
            (State::Row(_), _) => misplaced(format!(
                "<Row> children are <Cell> elements; found {}",
                kind.component()
            )),
            (State::Text(_, parts) | State::Span(_, parts), _)
                if kind.is_placeholder() || matches!(kind, Kind::Span | Kind::Note) =>
            {
                placed(Segment::TextPart(parts.next_index()))
            }
            (State::Text(..) | State::Span(..), _) => misplaced(format!(
                "<Text> accepts strings, numbers, placeholders, notes and inline <Text> or <Link> elements. Found {}.",
                kind.component()
            )),
            (State::ListItem(item, paragraph), _)
                if kind.is_placeholder()
                    || kind == Kind::Span
                    || (kind == Kind::Note && paragraph.has_content) =>
            {
                placed(Segment::ParagraphPart {
                    child: item.children.len(),
                    part: paragraph.text.next_index(),
                })
            }
            (_, Kind::Span) => misplaced(format!(
                "<rpdf-span> must be inside <Text>; found it in {}",
                parent.kind.component()
            )),
            (State::Cell(_, content), _) if kind.is_placeholder() => {
                placed(Segment::CellTextPart(content.text.next_index()))
            }
            (_, _) if kind.is_placeholder() => misplaced(format!(
                "{} must be inside <Text>; found it in {}",
                kind.component(),
                parent.kind.component()
            )),
            (State::Page { page, .. }, Kind::Note) => placed(Segment::Note(page.notes.len())),
            (State::Slot { notes, .. }, Kind::Note) => placed(Segment::Note(notes.len())),
            (State::View(view) | State::ListItem(view, _), Kind::Note) => {
                placed(Segment::Note(view.notes.len()))
            }
            // Notes in front of a text get the path of the cell's own notes
            // until the cell ends.
            (State::Cell(_, content), Kind::Note) => placed(if content.has_text() {
                Segment::CellTextPart(content.text.next_index())
            } else {
                Segment::Note(content.notes)
            }),
            (State::Page { page, .. }, _) => placed(Segment::Child(page.children.len())),
            (State::Slot { nodes, .. }, _) => placed(Segment::Child(nodes.len())),
            (State::View(view) | State::ListItem(view, _), _) => {
                placed(Segment::Child(view.children.len()))
            }
            (State::Cell(cell, _), _) => placed(Segment::Child(cell.children.len())),
            (State::Note(_), _) => misplaced(format!(
                "<Note> contains only text; found {}",
                kind.component()
            )),
            (State::Image(_) | State::Svg(_) | State::Field(_), _) => misplaced(format!(
                "{} has no children; found {}",
                parent.kind.component(),
                kind.component()
            )),
        }
    }

    /// The error for a header or footer that is not a child of a page.
    fn misplaced_slot(&self, parent: Kind) -> Error {
        let slot = match element::slot(self.lexer.attributes()) {
            Ok(slot) => slot,
            Err(error) => return self.locate(error),
        };
        // `<Header>` renders its box as a view of its own.
        let parent = match self.frames.as_slice() {
            [.., outer, _] if parent == Kind::View && outer.kind == Kind::Slot => Kind::Slot,
            _ => parent,
        };
        self.invalid(format!(
            "{} belongs directly inside <Page>; found it inside {}. Make it a child of <Page>; a fragment or a component of your own around it is fine.",
            element::slot_component(slot),
            parent.component()
        ))
    }

    // --- text -------------------------------------------------------------

    fn text(&mut self, raw: &str) -> Result<(), Error> {
        let Some(frame) = self.frames.last_mut() else {
            return self.blank_or(raw, |text| {
                format!("The markup has text outside <rpdf-document>: {text}")
            });
        };
        let kind = frame.kind;
        let pushed = match &mut frame.state {
            State::Text(_, parts) | State::Span(_, parts) => parts.push_text(raw).map(|_| ()),
            State::Cell(_, content) => content.push_text(raw),
            State::ListItem(_, paragraph) => paragraph.push_text(raw),
            State::Note(note) => values::decode_into(raw, &mut note.text),
            _ if kind.is_empty() => {
                return self.blank_or(raw, |text| {
                    format!("{} has no children; found text {text}", kind.component())
                });
            }
            State::View(view) if view.role.as_deref() == Some("list") => {
                return self.blank_or(raw, |text| {
                    format!("The text of a list must be inside <ListItem>: found {text}")
                });
            }
            _ => {
                return self.blank_or(raw, |text| {
                    format!(
                        "Text must be inside <Text>: found {text} in {}",
                        kind.component()
                    )
                });
            }
        };
        pushed.map_err(|reason| self.invalid(reason))
    }

    /// Blank text is ignored; other text is the error `message`.
    fn blank_or(&self, raw: &str, message: impl FnOnce(String) -> String) -> Result<(), Error> {
        let text = values::decode(raw).map_err(|reason| self.invalid(reason))?;
        if values::is_blank(&text) {
            return Ok(());
        }
        Err(self.invalid(message(values::quote(&text))))
    }

    // --- end tags ---------------------------------------------------------

    fn end(&mut self, tag: &str) -> Result<(), Error> {
        let Some(frame) = self.frames.pop() else {
            return Err(self.invalid(format!("</{tag}> closes no open element")));
        };
        if frame.tag.tag() != tag {
            let error = Error::new(
                ErrorCode::InvalidDocument,
                format!("</{tag}> closes <{}>", frame.tag.tag()),
            );
            let path = Self::path_of(&self.frames, Some(frame.segment));
            return Err(Self::at(error, path));
        }
        match frame.state {
            State::Document(document) => {
                self.document = Some(*document);
                return Ok(());
            }
            State::Page { page, .. } => match self.parent()? {
                State::Document(document) => document.pages.push(page),
                _ => return Err(misfit()),
            },
            State::Slot {
                name,
                nodes,
                notes,
                debug_from,
            } => {
                if nodes.len() == 1 && notes.is_empty() {
                    self.unwrap_debug_paths(&frame.segment, debug_from);
                }
                match self.parent()? {
                    State::Page { page, .. } => fill_slot(page, name, nodes, notes),
                    _ => return Err(misfit()),
                }
            }
            State::View(view) => self.attach_node(Node::View(view))?,
            State::ListItem(mut item, mut paragraph) => {
                paragraph.end(&mut item);
                self.attach_node(Node::View(item))?;
            }
            State::Text(mut text, parts) => {
                text.text = parts.finish();
                self.attach_node(Node::Text(text))?;
            }
            State::Span(mut span, parts) => {
                span.text = parts.finish();
                match self.parent()? {
                    State::Text(_, parts) | State::Span(_, parts) => {
                        parts.push_part(TextPart::Span(span))
                    }
                    State::ListItem(_, paragraph) => paragraph.push_part(TextPart::Span(span)),
                    _ => return Err(misfit()),
                }
            }
            State::Image(image) => self.attach_node(Node::Image(image))?,
            State::Svg(svg) => self.attach_node(Node::Svg(svg))?,
            State::Table(table) => self.attach_node(Node::Table(table))?,
            State::Row(row) => match self.parent()? {
                State::Table(table) => table.children.push(TableChild::Row(row)),
                _ => return Err(misfit()),
            },
            State::Cell(cell, content) => {
                let column = match frame.segment {
                    Segment::ColumnCell { column, .. } => Some(column),
                    _ => None,
                };
                let cell = self.finish_cell(cell, content, frame.segment)?;
                match (self.parent()?, column) {
                    (State::Row(row), None) => row.children.push(RowChild::Cell(cell)),
                    (State::Table(table), Some(column)) => table
                        .columns
                        .get_mut(column)
                        .ok_or_else(misfit)?
                        .cells
                        .push(RowChild::Cell(cell)),
                    _ => return Err(misfit()),
                }
            }
            State::Field(field) => match self.parent()? {
                State::Text(_, parts) | State::Span(_, parts) => {
                    parts.push_part(TextPart::Field(field));
                }
                State::ListItem(_, paragraph) => paragraph.push_part(TextPart::Field(field)),
                State::Cell(_, content) => {
                    content.first_field.get_or_insert(frame.kind);
                    content.text.push_part(TextPart::Field(field));
                }
                _ => return Err(misfit()),
            },
            State::Note(note) => match self.parent()? {
                State::Text(_, parts) | State::Span(_, parts) => {
                    parts.push_part(TextPart::Note(note));
                }
                State::Cell(_, content) => {
                    content.notes += 1;
                    content.text.push_part(TextPart::Note(note));
                }
                State::Page { page, .. } => page.notes.push(note),
                State::Slot { notes, .. } => notes.push(note),
                State::ListItem(_, paragraph) if paragraph.has_content => {
                    paragraph.push_part(TextPart::Note(note));
                }
                State::View(view) | State::ListItem(view, _) => view.notes.push(note),
                _ => return Err(misfit()),
            },
        }
        Ok(())
    }

    /// A slot with one node holds that node itself (`pages[0].header`), not
    /// a wrapper view; its debug paths lose the `.children[0]`.
    fn unwrap_debug_paths(&mut self, slot: &Segment, from: usize) {
        let Some(paths) = self.debug.as_mut().filter(|paths| paths.len() > from) else {
            return;
        };
        let prefix = format!("{}.children[0]", Self::path_of(&self.frames, Some(*slot)));
        for entry in paths.iter_mut().skip(from) {
            if let Some(rest) = entry.path.strip_prefix(&prefix) {
                entry.path = format!("{}{rest}", prefix.trim_end_matches(".children[0]"));
            }
        }
    }

    /// Notes in front of the text of a cell are parts of that text; their
    /// debug paths say so.
    fn move_debug_paths(&mut self, cell: Segment, content: &CellContent) {
        let from = content.debug_from;
        let Some(paths) = self.debug.as_mut().filter(|paths| paths.len() > from) else {
            return;
        };
        let cell = Self::path_of(&self.frames, Some(cell));
        let mut notes = 0;
        for (index, part) in content.text.parts.iter().enumerate() {
            match part {
                TextPart::Note(_) => {}
                TextPart::Text(text) if values::is_blank(text) => continue,
                _ => break,
            }
            let path = format!("{cell}.notes[{notes}]");
            notes += 1;
            let entry = paths.iter_mut().skip(from).find(|entry| entry.path == path);
            if let Some(entry) = entry {
                entry.path = format!("{cell}.children[0].text[{index}]");
            }
        }
    }

    /// A cell holds content nodes, or text and placeholders that become one
    /// text node; mixing them is an error, as in the own runtime.
    fn finish_cell(
        &mut self,
        mut cell: CellNode,
        content: CellContent,
        segment: Segment,
    ) -> Result<CellNode, Error> {
        if !content.has_text() {
            let parts = content.text.parts.into_iter();
            let note = |part| match part {
                TextPart::Note(note) => Some(note),
                _ => None,
            };
            cell.notes = parts.filter_map(note).collect();
            return Ok(cell);
        }
        if cell.children.is_empty() {
            self.move_debug_paths(segment, &content);
            cell.children = vec![Node::Text(TextNode::new(content.text.finish()))];
            return Ok(cell);
        }
        let message = match (content.first_text, content.first_field) {
            (Some((part, range)), _) => {
                let text = content.text.text_at(part, range).ok_or_else(misfit)?;
                let text = values::quote(text);
                format!("Text must be inside <Text>: found {text} in <Cell>")
            }
            (None, Some(kind)) => {
                format!(
                    "{} must be inside <Text>; found it in <Cell>",
                    kind.component()
                )
            }
            (None, None) => String::new(),
        };
        Err(Error::new(ErrorCode::InvalidDocument, message)
            .at(Self::path_of(&self.frames, Some(segment))))
    }

    /// The open element a finished one goes into.
    fn parent(&mut self) -> Result<&mut State, Error> {
        self.frames
            .last_mut()
            .map(|frame| &mut frame.state)
            .ok_or_else(misfit)
    }

    /// Hands a finished content node to the open element around it.
    fn attach_node(&mut self, node: Node) -> Result<(), Error> {
        match self.parent()? {
            State::Page { page, .. } => page.children.push(node),
            State::Slot { nodes, .. } => nodes.push(node),
            State::View(view) | State::ListItem(view, _) => view.children.push(node),
            State::Cell(cell, _) => cell.children.push(node),
            _ => return Err(misfit()),
        }
        Ok(())
    }
}

/// An element ended in a parent that cannot hold it, which the placement
/// rules rule out.
fn misfit() -> Error {
    Error::new(
        ErrorCode::Internal,
        "a markup element ended in a parent that cannot hold it",
    )
}

/// Sets a page's header or footer from a slot: no nodes leave the
/// template's field unset and remove a variant's, one node is the region,
/// several or notes get a view around them.
fn fill_slot(page: &mut Page, name: RegionSlot, mut nodes: Vec<Node>, notes: Vec<NoteNode>) {
    let node = match nodes.len() {
        0 if notes.is_empty() => None,
        1 if notes.is_empty() => nodes.pop(),
        _ => Some(Node::View(ViewNode {
            children: nodes,
            notes,
            ..ViewNode::default()
        })),
    }
    .map(Box::new);
    let Some(kind) = name.variant else {
        match name.kind {
            RegionKind::Header => page.header = node,
            RegionKind::Footer => page.footer = node,
        }
        return;
    };
    let variant = match kind {
        VariantKind::First => &mut page.first,
        VariantKind::Odd => &mut page.odd,
        VariantKind::Even => &mut page.even,
        VariantKind::Last => &mut page.last,
    }
    .get_or_insert_with(Default::default);
    let value = node.map_or(Override::Remove, Override::Set);
    match name.kind {
        RegionKind::Header => variant.header = value,
        RegionKind::Footer => variant.footer = value,
    }
}
