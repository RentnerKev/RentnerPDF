//! The structure tree of a tagged document, built from the box tree once it
//! exists and before anything is painted.
//!
//! Elements follow document order (box ids are pre-order), not paint order:
//! flex and grid `order`, absolute positioning and the visual order of table
//! sections do not change the reading order, except that a table's header
//! rows come before its body and its footer rows after it. Elements point at
//! their content by [`ContentKey`] (the box): every fragment the painter draws
//! for a box joins the same leaf, so a paragraph split over pages stays one
//! element. Decorative subtrees, headers, footers, repeated table rows,
//! running totals and box decoration are artifacts; the painter marks them
//! with the flags computed here.

use std::collections::HashMap;

use super::table::TableBox;
use super::tree::{BoxId, BoxKind, BoxNode, BoxTree};
use crate::display::{ContentKey, Element, ElementKind, Kid, LinkTarget, Structure};
use crate::ir::{CellNode, HeaderScope, Node};
use crate::table::{CellPlace, Section};
use crate::tagging::{Role, cell_role, node_role};

/// What a box's IR node says about its place in the structure tree.
pub(crate) struct BoxTag {
    pub(super) role: Role,
    /// Replacement text of images, SVGs, figure views and texts.
    pub(super) alt: Option<String>,
    /// The node's own `lang`.
    pub(super) lang: Option<String>,
    /// Header cells: the cells the header applies to.
    pub(super) scope: Option<HeaderScope>,
}

impl BoxTag {
    pub(super) fn of(node: &Node) -> Self {
        let (alt, lang) = match node {
            Node::View(view) => (view.alt.clone(), view.lang.clone()),
            Node::Text(text) => (text.alt.clone(), text.lang.clone()),
            Node::Image(image) => (image.alt.clone(), None),
            Node::Svg(svg) => (svg.alt.clone(), None),
            Node::Table(table) => (None, table.lang.clone()),
        };
        Self {
            role: node_role(node),
            alt,
            lang,
            scope: None,
        }
    }

    /// A table cell's tag; [`Role::Transparent`] stands for the default of
    /// its row.
    pub(super) fn cell(cell: &CellNode) -> Self {
        Self {
            role: cell_role(cell.role.as_deref()).unwrap_or(Role::Transparent),
            alt: None,
            lang: cell.lang.clone(),
            scope: cell.scope,
        }
    }
}

/// The structure tree and what painting needs to mark content.
pub(super) struct Tagging {
    /// Per box: whether its content is an artifact (decorative subtrees).
    artifact: Vec<bool>,
    /// The alt text of every link box's annotations.
    links: HashMap<BoxId, String>,
    pub(super) structure: Structure,
}

impl Tagging {
    pub(super) fn is_artifact(&self, id: BoxId) -> bool {
        self.artifact.get(id.index()).copied().unwrap_or(false)
    }

    pub(super) fn link_alt(&self, id: BoxId) -> Option<&str> {
        self.links.get(&id).map(String::as_str)
    }
}

/// The content key of box `id`.
pub(super) fn key(id: BoxId) -> ContentKey {
    ContentKey(u32::try_from(id.index()).unwrap_or(u32::MAX))
}

/// Builds the structure tree of `tree`; `lang` is the document language.
pub(super) fn build(tree: &BoxTree, lang: Option<&str>) -> Tagging {
    let mut builder = Builder {
        tree,
        elements: Vec::new(),
        artifact: vec![false; tree.nodes.len()],
        links: HashMap::new(),
    };
    let scope = Scope {
        holds_text: false,
        figure: false,
        list: false,
        list_item: false,
        lang,
        element_lang: lang,
    };
    let mut roots = Vec::new();
    for template in &tree.templates {
        for child in builder.children(template.root) {
            builder.walk(child, scope, &mut roots);
        }
    }
    // Headers and footers are artifacts; their links still need elements,
    // which follow the content.
    for region in &tree.regions {
        builder.artifact_subtree(region.root, &mut roots);
    }
    Tagging {
        artifact: builder.artifact,
        links: builder.links,
        structure: Structure {
            elements: builder.elements,
            roots,
        },
    }
}

/// The enclosing element's rules for the nodes inside it.
#[derive(Debug, Clone, Copy)]
struct Scope<'t> {
    /// The element takes text content directly (cells, headings, links …).
    holds_text: bool,
    /// Inside a figure: all content belongs to the figure.
    figure: bool,
    /// Directly inside a list: items are list items.
    list: bool,
    /// Directly inside a list item: labels are labels.
    list_item: bool,
    /// The language in effect, from the nodes' `lang`.
    lang: Option<&'t str>,
    /// The language of the enclosing element.
    element_lang: Option<&'t str>,
}

impl<'t> Scope<'t> {
    /// The scope inside a new element that has the language in effect.
    fn inside(self, holds_text: bool) -> Self {
        Self {
            holds_text,
            list: false,
            list_item: false,
            element_lang: self.lang,
            ..self
        }
    }

    /// The `lang` an element needs: the language in effect where it
    /// differs from the enclosing element's.
    fn element_lang(self) -> Option<String> {
        (self.lang != self.element_lang)
            .then_some(self.lang)
            .flatten()
            .map(str::to_owned)
    }
}

struct Builder<'t> {
    tree: &'t BoxTree,
    elements: Vec<Element>,
    artifact: Vec<bool>,
    links: HashMap<BoxId, String>,
}

impl<'t> Builder<'t> {
    /// The children of `id` in document order (layout order sorts flex
    /// and grid items by `order`).
    fn children(&self, id: BoxId) -> Vec<BoxId> {
        let mut children = self.tree.node(id).children.clone();
        children.sort_unstable();
        children
    }

    /// The role of a box: its node's, or its kind's default.
    fn role_of(node: &BoxNode) -> Role {
        match (&node.tag, &node.kind) {
            (Some(tag), _) => tag.role,
            (None, BoxKind::Text(_)) => Role::Text,
            (None, BoxKind::Image(_)) => Role::Figure,
            (None, BoxKind::Table(_)) => Role::Table,
            (None, BoxKind::Container) => Role::Transparent,
        }
    }

    fn push(&mut self, kind: ElementKind, lang: Option<String>, alt: Option<String>) -> usize {
        self.elements.push(Element {
            kind,
            lang,
            alt,
            kids: Vec::new(),
        });
        self.elements.len() - 1
    }

    fn set_kids(&mut self, element: usize, kids: Vec<Kid>) {
        if let Some(element) = self.elements.get_mut(element) {
            element.kids = kids;
        }
    }

    /// An element of `kind` holding `kids`.
    fn element(
        &mut self,
        kind: ElementKind,
        lang: Option<String>,
        alt: Option<String>,
        kids: Vec<Kid>,
    ) -> Kid {
        let element = self.push(kind, lang, alt);
        self.set_kids(element, kids);
        Kid::Element(element)
    }

    /// Adds box `id` and its subtree to `out`.
    fn walk(&mut self, id: BoxId, scope: Scope<'t>, out: &mut Vec<Kid>) {
        let tree = self.tree;
        let node = tree.node(id);
        if node.is_hidden() {
            return;
        }
        let tag = node.tag.as_deref();
        let role = Self::role_of(node);
        if role == Role::Artifact {
            self.artifact_subtree(id, out);
            return;
        }
        let scope = Scope {
            lang: tag.and_then(|tag| tag.lang.as_deref()).or(scope.lang),
            ..scope
        };
        if let Some(target) = node.nav.as_ref().and_then(|nav| nav.link.as_ref()) {
            let alt = self.link_alt(id, target);
            self.links.insert(id, alt.clone());
            let link = self.push(ElementKind::Link, scope.element_lang(), Some(alt));
            let mut kids = Vec::new();
            self.node(id, node, role, scope.inside(true), &mut kids);
            kids.push(Kid::Annotations(key(id)));
            self.set_kids(link, kids);
            out.push(Kid::Element(link));
            return;
        }
        self.node(id, node, role, scope, out);
    }

    /// Adds box `id` with role `role` (not an artifact) to `out`.
    fn node(
        &mut self,
        id: BoxId,
        node: &BoxNode,
        role: Role,
        scope: Scope<'t>,
        out: &mut Vec<Kid>,
    ) {
        let alt = node.tag.as_deref().and_then(|tag| tag.alt.clone());
        match &node.kind {
            BoxKind::Text(_) => self.text(id, role, alt, scope, out),
            BoxKind::Image(_) => {
                if scope.figure {
                    self.content(id, None, scope, out);
                } else {
                    let content = vec![Kid::Content(key(id))];
                    out.push(self.element(ElementKind::Figure, scope.element_lang(), alt, content));
                }
            }
            BoxKind::Table(table) if role == Role::Table && !scope.figure => {
                self.table(table, scope, out);
            }
            BoxKind::Table(_) => self.transparent(id, scope, out),
            BoxKind::Container => self.container(id, role, alt, scope, out),
        }
    }

    /// The children of `id` as content of the enclosing element.
    fn transparent(&mut self, id: BoxId, scope: Scope<'t>, out: &mut Vec<Kid>) {
        for child in self.children(id) {
            self.walk(child, scope, out);
        }
    }

    /// Text box `id`'s content: in an element of its own or, for a text
    /// without a role in an element that holds text, directly.
    fn text(
        &mut self,
        id: BoxId,
        role: Role,
        alt: Option<String>,
        scope: Scope<'t>,
        out: &mut Vec<Kid>,
    ) {
        let kind = match role {
            _ if scope.figure => None,
            Role::Text if scope.holds_text => None,
            Role::Transparent => None,
            Role::Heading(level) => Some(ElementKind::Heading {
                level,
                title: self.text_of(id),
            }),
            Role::Caption => Some(ElementKind::Caption),
            Role::BlockQuote => Some(ElementKind::BlockQuote),
            Role::Code => Some(ElementKind::Code),
            Role::Label if scope.list_item => Some(ElementKind::Label),
            _ => Some(ElementKind::Paragraph),
        };
        match kind {
            Some(kind) => {
                let content = vec![Kid::Content(key(id))];
                out.push(self.element(kind, scope.element_lang(), alt, content));
            }
            None => self.content(id, alt, scope, out),
        }
    }

    /// Box `id`'s content as a leaf of the enclosing element; in a span
    /// when it has its own language or alt text.
    fn content(&mut self, id: BoxId, alt: Option<String>, scope: Scope<'t>, out: &mut Vec<Kid>) {
        let lang = scope.element_lang();
        if lang.is_none() && alt.is_none() {
            out.push(Kid::Content(key(id)));
        } else {
            let content = vec![Kid::Content(key(id))];
            out.push(self.element(ElementKind::Span, lang, alt, content));
        }
    }

    /// A view: an element for its role, or its children for none.
    fn container(
        &mut self,
        id: BoxId,
        role: Role,
        alt: Option<String>,
        scope: Scope<'t>,
        out: &mut Vec<Kid>,
    ) {
        if scope.figure {
            self.transparent(id, scope, out);
            return;
        }
        let (kind, holds_text) = match role {
            Role::Figure => {
                let figure = self.push(ElementKind::Figure, scope.element_lang(), alt);
                let mut kids = Vec::new();
                let inner = Scope {
                    figure: true,
                    ..scope.inside(true)
                };
                self.transparent(id, inner, &mut kids);
                self.set_kids(figure, kids);
                out.push(Kid::Element(figure));
                return;
            }
            Role::List => {
                let list = self.push(ElementKind::List, scope.element_lang(), alt);
                let mut kids = Vec::new();
                let inner = Scope {
                    list: true,
                    ..scope.inside(false)
                };
                self.transparent(id, inner, &mut kids);
                let kids = self.list_kids(kids);
                self.set_kids(list, kids);
                out.push(Kid::Element(list));
                return;
            }
            Role::ListItem if scope.list => {
                let item = self.push(ElementKind::ListItem, scope.element_lang(), alt);
                let mut kids = Vec::new();
                let inner = Scope {
                    list_item: true,
                    ..scope.inside(false)
                };
                self.transparent(id, inner, &mut kids);
                let kids = self.item_kids(kids);
                self.set_kids(item, kids);
                out.push(Kid::Element(item));
                return;
            }
            Role::Paragraph | Role::Text => (ElementKind::Paragraph, true),
            Role::Heading(level) => (
                ElementKind::Heading {
                    level,
                    title: self.text_of(id),
                },
                true,
            ),
            Role::Caption => (ElementKind::Caption, true),
            Role::Code => (ElementKind::Code, true),
            Role::Label if scope.list_item => (ElementKind::Label, true),
            Role::Label => (ElementKind::Paragraph, true),
            Role::BlockQuote => (ElementKind::BlockQuote, false),
            Role::Part => (ElementKind::Part, false),
            Role::Section => (ElementKind::Section, false),
            Role::Article => (ElementKind::Article, false),
            Role::Division | Role::ListItem => (ElementKind::Division, false),
            Role::Transparent
            | Role::Artifact
            | Role::Table
            | Role::HeaderCell
            | Role::DataCell => {
                self.transparent(id, scope, out);
                return;
            }
        };
        let element = self.push(kind, scope.element_lang(), alt);
        let mut kids = Vec::new();
        self.transparent(id, scope.inside(holds_text), &mut kids);
        self.set_kids(element, kids);
        out.push(Kid::Element(element));
    }

    /// A list's children as list items: anything else becomes the body of
    /// an item of its own.
    fn list_kids(&mut self, kids: Vec<Kid>) -> Vec<Kid> {
        kids.into_iter()
            .map(|kid| match kid {
                Kid::Element(element)
                    if self.elements.get(element).is_some_and(|element| {
                        matches!(
                            element.kind,
                            ElementKind::ListItem | ElementKind::List | ElementKind::Caption
                        )
                    }) =>
                {
                    kid
                }
                other => {
                    let body = self.element(ElementKind::ListBody, None, None, vec![other]);
                    self.element(ElementKind::ListItem, None, None, vec![body])
                }
            })
            .collect()
    }

    /// A list item's children: labels stay, the rest goes into bodies.
    fn item_kids(&mut self, kids: Vec<Kid>) -> Vec<Kid> {
        let mut result = Vec::new();
        let mut body = Vec::new();
        for kid in kids {
            let is_label = matches!(kid, Kid::Element(element)
                if self.elements.get(element).is_some_and(|element| element.kind == ElementKind::Label));
            if is_label {
                if !body.is_empty() {
                    let kids = std::mem::take(&mut body);
                    result.push(self.element(ElementKind::ListBody, None, None, kids));
                }
                result.push(kid);
            } else {
                body.push(kid);
            }
        }
        if !body.is_empty() {
            result.push(self.element(ElementKind::ListBody, None, None, body));
        }
        result
    }

    /// A table: header, body and footer rows in their groups, every row
    /// with one cell per column (cells spanning rows or columns count for
    /// each; missing cells become empty data cells, so the rows stay
    /// regular).
    fn table(&mut self, table: &TableBox, scope: Scope<'t>, out: &mut Vec<Kid>) {
        let element = self.push(ElementKind::Table, scope.element_lang(), None);
        let inner = scope.inside(false);
        let columns = table.columns.len();
        // Per column: the row index up to which a row span covers it.
        let mut covered = vec![0_usize; columns];
        let mut groups: Vec<Kid> = Vec::new();
        let mut group: Option<(Section, Vec<Kid>)> = None;
        for (index, row) in table.rows.iter().enumerate() {
            if group
                .as_ref()
                .is_some_and(|(section, _)| *section != row.section)
                && let Some((section, kids)) = group.take()
            {
                groups.push(self.element(section_kind(section), None, None, kids));
            }
            let mut cells = table.row_cells(row).iter().peekable();
            let mut kids = Vec::with_capacity(columns);
            let mut col = 0;
            while col < columns {
                if let Some(cell) = cells.next_if(|cell| cell.place.col <= col) {
                    let span = cell.place.col_span.max(1);
                    let until = index + cell.place.row_span.max(1);
                    for slot in covered.iter_mut().skip(col).take(span) {
                        *slot = until;
                    }
                    kids.push(self.cell(cell.id, row.section, &cell.place, inner));
                    col += span;
                } else if covered.get(col).is_some_and(|&until| until > index) {
                    col += 1;
                } else {
                    kids.push(self.element(
                        ElementKind::DataCell {
                            row_span: 1,
                            col_span: 1,
                        },
                        None,
                        None,
                        Vec::new(),
                    ));
                    col += 1;
                }
            }
            let tr = self.element(ElementKind::TableRow, None, None, kids);
            match &mut group {
                Some((_, kids)) => kids.push(tr),
                None => group = Some((row.section, vec![tr])),
            }
        }
        if let Some((section, kids)) = group {
            groups.push(self.element(section_kind(section), None, None, kids));
        }
        self.set_kids(element, groups);
        out.push(Kid::Element(element));
    }

    /// A table cell's element with its content.
    fn cell(&mut self, id: BoxId, section: Section, place: &CellPlace, scope: Scope<'t>) -> Kid {
        let node = self.tree.node(id);
        let tag = node.tag.as_deref();
        let role = match tag.map(|tag| tag.role) {
            Some(Role::HeaderCell) => Role::HeaderCell,
            Some(Role::DataCell) => Role::DataCell,
            _ if section == Section::Header => Role::HeaderCell,
            _ => Role::DataCell,
        };
        let row_span = u32::try_from(place.row_span.max(1)).unwrap_or(1);
        let col_span = u32::try_from(place.col_span.max(1)).unwrap_or(1);
        let kind = if role == Role::HeaderCell {
            let scope = tag.and_then(|tag| tag.scope).unwrap_or(match section {
                Section::Header => HeaderScope::Col,
                Section::Body | Section::Footer => HeaderScope::Row,
            });
            ElementKind::HeaderCell {
                scope,
                row_span,
                col_span,
            }
        } else {
            ElementKind::DataCell { row_span, col_span }
        };
        let scope = Scope {
            lang: tag.and_then(|tag| tag.lang.as_deref()).or(scope.lang),
            ..scope
        };
        let cell = self.push(kind, scope.element_lang(), None);
        let mut kids = Vec::new();
        if !node.is_hidden() {
            self.transparent(id, scope.inside(true), &mut kids);
        }
        self.set_kids(cell, kids);
        Kid::Element(cell)
    }

    /// Marks the subtree of `id` as artifacts; its links get elements of
    /// their own with only their annotations.
    fn artifact_subtree(&mut self, id: BoxId, out: &mut Vec<Kid>) {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            if let Some(flag) = self.artifact.get_mut(current.index()) {
                *flag = true;
            }
            let node = self.tree.node(current);
            if let Some(target) = node.nav.as_ref().and_then(|nav| nav.link.as_ref()) {
                let alt = self.link_alt(current, target);
                self.links.insert(current, alt.clone());
                let annotations = vec![Kid::Annotations(key(current))];
                out.push(self.element(ElementKind::Link, None, Some(alt), annotations));
            }
            // Reversed, so the stack visits children in document order.
            let mut children = self.children(current);
            children.reverse();
            stack.extend(children);
        }
    }

    /// What a link says: its text, else the alt text of its images, else
    /// its target.
    fn link_alt(&self, id: BoxId, target: &LinkTarget) -> String {
        let text = self.text_of(id);
        if !text.is_empty() {
            return text;
        }
        let mut alts = Vec::new();
        self.collect(id, &mut |node| {
            if matches!(node.kind, BoxKind::Image(_))
                && let Some(alt) = node.tag.as_deref().and_then(|tag| tag.alt.as_deref())
                && !alt.trim().is_empty()
            {
                alts.push(alt.trim().to_owned());
            }
        });
        if !alts.is_empty() {
            return alts.join(" ");
        }
        match target {
            LinkTarget::Uri(uri) => uri.clone(),
            LinkTarget::Anchor(anchor) => format!("#{anchor}"),
        }
    }

    /// The text of box `id` and its descendants, white space collapsed.
    fn text_of(&self, id: BoxId) -> String {
        let mut parts: Vec<String> = Vec::new();
        self.collect(id, &mut |node| {
            if let BoxKind::Text(leaf) = &node.kind {
                parts.push(leaf.shaped().paragraph.text.clone());
            }
        });
        parts
            .iter()
            .flat_map(|part| part.split_whitespace())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Calls `visit` for box `id` and its visible descendants in document
    /// order.
    fn collect(&self, id: BoxId, visit: &mut impl FnMut(&BoxNode)) {
        let node = self.tree.node(id);
        if node.is_hidden() {
            return;
        }
        visit(node);
        for child in self.children(id) {
            self.collect(child, visit);
        }
    }
}

fn section_kind(section: Section) -> ElementKind {
    match section {
        Section::Header => ElementKind::TableHead,
        Section::Body => ElementKind::TableBody,
        Section::Footer => ElementKind::TableFoot,
    }
}
