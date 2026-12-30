//! The structure tree of a tagged document, built from the final layout.
//!
//! Elements follow document order (box ids are pre-order), not paint order:
//! flex and grid `order`, absolute positioning and the visual order of table
//! sections do not change the reading order, except that a table's header
//! rows come before its body and its footer rows after it. Elements point at
//! their content by [`ContentKey`]: each leaf and link keeps its key as a
//! paragraph wraps and splits across pages. Decorative subtrees, headers,
//! footers, repeated table rows, running totals and box decoration are
//! artifacts; the painter marks them with the flags computed here.

mod list;
mod table;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::pdf::tagging::ListNumbering;

use super::fields::ResolvedText;
use super::inline::{InlineContent, InlineTagKind};
use super::text::TextLeaf;
use super::tree::{BoxId, BoxKind, BoxNode, BoxTree};
use crate::display::{ContentKey, Element, ElementKind, FigureBounds, Kid, LinkTarget, Structure};
use crate::forms::FieldBox;
use crate::ir::{CellNode, HeaderScope, Node};
use crate::tagging::{Role, StandardRole, cell_role, node_role};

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
    /// Figure element by the box contributing text or image content.
    figures: HashMap<BoxId, usize>,
    structure: Structure,
}

impl Tagging {
    pub(super) fn is_artifact(&self, id: BoxId) -> bool {
        self.artifact.get(id.index()).copied().unwrap_or(false)
    }

    pub(super) fn link_alt(&self, id: BoxId) -> Option<&str> {
        self.links.get(&id).map(String::as_str)
    }

    pub(super) fn figure(&self, id: BoxId) -> Option<usize> {
        self.figures.get(&id).copied()
    }

    pub(super) fn into_structure(
        mut self,
        bounds: HashMap<usize, Option<FigureBounds>>,
        region_kids: BTreeMap<ContentKey, (ElementKind, Option<String>)>,
    ) -> Structure {
        for (index, bounds) in bounds {
            if let ElementKind::Figure(figure) = &mut self.structure.elements[index].kind {
                *figure = bounds;
            }
        }
        // Repeated region links use their first painted label, in box order.
        let mut region_kids: Vec<_> = region_kids.into_iter().collect();
        region_kids.sort_unstable_by_key(|(key, _)| match *key {
            ContentKey::Box(index) | ContentKey::Marker(index) => (index, None),
            ContentKey::Inline { paragraph, index } => (paragraph, Some(index)),
            ContentKey::Note(index) => (u32::MAX, Some(index)),
        });
        for (key, (kind, alt)) in region_kids {
            self.structure
                .roots
                .push(Kid::Element(self.structure.elements.len()));
            self.structure.elements.push(Element {
                kind,
                lang: None,
                alt,
                kids: vec![Kid::Annotations(key)],
            });
        }
        self.structure
    }
}

/// The content key of box `id`.
pub(super) fn key(id: BoxId) -> ContentKey {
    ContentKey::Box(u32::try_from(id.index()).unwrap_or(u32::MAX))
}

/// The content key of the marker of list item `id`.
pub(super) fn marker_key(id: BoxId) -> ContentKey {
    ContentKey::Marker(u32::try_from(id.index()).unwrap_or(u32::MAX))
}

/// A paragraph's stable key for an inline text leaf or link owner.
pub(super) fn inline_key(id: BoxId, index: u32) -> ContentKey {
    ContentKey::Inline {
        paragraph: u32::try_from(id.index()).unwrap_or(u32::MAX),
        index,
    }
}

/// Builds the structure tree with the text and region links of the final pass.
pub(super) fn build(
    tree: &BoxTree,
    lang: Option<&str>,
    final_fields: Vec<(BoxId, ResolvedText)>,
) -> Tagging {
    let mut builder = Builder {
        tree,
        final_fields: final_fields.into_iter().collect(),
        elements: Vec::new(),
        artifact: vec![false; tree.nodes.len()],
        links: HashMap::new(),
        figures: HashMap::new(),
        markers: HashMap::new(),
    };
    let scope = Scope {
        holds_text: false,
        graphic: None,
        list: false,
        list_item: false,
        toc: false,
        lang,
        element_lang: lang,
    };
    let mut roots = Vec::new();
    for template in &tree.templates {
        // They are on the first of its pages.
        builder.corner_notes(tree.notes.of_page(template.root), &mut roots);
        for &child in builder.children(template.root).iter() {
            builder.walk(child, scope, &mut roots);
        }
    }
    Tagging {
        artifact: builder.artifact,
        links: builder.links,
        figures: builder.figures,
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
    /// Inside a figure or formula, whose tag owns the content.
    graphic: Option<Graphic>,
    /// Directly inside a list: items are list items.
    list: bool,
    /// Directly inside a list item: labels are labels.
    list_item: bool,
    /// Directly inside a table of contents: linked rows are entries.
    toc: bool,
    /// The language in effect, from the nodes' `lang`.
    lang: Option<&'t str>,
    /// The language of the enclosing element.
    element_lang: Option<&'t str>,
}

#[derive(Debug, Clone, Copy)]
enum Graphic {
    Figure(usize),
    Formula,
}

impl<'t> Scope<'t> {
    /// The scope inside a new element that has the language in effect.
    fn inside(self, holds_text: bool) -> Self {
        Self {
            holds_text,
            list: false,
            list_item: false,
            toc: false,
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
    final_fields: HashMap<BoxId, ResolvedText>,
    elements: Vec<Element>,
    artifact: Vec<bool>,
    links: HashMap<BoxId, String>,
    figures: HashMap<BoxId, usize>,
    /// How the labels that are list markers number their items; `None` for
    /// numbers that are decimal only because the system cannot write them.
    markers: HashMap<usize, Option<ListNumbering>>,
}

impl<'t> Builder<'t> {
    /// The children of `id` in document order (layout order sorts flex
    /// and grid items by `order`).
    fn children(&self, id: BoxId) -> Cow<'t, [BoxId]> {
        children(self.tree, id)
    }

    /// The role of a box: its node's, or its kind's default.
    fn role_of(node: &BoxNode) -> Role {
        match (node.tag(), &node.kind) {
            (Some(tag), _) => tag.role,
            (None, BoxKind::Text(_)) => Role::Text,
            (None, BoxKind::Image(_)) => Role::Figure,
            (None, BoxKind::Table(_)) => Role::Table,
            (None, BoxKind::Container | BoxKind::Field(_)) => Role::Transparent,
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
        if !tree.shows_anything(id) {
            return;
        }
        let tag = node.tag();
        let role = Self::role_of(node);
        if role == Role::Artifact {
            self.artifact_subtree(id, out);
            return;
        }
        let scope = Scope {
            lang: tag.and_then(|tag| tag.lang.as_deref()).or(scope.lang),
            ..scope
        };
        if let Some(field) = node.field() {
            // The label says what the content of a button shows.
            for &child in self.children(id).iter() {
                self.artifact_subtree(child, out);
            }
            if !self.tree.list_marks.is_empty() {
                self.loose_marker(id, role, scope, out);
            }
            if role == Role::ListItem && scope.list {
                let form = self.form_field(id, field, None);
                let alt = tag.and_then(|tag| tag.alt.clone());
                out.push(self.item(id, scope.element_lang(), alt, vec![form]));
            } else {
                out.push(self.form_field(id, field, scope.element_lang()));
            }
            return;
        }
        // An item is around its link, with its marker next to it.
        let is_item = role == Role::ListItem
            && scope.list
            && (matches!(node.kind, BoxKind::Text(_)) || self.tree.list_mark(id).is_some());
        // What is visible in an invisible link does not make it one.
        if let Some(target) = node.link() {
            let alt = link_alt(self.tree, id, target, Some(&self.final_fields));
            self.links.insert(id, alt.clone());
            let mut kids = Vec::new();
            let outer = match role {
                Role::Standard(role @ (StandardRole::Reference | StandardRole::TocItem)) => {
                    Some(role)
                }
                Role::Transparent if scope.toc => Some(StandardRole::TocItem),
                _ => None,
            };
            let content_role = if outer.is_some() || is_item {
                Role::Transparent
            } else {
                role
            };
            self.node(id, node, content_role, scope.inside(true), &mut kids);
            kids.push(Kid::Annotations(key(id)));
            let lang = if outer.is_none() && !is_item {
                scope.element_lang()
            } else {
                None
            };
            let link = self.element(ElementKind::Link, lang, Some(alt), kids);
            if is_item {
                let alt = tag.and_then(|tag| tag.alt.clone());
                let item = self.item(id, scope.element_lang(), alt, vec![link]);
                out.push(item);
            } else if let Some(outer) = outer {
                let alt = tag.and_then(|tag| tag.alt.clone());
                out.push(self.element(
                    ElementKind::Standard(outer),
                    scope.element_lang(),
                    alt,
                    vec![link],
                ));
            } else {
                out.push(link);
            }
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
        let alt = node.tag().and_then(|tag| tag.alt.clone());
        if !self.tree.list_marks.is_empty() {
            self.loose_marker(id, role, scope, out);
        }
        match &node.kind {
            BoxKind::Text(leaf_index) => {
                let leaf = self.tree.text_at(*leaf_index);
                self.text(id, leaf, role, alt, scope, out)
            }
            BoxKind::Image(_) => {
                if scope.graphic.is_some() {
                    self.content(id, None, scope, [Kid::Content(key(id))], out);
                } else {
                    let figure = self.push(ElementKind::Figure(None), scope.element_lang(), alt);
                    self.figures.insert(id, figure);
                    self.set_kids(figure, vec![Kid::Content(key(id))]);
                    out.push(Kid::Element(figure));
                }
            }
            BoxKind::Table(table) if role == Role::Table && scope.graphic.is_none() => {
                self.table(table, scope, out);
            }
            BoxKind::Table(_) => self.transparent(id, scope, out),
            BoxKind::Container => self.container(id, role, alt, scope, out),
            // An invisible one.
            BoxKind::Field(_) => {}
        }
    }

    /// The marker of an item that is no list item in the structure: it is in
    /// a graphic, or in another element inside of the list.
    fn loose_marker(&mut self, id: BoxId, role: Role, scope: Scope<'t>, out: &mut Vec<Kid>) {
        let is_in_item = scope.list && scope.graphic.is_none();
        let Some(mark) = self
            .tree
            .list_mark(id)
            .filter(|_| role == Role::ListItem && !is_in_item && self.tree.node(id).visible)
        else {
            return;
        };
        let content = Kid::Content(marker_key(mark.item));
        match scope.graphic {
            Some(graphic) => {
                if let Graphic::Figure(figure) = graphic {
                    self.figures.insert(mark.item, figure);
                }
                out.push(content);
            }
            None if scope.holds_text => out.push(content),
            None => out.push(self.element(ElementKind::Paragraph, None, None, vec![content])),
        }
    }

    /// The element of a form field, which holds only its widget.
    fn form_field(&mut self, id: BoxId, field: &FieldBox, lang: Option<String>) -> Kid {
        let label = field.field.label().to_owned();
        let widgets = vec![Kid::Annotations(key(id))];
        self.element(ElementKind::Form, lang, Some(label), widgets)
    }

    /// The children of `id` as content of the enclosing element.
    fn transparent(&mut self, id: BoxId, scope: Scope<'t>, out: &mut Vec<Kid>) {
        for &child in self.children(id).iter() {
            self.walk(child, scope, out);
        }
        let notes = self.tree.notes.of(id);
        if scope.toc && !notes.is_empty() {
            // Only entries can be in a table of contents.
            let mut kids = Vec::new();
            self.corner_notes(notes, &mut kids);
            let entry = ElementKind::Standard(StandardRole::TocItem);
            out.push(self.element(entry, None, None, kids));
        } else {
            self.corner_notes(notes, out);
        }
    }

    /// The elements of the `notes` in the corner of a box or page.
    fn corner_notes(&mut self, notes: Range<u32>, out: &mut Vec<Kid>) {
        if self.tree.notes.is_empty() {
            return;
        }
        for index in notes {
            out.push(self.note(index));
        }
    }

    fn note(&mut self, index: u32) -> Kid {
        let annotations = vec![Kid::Annotations(ContentKey::Note(index))];
        self.element(ElementKind::Note, None, None, annotations)
    }

    /// Text box `id`'s content: in an element of its own or, for a text
    /// without a role in an element that holds text, directly.
    fn text(
        &mut self,
        id: BoxId,
        leaf: &TextLeaf,
        role: Role,
        alt: Option<String>,
        scope: Scope<'t>,
        out: &mut Vec<Kid>,
    ) {
        let is_item = role == Role::ListItem && scope.list && scope.graphic.is_none();
        let kind = match role {
            _ if scope.graphic.is_some() => None,
            Role::Text if scope.holds_text => None,
            Role::Transparent => None,
            Role::Heading(level) => Some(ElementKind::Heading {
                level,
                title: text_of(self.tree, id, Some(&self.final_fields)),
            }),
            Role::Caption => Some(ElementKind::Caption),
            Role::BlockQuote => Some(ElementKind::BlockQuote),
            Role::Code => Some(ElementKind::Code),
            Role::Standard(role) => Some(ElementKind::Standard(role)),
            Role::Label if scope.list_item => Some(self.label(id)),
            _ => Some(ElementKind::Paragraph),
        };
        // The notes of each span in their order, those outside of spans first.
        let mut notes: Vec<(Option<u32>, u32)> = Vec::new();
        if let Some(inline) = leaf.inline.as_deref() {
            notes.extend(inline.notes.iter().map(|note| (note.tag, note.index)));
            notes.sort_by_key(|&(tag, _)| tag);
        }
        let content = (!leaf.inline_tags().is_empty() || !notes.is_empty()).then(|| {
            let mut next = 0;
            self.inline_siblings(id, leaf, &notes, &mut next, None, scope.lang)
        });
        match (kind, content) {
            (Some(_), content) if is_item => {
                let content = content.unwrap_or_else(|| vec![Kid::Content(key(id))]);
                let item = self.item(id, scope.element_lang(), alt, content);
                out.push(item);
            }
            (Some(kind), content) => {
                let content = content.unwrap_or_else(|| vec![Kid::Content(key(id))]);
                out.push(self.element(kind, scope.element_lang(), alt, content));
            }
            (None, None) => {
                self.content(id, alt, scope, [Kid::Content(key(id))], out);
            }
            (None, Some(content)) => {
                self.content(id, alt, scope, content, out);
            }
        }
    }

    /// Reads the inline tag nodes in source preorder, with the `notes` of
    /// each span, which are in the order of their spans. The layout assigns
    /// the same indices to all marked fragments of a leaf or link.
    fn inline_siblings(
        &mut self,
        id: BoxId,
        leaf: &TextLeaf,
        notes: &[(Option<u32>, u32)],
        next: &mut usize,
        parent: Option<u32>,
        inherited_lang: Option<&str>,
    ) -> Vec<Kid> {
        let mut out = Vec::new();
        let tags = leaf.inline_tags();
        while let Some(tag) = tags.get(*next).filter(|tag| tag.parent == parent) {
            let Ok(index) = u32::try_from(*next) else {
                break;
            };
            *next += 1;
            let key = inline_key(id, index);
            let kind = match tag.kind {
                InlineTagKind::Text => {
                    out.push(Kid::Content(key));
                    continue;
                }
                InlineTagKind::Span => ElementKind::Standard(StandardRole::Span),
                InlineTagKind::Strong => ElementKind::Standard(StandardRole::Strong),
                InlineTagKind::Em => ElementKind::Standard(StandardRole::Em),
                InlineTagKind::Code => ElementKind::Code,
                InlineTagKind::Link => ElementKind::Link,
            };
            let lang = tag.lang.as_deref().or(inherited_lang);
            let mut kids = self.inline_siblings(id, leaf, notes, next, Some(index), lang);
            let alt = if matches!(kind, ElementKind::Link) {
                kids.push(Kid::Annotations(key));
                leaf.inline_link_alt(index)
            } else {
                None
            };
            let lang = lang.filter(|lang| Some(*lang) != inherited_lang);
            out.push(self.element(kind, lang.map(str::to_owned), alt, kids));
        }
        // After the text they are about, so they do not split it.
        let first = notes.partition_point(|&(tag, _)| tag < parent);
        let own = notes[first..].iter().take_while(|&&(tag, _)| tag == parent);
        out.extend(own.map(|&(_, index)| self.note(index)));
        out
    }

    /// Box `id`'s content in the enclosing element, wrapped in a span
    /// when the box has its own language or alt text.
    fn content(
        &mut self,
        id: BoxId,
        alt: Option<String>,
        scope: Scope<'t>,
        kids: impl IntoIterator<Item = Kid>,
        out: &mut Vec<Kid>,
    ) {
        if let Some(Graphic::Figure(figure)) = scope.graphic {
            self.figures.insert(id, figure);
        }
        let lang = scope.element_lang();
        if lang.is_none() && alt.is_none() {
            out.extend(kids);
        } else {
            out.push(self.element(
                ElementKind::Standard(StandardRole::Span),
                lang,
                alt,
                kids.into_iter().collect(),
            ));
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
        if scope.graphic.is_some() {
            self.transparent(id, scope, out);
            return;
        }
        let (kind, holds_text) = match role {
            Role::Figure => {
                let figure = self.push(ElementKind::Figure(None), scope.element_lang(), alt);
                let mut kids = Vec::new();
                let inner = Scope {
                    graphic: Some(Graphic::Figure(figure)),
                    ..scope.inside(true)
                };
                self.transparent(id, inner, &mut kids);
                self.set_kids(figure, kids);
                out.push(Kid::Element(figure));
                return;
            }
            Role::List => {
                let list = self.push(
                    ElementKind::List(ListNumbering::None),
                    scope.element_lang(),
                    alt,
                );
                let mut kids = Vec::new();
                let inner = Scope {
                    list: true,
                    ..scope.inside(false)
                };
                self.transparent(id, inner, &mut kids);
                let kids = self.list_kids(kids);
                let numbering = self.numbering(&kids);
                self.elements[list].kind = ElementKind::List(numbering);
                self.set_kids(list, kids);
                out.push(Kid::Element(list));
                return;
            }
            Role::ListItem if scope.list => {
                let item = self.push(ElementKind::ListItem, scope.element_lang(), alt);
                let mut kids = Vec::from_iter(self.marker(id));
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
                    title: text_of(self.tree, id, Some(&self.final_fields)),
                },
                true,
            ),
            Role::Caption => (ElementKind::Caption, true),
            Role::Code => (ElementKind::Code, true),
            Role::Standard(standard) => (
                ElementKind::Standard(standard),
                !matches!(standard, StandardRole::Note | StandardRole::Toc),
            ),
            Role::Label if scope.list_item => (self.label(id), true),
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
        let inner = Scope {
            graphic: (role == Role::Standard(StandardRole::Formula)).then_some(Graphic::Formula),
            toc: role == Role::Standard(StandardRole::Toc),
            ..scope.inside(holds_text)
        };
        self.transparent(id, inner, &mut kids);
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
                            ElementKind::ListItem | ElementKind::List(_) | ElementKind::Caption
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

    /// Item `id` of a list with its marker and the body `kids`.
    fn item(
        &mut self,
        id: BoxId,
        lang: Option<String>,
        alt: Option<String>,
        body: Vec<Kid>,
    ) -> Kid {
        let item = self.push(ElementKind::ListItem, lang, alt);
        let mut kids = Vec::from_iter(self.marker(id));
        kids.extend(body);
        let kids = self.item_kids(kids);
        self.set_kids(item, kids);
        Kid::Element(item)
    }

    /// A list item's children: labels stay, the rest goes into bodies.
    fn item_kids(&mut self, kids: Vec<Kid>) -> Vec<Kid> {
        let mut result = Vec::new();
        let mut body = Vec::new();
        for kid in kids {
            let is_label = matches!(kid, Kid::Element(element)
                if self.elements.get(element).is_some_and(|element| matches!(element.kind, ElementKind::Label { .. })));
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

    fn label(&self, id: BoxId) -> ElementKind {
        ElementKind::Label {
            text: text_of(self.tree, id, Some(&self.final_fields)),
            is_drawn: false,
        }
    }

    /// Marks the subtree of `id` as artifacts; its links get elements of
    /// their own with only their annotations.
    fn artifact_subtree(&mut self, id: BoxId, out: &mut Vec<Kid>) {
        let mut stack = vec![id];
        while let Some(current) = stack.pop() {
            let node = self.tree.node(current);
            if !self.tree.shows_anything(current) {
                continue;
            }
            if let Some(flag) = self.artifact.get_mut(current.index()) {
                *flag = true;
            }
            if let Some(field) = node.field() {
                out.push(self.form_field(current, field, None));
            }
            if let Some(target) = node.link() {
                let alt = link_alt(self.tree, current, target, Some(&self.final_fields));
                self.links.insert(current, alt.clone());
                let annotations = vec![Kid::Annotations(key(current))];
                out.push(self.element(ElementKind::Link, None, Some(alt), annotations));
            }
            self.corner_notes(self.tree.notes.of(current), out);
            if let Some(leaf) = self.tree.text(current) {
                for note in leaf.inline.iter().flat_map(|inline| &inline.notes) {
                    out.push(self.note(note.index));
                }
                for (index, tag) in leaf.inline_tags().iter().enumerate() {
                    if matches!(tag.kind, InlineTagKind::Link)
                        && let Ok(index) = u32::try_from(index)
                    {
                        let annotations = vec![Kid::Annotations(inline_key(current, index))];
                        let alt = leaf.inline_link_alt(index);
                        out.push(self.element(ElementKind::Link, None, alt, annotations));
                    }
                }
            }
            // Reversed, so the stack visits children in document order.
            stack.extend(self.children(current).iter().rev());
        }
    }
}
/// What a link says: its text, else the alt text of its images, else its
/// target. Region text has already been filled when the painter calls this.
pub(super) fn link_alt(
    tree: &BoxTree,
    id: BoxId,
    target: &LinkTarget,
    fields: Option<&HashMap<BoxId, ResolvedText>>,
) -> String {
    let text = text_of(tree, id, fields);
    if !text.is_empty() {
        return text;
    }
    let mut alts = Vec::new();
    collect(tree, id, &mut |_, node| {
        if node.visible
            && matches!(node.kind, BoxKind::Image(_))
            && let Some(alt) = node.tag().and_then(|tag| tag.alt.as_deref())
            && !alt.trim().is_empty()
        {
            alts.push(alt.trim());
        }
    });
    if !alts.is_empty() {
        return alts.join(" ");
    }
    match target {
        LinkTarget::Uri(uri) => uri.to_string(),
        LinkTarget::Anchor(anchor) => format!("#{anchor}"),
    }
}

/// The visible text of box `id` and its descendants, with white space
/// collapsed.
fn text_of(tree: &BoxTree, id: BoxId, fields: Option<&HashMap<BoxId, ResolvedText>>) -> String {
    let mut parts = Vec::new();
    collect(tree, id, &mut |id, node| {
        if let BoxKind::Text(leaf_index) = node.kind {
            let leaf = tree.text_at(leaf_index);
            let field = fields.and_then(|fields| fields.get(&id));
            let paragraph = &leaf.shaped().paragraph;
            let is_partly_visible =
                |inline: &&InlineContent| inline.styles.iter().any(|style| !style.visible);
            if let Some(inline) = leaf.inline.as_deref().filter(is_partly_visible) {
                let ends = field.and_then(|field| Some((field, field.ends.as_deref()?)));
                let text = match ends {
                    Some((field, ends)) => inline.visible_source(&field.text, ends),
                    None => inline.visible_text(paragraph),
                };
                parts.extend(
                    text.split_whitespace()
                        .map(|word| Cow::Owned(word.to_owned())),
                );
            } else if node.visible {
                let text = field.map_or(&paragraph.text, |field| &field.text);
                parts.extend(text.split_whitespace().map(Cow::Borrowed));
            }
        }
    });
    parts.join(" ")
}

/// Visits the boxes in document order that are not hidden.
fn collect<'t>(tree: &'t BoxTree, id: BoxId, visit: &mut impl FnMut(BoxId, &'t BoxNode)) {
    let node = tree.node(id);
    if node.is_hidden() {
        return;
    }
    visit(id, node);
    for &child in children(tree, id).iter() {
        collect(tree, child, visit);
    }
}

/// The children of `id` in document order: borrowed when layout order
/// already is document order.
fn children(tree: &BoxTree, id: BoxId) -> Cow<'_, [BoxId]> {
    let children = tree.node(id).children.as_slice();
    if children.is_sorted() {
        Cow::Borrowed(children)
    } else {
        let mut children = children.to_vec();
        children.sort_unstable();
        Cow::Owned(children)
    }
}
