//! Tagged PDF, PDF/UA-1 and the accessible PDF/A levels: what the IR's
//! `role`, `alt` and `scope` fields mean in the structure tree, and the
//! checks a tagged document must pass before layout (roles, alt text, the
//! title and language these standards need).
//!
//! Layout gives every box the [`Role`] of its node (`layout/structure`
//! builds the structure tree from them) and the writer turns that tree into
//! krilla's tag tree. Untagged documents skip all of it.

use std::collections::HashSet;

use crate::error::{Error, ErrorCode};
use crate::ir::{Document, Node, Standard, TableChild};
use crate::table::row_cells;
use crate::warning::{Warning, WarningCode};

/// What a node is in the structure tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// No element of its own: its content belongs to the enclosing element
    /// (views without a role, `presentation` tables and texts).
    Transparent,
    /// Decoration: the node and its subtree are painted as artifacts.
    Artifact,
    /// A text without a role: a paragraph, unless the enclosing element
    /// holds text itself (a table cell, a heading, a caption, a label, a
    /// figure or a link).
    Text,
    Paragraph,
    /// `h1`–`h6`.
    Heading(u8),
    Caption,
    BlockQuote,
    Code,
    /// The bullet or number of a list item.
    Label,
    Part,
    Section,
    Article,
    Division,
    Figure,
    List,
    ListItem,
    Standard(StandardRole),
    Table,
    HeaderCell,
    DataCell,
}

/// Additional PDF structure roles supported by text and views.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StandardRole {
    Span,
    Em,
    Strong,
    Note,
    Reference,
    Toc,
    TocItem,
    Formula,
}

/// The kinds of node a role belongs to, for parsing and messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    View,
    Text,
    Image,
    Table,
    Cell,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::View => "a view",
            Self::Text => "a text",
            Self::Image => "an image or SVG",
            Self::Table => "a table",
            Self::Cell => "a table cell",
        }
    }

    fn roles(self) -> &'static str {
        match self {
            Self::View => {
                "section, article, part, div, blockquote, caption, figure, list, listitem, label, \
                 p, h1–h6, code, span, em, strong, note, reference, toc, tocitem, formula, \
                 presentation, artifact"
            }
            Self::Text => {
                "p, h1–h6, caption, blockquote, code, label, span, em, strong, note, reference, \
                 formula, presentation, artifact"
            }
            Self::Image => "figure, artifact",
            Self::Table => "table, presentation, artifact",
            Self::Cell => "th, td",
        }
    }
}

/// The heading level of `h1`–`h6`.
fn heading(role: &str) -> Option<u8> {
    match role {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

/// The role `role` names on a node of `kind`; `None` for an unknown one.
fn parse(kind: Kind, role: &str) -> Option<Role> {
    if let Some(level) = heading(role)
        && matches!(kind, Kind::View | Kind::Text)
    {
        return Some(Role::Heading(level));
    }
    Some(match (kind, role) {
        (Kind::View | Kind::Text | Kind::Table, "presentation" | "none") => Role::Transparent,
        (Kind::View | Kind::Text | Kind::Image | Kind::Table, "artifact") => Role::Artifact,
        (Kind::View | Kind::Text, "p") => Role::Paragraph,
        (Kind::View | Kind::Text, "caption") => Role::Caption,
        (Kind::View | Kind::Text, "blockquote") => Role::BlockQuote,
        (Kind::View | Kind::Text, "code") => Role::Code,
        (Kind::View | Kind::Text, "label") => Role::Label,
        (Kind::View, "part") => Role::Part,
        (Kind::View, "section") => Role::Section,
        (Kind::View, "article") => Role::Article,
        (Kind::View, "div") => Role::Division,
        (Kind::View | Kind::Image, "figure") => Role::Figure,
        (Kind::View, "list") => Role::List,
        (Kind::View, "listitem") => Role::ListItem,
        (Kind::View | Kind::Text, "span") => Role::Standard(StandardRole::Span),
        (Kind::View | Kind::Text, "em") => Role::Standard(StandardRole::Em),
        (Kind::View | Kind::Text, "strong") => Role::Standard(StandardRole::Strong),
        (Kind::View | Kind::Text, "note") => Role::Standard(StandardRole::Note),
        (Kind::View | Kind::Text, "reference") => Role::Standard(StandardRole::Reference),
        (Kind::View, "toc") => Role::Standard(StandardRole::Toc),
        (Kind::View, "tocitem" | "toci") => Role::Standard(StandardRole::TocItem),
        (Kind::View | Kind::Text, "formula") => Role::Standard(StandardRole::Formula),
        (Kind::Table, "table") => Role::Table,
        (Kind::Cell, "th") => Role::HeaderCell,
        (Kind::Cell, "td") => Role::DataCell,
        _ => return None,
    })
}

/// The default role of a node of `kind`.
fn default_role(kind: Kind) -> Role {
    match kind {
        Kind::View => Role::Transparent,
        Kind::Text => Role::Text,
        Kind::Image => Role::Figure,
        Kind::Table => Role::Table,
        Kind::Cell => Role::DataCell,
    }
}

fn role_of(kind: Kind, role: Option<&str>) -> Role {
    role.and_then(|role| parse(kind, role))
        .unwrap_or_else(|| default_role(kind))
}

/// The role of a content node. An empty `alt` marks a figure as decorative.
pub(crate) fn node_role(node: &Node) -> Role {
    match node {
        Node::View(view)
            if view.alt.as_deref() == Some("") && view.role.as_deref() == Some("figure") =>
        {
            Role::Artifact
        }
        Node::View(view) => role_of(Kind::View, view.role.as_deref()),
        Node::Text(text) => role_of(Kind::Text, text.role.as_deref()),
        Node::Image(image) if image.alt.as_deref() == Some("") => Role::Artifact,
        Node::Image(image) => role_of(Kind::Image, image.role.as_deref()),
        Node::Svg(svg) if svg.alt.as_deref() == Some("") => Role::Artifact,
        Node::Svg(svg) => role_of(Kind::Image, svg.role.as_deref()),
        Node::Table(table) => role_of(Kind::Table, table.role.as_deref()),
    }
}

/// The role a cell's `role` asks for; `None` takes the default of its row
/// (header cells in header rows, data cells elsewhere).
pub(crate) fn cell_role(role: Option<&str>) -> Option<Role> {
    role.and_then(|role| parse(Kind::Cell, role))
}

/// Checks a tagged document before layout and returns its warnings in
/// document order: `UNKNOWN_ROLE` once per role, `MISSING_ALT_TEXT` for
/// every image, SVG, figure view and formula without a nonblank `alt`
/// that is not decorative
/// (headers, footers and the inside of artifacts and figures need none).
/// Untagged documents have no warnings here.
///
/// # Errors
///
/// [`ErrorCode::StandardViolation`] for PDF/UA-1 without `meta.title`, for
/// PDF/UA-1 and the accessible PDF/A levels without `meta.lang` or with a
/// missing alt text; [`ErrorCode::InvalidDocument`] in `strict` mode for a
/// missing alt text or an unknown role.
pub(crate) fn check(document: &Document, strict: bool) -> Result<Vec<Warning>, Error> {
    if !document.is_tagged() {
        return Ok(Vec::new());
    }
    // PDF/UA-1 first: its messages name the stricter requirements.
    let standard = document
        .standards
        .iter()
        .filter(|standard| standard.requires_tagging())
        .min_by_key(|standard| **standard != Standard::PdfUa1)
        .copied();
    if let Some(standard) = standard {
        check_metadata(document, standard)?;
    }
    let mut checker = Checker {
        warnings: Vec::new(),
        roles: HashSet::new(),
        strict,
        standard,
    };
    for (index, page) in document.pages.iter().enumerate() {
        let path = format!("pages[{index}]");
        checker.nodes(&page.children, &path, Context::Content)?;
        for (slot, node) in page.regions() {
            checker.node(node, &slot.path(index), Context::Artifact)?;
        }
    }
    Ok(checker.warnings)
}

/// The document-level requirements of a standard that requires tagging:
/// a title for PDF/UA-1, the language for all of them.
fn check_metadata(document: &Document, standard: Standard) -> Result<(), Error> {
    let missing = |field: &str| field.trim().is_empty();
    let name = standard.as_str();
    if standard == Standard::PdfUa1 && document.meta.title.as_deref().is_none_or(missing) {
        return Err(Error::new(
            ErrorCode::StandardViolation,
            format!(
                "{name} needs a document title (`title`), which viewers show in their title bar"
            ),
        )
        .at("meta.title"));
    }
    if document.meta.lang.as_deref().is_none_or(missing) {
        return Err(Error::new(
            ErrorCode::StandardViolation,
            format!("{name} needs the document language (`lang`), for example `en` or `de-DE`"),
        )
        .at("meta.lang"));
    }
    Ok(())
}

/// Where a node sits, for the alt text rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Context {
    /// Real content: images need alt text.
    Content,
    /// Inside a figure or formula view, whose alt text covers its contents.
    Figure,
    /// Headers, footers and decorative subtrees: no alt text needed.
    Artifact,
}

struct Checker {
    warnings: Vec<Warning>,
    /// Unknown roles reported so far.
    roles: HashSet<String>,
    strict: bool,
    /// The standard that requires alt text, if any.
    standard: Option<Standard>,
}

impl Checker {
    fn nodes(&mut self, nodes: &[Node], parent: &str, context: Context) -> Result<(), Error> {
        for (index, node) in nodes.iter().enumerate() {
            self.node(node, &format!("{parent}.children[{index}]"), context)?;
        }
        Ok(())
    }

    fn node(&mut self, node: &Node, path: &str, context: Context) -> Result<(), Error> {
        let (kind, role) = match node {
            Node::View(view) => (Kind::View, view.role.as_deref()),
            Node::Text(text) => (Kind::Text, text.role.as_deref()),
            Node::Image(image) => (Kind::Image, image.role.as_deref()),
            Node::Svg(svg) => (Kind::Image, svg.role.as_deref()),
            Node::Table(table) => (Kind::Table, table.role.as_deref()),
        };
        self.role(kind, role, path)?;
        let role = node_role(node);
        let inner = match (context, role) {
            (Context::Artifact, _) | (_, Role::Artifact) => Context::Artifact,
            (Context::Figure, _) => Context::Figure,
            (Context::Content, Role::Figure | Role::Standard(StandardRole::Formula)) => {
                let alt = match node {
                    Node::View(view) => view.alt.as_deref(),
                    Node::Text(text) => text.alt.as_deref(),
                    Node::Image(image) => image.alt.as_deref(),
                    Node::Svg(svg) => svg.alt.as_deref(),
                    Node::Table(_) => None,
                };
                if alt.is_none_or(|alt| alt.trim().is_empty()) {
                    self.missing_alt(kind, role, path)?;
                }
                Context::Figure
            }
            (Context::Content, _) => Context::Content,
        };
        match node {
            Node::View(view) => self.nodes(&view.children, path, inner),
            Node::Text(_) | Node::Image(_) | Node::Svg(_) => Ok(()),
            Node::Table(table) => {
                for (row_index, TableChild::Row(row)) in table.children.iter().enumerate() {
                    for (cell_index, cell) in row_cells(row).enumerate() {
                        let cell_path =
                            format!("{path}.children[{row_index}].children[{cell_index}]");
                        self.role(Kind::Cell, cell.role.as_deref(), &cell_path)?;
                        self.nodes(&cell.children, &cell_path, inner)?;
                    }
                }
                Ok(())
            }
        }
    }

    /// Reports an unknown role, once per role.
    fn role(&mut self, kind: Kind, role: Option<&str>, path: &str) -> Result<(), Error> {
        let Some(role) = role else {
            return Ok(());
        };
        if parse(kind, role).is_some() || !self.roles.insert(role.to_owned()) {
            return Ok(());
        }
        let message = format!(
            "`{role}` is not a role of {}; it keeps its default role (roles: {})",
            kind.name(),
            kind.roles()
        );
        if self.strict {
            return Err(Error::strict(WarningCode::UnknownRole, message).at(format!("{path}.role")));
        }
        self.warnings
            .push(Warning::new(WarningCode::UnknownRole, message).at(format!("{path}.role")));
        Ok(())
    }

    fn missing_alt(&mut self, kind: Kind, role: Role, path: &str) -> Result<(), Error> {
        let (what, decoration) = match (kind, role) {
            (_, Role::Standard(StandardRole::Formula)) => ("a formula", "`role=\"artifact\"`"),
            (Kind::View, _) => ("a figure", "`alt=\"\"` or `role=\"artifact\"`"),
            _ => ("an image", "`alt=\"\"` or `role=\"artifact\"`"),
        };
        let message = format!(
            "{what} without nonblank `alt`: describe it for screen readers, or mark it decorative with {decoration}"
        );
        if let Some(standard) = self.standard {
            return Err(Error::new(
                ErrorCode::StandardViolation,
                format!("{} needs alt text: {message}", standard.as_str()),
            )
            .at(path));
        }
        if self.strict {
            return Err(Error::strict(WarningCode::MissingAltText, message).at(path));
        }
        self.warnings
            .push(Warning::new(WarningCode::MissingAltText, message).at(path));
        Ok(())
    }
}
