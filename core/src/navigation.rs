//! Links, anchors and the document outline: `id`, `href` and `bookmark`
//! checked against the whole document while decoding, and what layout keeps
//! of them per box.
//!
//! - `id` names a node's first fragment as a PDF named destination, so
//!   `#id` links inside the document and `file.pdf#id` links from outside
//!   reach it. Ids are unique.
//! - `href` makes a view or inline span a link: `#id` must name a node; other targets must
//!   be `http`, `https`, `mailto` or `tel` URIs (no `javascript:`, `file:` or
//!   relative paths).
//! - Text nodes with a heading role (`h1`–`h6`) are outline entries
//!   automatically, like the document outline of HTML-to-PDF tools;
//!   `bookmark` adds an entry to any node (tables included), or changes or
//!   (with `false`) removes a heading's entry.

use std::collections::HashMap;
use std::fmt::{Display, Write as _};
use std::sync::Arc;

use crate::display::LinkTarget;
use crate::error::{Error, invalid};
use crate::ir::{
    BookmarkSetting, Dataset, Document, Node, Placeholder, TableChild, TextContent, TextPart,
};
use crate::table::row_cells;
use crate::tagging::heading;

/// URI schemes a link may open.
const SCHEMES: [&str; 4] = ["http", "https", "mailto", "tel"];

/// What one box contributes to navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Navigation {
    pub(crate) id: Option<String>,
    pub(crate) link: Option<LinkTarget>,
    pub(crate) bookmark: Option<OutlineMark>,
    /// What a live preview reports for clicks on the box.
    pub(crate) element: Option<Arc<ElementData>>,
}

/// The `id` and `data-*` attributes of an element.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ElementData {
    pub(crate) id: Option<String>,
    pub(crate) dataset: Dataset,
}

/// What a preview reports for an element; `None` for most of them.
pub(crate) fn element(id: Option<&str>, dataset: Option<&Dataset>) -> Option<Arc<ElementData>> {
    let dataset = dataset.filter(|dataset| !dataset.0.is_empty());
    (id.is_some() || dataset.is_some()).then(|| {
        Arc::new(ElementData {
            id: id.map(str::to_owned),
            dataset: dataset.cloned().unwrap_or_default(),
        })
    })
}

/// The navigation of a table row or cell, which has only `data-*`
/// attributes.
pub(crate) fn of_part(dataset: Option<&Dataset>) -> Option<Box<Navigation>> {
    element(None, dataset).map(|element| {
        Box::new(Navigation {
            id: None,
            link: None,
            bookmark: None,
            element: Some(element),
        })
    })
}

/// A node's outline entry before layout places it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutlineMark {
    pub(crate) title: String,
    /// From 1.
    pub(crate) level: u8,
}

/// The navigation fields of any node kind.
struct Fields<'a> {
    id: Option<&'a str>,
    href: Option<&'a str>,
    bookmark: Option<&'a BookmarkSetting>,
    /// The text of a text node.
    text: Option<&'a TextContent>,
    /// `1`–`6` for a text node with the role `h1`–`h6`.
    heading: Option<u8>,
    dataset: Option<&'a Dataset>,
}

fn fields(node: &Node) -> Fields<'_> {
    match node {
        Node::View(view) => Fields {
            id: view.id.as_deref(),
            href: view.href.as_deref(),
            bookmark: view.bookmark.as_ref(),
            text: None,
            heading: None,
            dataset: view.dataset.as_ref(),
        },
        Node::Text(text) => Fields {
            id: text.id.as_deref(),
            href: None,
            bookmark: text.bookmark.as_ref(),
            text: Some(&text.text),
            heading: text.role.as_deref().and_then(heading),
            dataset: text.dataset.as_ref(),
        },
        Node::Image(image) => Fields {
            id: image.id.as_deref(),
            href: None,
            bookmark: image.bookmark.as_ref(),
            text: None,
            heading: None,
            dataset: image.dataset.as_ref(),
        },
        Node::Svg(svg) => Fields {
            id: svg.id.as_deref(),
            href: None,
            bookmark: svg.bookmark.as_ref(),
            text: None,
            heading: None,
            dataset: svg.dataset.as_ref(),
        },
        Node::Table(table) => Fields {
            id: table.id.as_deref(),
            href: None,
            bookmark: table.bookmark.as_ref(),
            text: None,
            heading: None,
            dataset: table.dataset.as_ref(),
        },
    }
}

/// Text as an outline title: white space collapsed to single spaces.
fn title_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An invalid `bookmark`: the field of it the error points at and why.
type BookmarkProblem = (&'static str, &'static str);

fn check_bookmark(fields: &Fields<'_>) -> Result<(), BookmarkProblem> {
    if let Some(BookmarkSetting::Entry(bookmark)) = fields.bookmark {
        if bookmark.level == Some(0) {
            return Err((
                "level",
                "bookmark levels count from 1; `bookmark: false` keeps a node out of the outline",
            ));
        }
        if bookmark.title.is_none() && fields.text.is_none() {
            return Err(("title", "a bookmark of a view, image or SVG needs a title"));
        }
    }
    Ok(())
}

/// The outline entry of a node with a valid bookmark or heading role, whose
/// text reads `text`.
fn outline_mark(fields: &Fields<'_>, text: impl Fn(&TextContent) -> String) -> Option<OutlineMark> {
    check_bookmark(fields).ok()?;
    let text_title = || fields.text.map(|content| title_text(&text(content)));
    let (title, level) = match (fields.bookmark, fields.heading) {
        (None, None) | (Some(BookmarkSetting::Off), _) => return None,
        (None, Some(level)) => (text_title(), level),
        (Some(BookmarkSetting::Entry(bookmark)), heading) => (
            bookmark
                .title
                .as_deref()
                .map(title_text)
                .or_else(text_title),
            bookmark.level.or(heading).unwrap_or(1),
        ),
    };
    title
        .filter(|title| !title.is_empty())
        .map(|title| OutlineMark { title, level })
}

pub(crate) fn link_target(href: &str) -> Option<LinkTarget> {
    if let Some(name) = href.strip_prefix('#') {
        return Some(LinkTarget::Anchor(name.into()));
    }
    let (scheme, rest) = href.split_once(':')?;
    let known = SCHEMES
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known));
    (known && !rest.is_empty()).then(|| LinkTarget::Uri(href.into()))
}

/// `uri` as a PDF URI action holds it: in 7-bit ASCII (ISO 32000-1,
/// 12.6.4.7), with the UTF-8 bytes beyond ASCII, spaces and control
/// characters percent-encoded. Everything else, `%` escapes included, is
/// kept as written.
pub(crate) fn ascii_uri(uri: &Arc<str>) -> Arc<str> {
    let escaped = |byte: u8| !(0x21..=0x7E).contains(&byte);
    if !uri.bytes().any(escaped) {
        return Arc::clone(uri);
    }
    let mut ascii = String::with_capacity(uri.len() * 3);
    for byte in uri.bytes() {
        if escaped(byte) {
            let _ = write!(ascii, "%{byte:02X}");
        } else {
            ascii.push(char::from(byte));
        }
    }
    ascii.into()
}

/// What layout keeps of a node's navigation fields; `None` for most nodes.
/// The document was validated, so invalid fields are left out here. `text`
/// gives what a text reads as.
pub(crate) fn of(node: &Node, text: impl Fn(&TextContent) -> String) -> Option<Box<Navigation>> {
    let fields = fields(node);
    let navigation = Navigation {
        id: fields.id.map(str::to_owned),
        link: fields.href.and_then(link_target),
        bookmark: outline_mark(&fields, text),
        element: element(fields.id, fields.dataset),
    };
    (navigation.link.is_some() || navigation.bookmark.is_some() || navigation.element.is_some())
        .then(|| Box::new(navigation))
}

/// Checks ids, link targets, page references and bookmarks of the whole document.
///
/// # Errors
///
/// [`ErrorCode::InvalidDocument`](crate::ErrorCode::InvalidDocument) for an
/// empty or repeated `id`, an `href` or page reference that names no node,
/// an unsupported URI scheme, and a bookmark without a title on a node
/// without text.
pub(crate) fn validate(document: &Document) -> Result<(), Error> {
    let mut checker = Checker::default();
    for (index, page) in document.pages.iter().enumerate() {
        checker.children(&page.children, &format_args!("pages[{index}]"), false)?;
        for (slot, node) in page.regions() {
            checker.node(node, &slot.display_path(index), false)?;
        }
    }
    for (path, href) in &checker.links {
        let message = match link_target(href) {
            Some(LinkTarget::Anchor(name)) if !checker.ids.contains_key(name.as_ref()) => format!(
                "the link target #{name} does not exist; give the target node id \"{name}\""
            ),
            Some(_) => continue,
            None => format!("href \"{href}\" must be #id or an http, https, mailto or tel URI"),
        };
        return Err(invalid(message, format!("{path}.href")));
    }
    for (path, target) in checker.references {
        if target.is_empty() {
            return Err(invalid("a page reference needs a target id", path));
        }
        if !checker.ids.contains_key(target) {
            return Err(invalid(
                format!("the page reference target #{target} does not exist"),
                path,
            ));
        }
    }
    Ok(())
}

#[derive(Default)]
struct Checker<'a> {
    /// Ids and the path of the node that has each.
    ids: HashMap<&'a str, String>,
    /// Paths and `href` values of links, checked once every id is known.
    links: Vec<(String, &'a str)>,
    /// Field paths and target ids, checked once every id is known.
    references: Vec<(String, &'a str)>,
}

impl<'a> Checker<'a> {
    fn children(
        &mut self,
        children: &'a [Node],
        parent: &dyn Display,
        inside_link: bool,
    ) -> Result<(), Error> {
        for (index, node) in children.iter().enumerate() {
            self.node(
                node,
                &format_args!("{parent}.children[{index}]"),
                inside_link,
            )?;
        }
        Ok(())
    }

    fn node(&mut self, node: &'a Node, path: &dyn Display, inside_link: bool) -> Result<(), Error> {
        let fields = fields(node);
        if let Some(id) = fields.id {
            if id.is_empty() {
                return Err(invalid("an id must not be empty", format!("{path}.id")));
            }
            if let Some(first) = self.ids.get(id) {
                return Err(invalid(
                    format!("id \"{id}\" is already used at {first}"),
                    format!("{path}.id"),
                ));
            }
            self.ids.insert(id, path.to_string());
        }
        if let Some(href) = fields.href {
            self.links.push((path.to_string(), href));
        }
        let inside_link = inside_link || fields.href.is_some();
        if let Some(text) = fields.text {
            self.text(text, path, inside_link)?;
        }
        if let Err((field, message)) = check_bookmark(&fields) {
            return Err(invalid(message, format!("{path}.bookmark.{field}")));
        }
        match node {
            Node::View(view) => self.children(&view.children, path, inside_link)?,
            Node::Table(table) => {
                for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
                    let row_path = &format_args!("{path}.children[{row_index}]");
                    for (cell_index, cell) in row_cells(row).enumerate() {
                        let cell_path = &format_args!("{row_path}.children[{cell_index}]");
                        self.children(&cell.children, cell_path, inside_link)?;
                    }
                }
            }
            Node::Text(_) | Node::Image(_) | Node::Svg(_) => {}
        }
        Ok(())
    }

    fn text(
        &mut self,
        text: &'a TextContent,
        path: &dyn Display,
        inside_link: bool,
    ) -> Result<(), Error> {
        let TextContent::Parts(parts) = text else {
            return Ok(());
        };
        for (index, part) in parts.iter().enumerate() {
            let part_path = &format_args!("{path}.text[{index}]");
            match part {
                TextPart::Field(Placeholder::PageReference(reference)) => {
                    self.references
                        .push((format!("{part_path}.target"), &reference.target));
                }
                TextPart::Span(span) => {
                    if let Some(role) = span.role.as_deref()
                        && !matches!(role, "span" | "strong" | "em" | "code")
                    {
                        return Err(invalid(
                            format!("inline role \"{role}\" must be span, strong, em or code"),
                            format!("{part_path}.role"),
                        ));
                    }
                    if let Some(href) = span.href.as_deref() {
                        if inside_link {
                            return Err(invalid(
                                "an inline link cannot be nested inside another link",
                                format!("{part_path}.href"),
                            ));
                        }
                        self.links.push((part_path.to_string(), href));
                    }
                    self.text(&span.text, part_path, inside_link || span.href.is_some())?;
                }
                TextPart::Text(_) | TextPart::Field(_) | TextPart::Note(_) => {}
            }
        }
        Ok(())
    }
}
