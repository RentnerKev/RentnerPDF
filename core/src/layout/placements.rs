//! Which boxes the page fragments and regions place. References need only
//! the page, while painting also uses the position of each box.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::display::{Anchor, OutlineEntry, Position};
use crate::geometry::Affine;

use super::paginate::{Fragment, FragmentKind, Pagination};
use super::transform::bounding_box;
use super::tree::{BoxId, BoxKind, BoxTree};

type AnchorPages = HashMap<String, usize>;
type FieldPages = HashMap<BoxId, usize>;

/// Finds the first page of each destination and field by following the
/// same whole subtrees as painting, including hoisted boxes and table cells.
pub(super) fn reference_pages(
    tree: &BoxTree,
    pagination: &Pagination,
) -> (AnchorPages, FieldPages) {
    let mut placed = FirstPages {
        tree,
        anchors: HashMap::new(),
        fields: HashMap::new(),
        subtrees: HashSet::new(),
    };
    for (index, page) in pagination.pages.iter().enumerate() {
        for region in [page.look.header, page.look.footer].into_iter().flatten() {
            if let Some(region) = tree.regions.get(region) {
                placed.subtree_once(region.root, index);
            }
        }
        for fragment in &page.fragments {
            match &fragment.kind {
                FragmentKind::Box { first: true, .. } => placed.node(fragment.node, index),
                FragmentKind::Lines { lines, .. } if lines.start == 0 => {
                    placed.node(fragment.node, index);
                }
                FragmentKind::Atomic { .. } | FragmentKind::Positioned => {
                    placed.subtree_once(fragment.node, index);
                }
                _ => {}
            }
        }
    }
    (placed.anchors, placed.fields)
}

struct FirstPages<'t> {
    tree: &'t BoxTree,
    anchors: AnchorPages,
    fields: FieldPages,
    /// Once is enough for repeated headers, footers and table rows.
    subtrees: HashSet<BoxId>,
}

impl FirstPages<'_> {
    fn node(&mut self, id: BoxId, page: usize) {
        let node = self.tree.node(id);
        if let Some(name) = node.nav().and_then(|nav| nav.id.as_ref()) {
            self.anchors.entry(name.clone()).or_insert(page);
        }
        if self.tree.text(id).is_some_and(|text| text.fields.is_some()) {
            self.fields.entry(id).or_insert(page);
        }
    }

    fn subtree(&mut self, id: BoxId, page: usize) {
        if self.tree.node(id).is_hidden() {
            return;
        }
        self.node(id, page);
        painted_children(self.tree, id, 0.0, 0.0, |child, _, _| {
            self.subtree(child, page);
        });
    }

    fn subtree_once(&mut self, id: BoxId, page: usize) {
        if self.subtrees.insert(id) {
            self.subtree(id, page);
        }
    }
}

/// A named destination or bookmark points at the first drawn fragment,
/// including boxes nested inside atomic rows and positioned subtrees;
/// `around` is the transform of what the box is in.
pub(super) fn subtree_positions(
    tree: &BoxTree,
    id: BoxId,
    at: Position,
    around: Option<Affine>,
    positions: &mut BTreeMap<BoxId, Position>,
) {
    let node = tree.node(id);
    if node.is_hidden() {
        return;
    }
    let size = node.layout.size;
    let inside = tree.transform_inside(around, id, [at.x, at.y, size.width, size.height]);
    record_position(tree, id, at, size.height, inside, positions);
    if let Some(fragments) = tree.whole_columns(id, at.page, at.x, at.y) {
        fragment_positions(tree, at.page, &fragments, inside, positions);
        hoisted_children(tree, id, at.x, at.y, |child, x, y| {
            let page = at.page;
            subtree_positions(tree, child, Position { page, x, y }, inside, positions);
        });
        return;
    }
    painted_children(tree, id, at.x, at.y, |child, x, y| {
        let mut around = inside;
        if tree.has_transforms
            && let Some(row) = tree.row_of_cell(child).filter(|&row| row != id)
        {
            let layout = &tree.node(row).layout;
            let (row_x, row_y) = (at.x + layout.location.x, at.y + layout.location.y);
            let border_box = [row_x, row_y, layout.size.width, layout.size.height];
            around = tree.transform_inside(around, row, border_box);
        }
        let page = at.page;
        subtree_positions(tree, child, Position { page, x, y }, around, positions);
    });
}

/// [`subtree_positions`] for the fragments of a page, or of a box with
/// columns.
fn fragment_positions<'f>(
    tree: &BoxTree,
    page: usize,
    fragments: impl IntoIterator<Item = &'f Fragment>,
    outside: Option<Affine>,
    positions: &mut BTreeMap<BoxId, Position>,
) {
    // The transformed boxes around the next fragment.
    let mut transformed: Vec<(BoxId, Option<Affine>)> = Vec::new();
    for fragment in fragments {
        let (id, height) = (fragment.node, fragment.height);
        let at = Position {
            page,
            x: fragment.x,
            y: fragment.y,
        };
        while transformed
            .last()
            .is_some_and(|(outer, _)| !tree.is_inside(*outer, fragment))
        {
            transformed.pop();
        }
        let around = transformed
            .last()
            .map_or(outside, |(_, transform)| *transform);
        match &fragment.kind {
            FragmentKind::Box { first, .. } => {
                let node = tree.node(id);
                let border_box = [at.x, at.y, node.layout.size.width, height];
                let inside = tree.transform_inside(around, id, border_box);
                if node.style.transform.is_some() {
                    transformed.push((id, inside));
                }
                if *first {
                    record_position(tree, id, at, height, inside, positions);
                }
            }
            FragmentKind::Lines { lines, .. } if lines.start == 0 => {
                record_position(tree, id, at, height, around, positions);
            }
            FragmentKind::Atomic { .. }
            | FragmentKind::Positioned
            | FragmentKind::Totals { .. } => {
                subtree_positions(tree, id, at, around, positions);
            }
            FragmentKind::Lines { .. } | FragmentKind::TableLines(_) => {}
        }
    }
}

/// Records the top left corner of what is drawn of box `id` `height` tall.
fn record_position(
    tree: &BoxTree,
    id: BoxId,
    at: Position,
    height: f32,
    transform: Option<Affine>,
    positions: &mut BTreeMap<BoxId, Position>,
) {
    let node = tree.node(id);
    if node
        .nav()
        .is_some_and(|nav| nav.id.is_some() || nav.bookmark.is_some())
    {
        positions.entry(id).or_insert_with(|| match transform {
            Some(transform) => {
                let border_box = [at.x, at.y, node.layout.size.width, height];
                let [x, y, ..] = bounding_box(transform, border_box);
                Position { x, y, ..at }
            }
            None => at,
        });
    }
}

impl BoxTree {
    /// Whether `fragment` is content of box `outer`: its lines, those of a
    /// table included, or a fragment of a descendant. An absolutely
    /// positioned box is inside the boxes around its containing block, as
    /// CSS clips it.
    pub(super) fn is_inside(&self, outer: BoxId, fragment: &Fragment) -> bool {
        let mut current = match fragment.kind {
            FragmentKind::Lines { .. } | FragmentKind::TableLines(_) => Some(fragment.node),
            FragmentKind::Positioned => self.containing_block(fragment.node),
            FragmentKind::Box { .. }
            | FragmentKind::Atomic { .. }
            | FragmentKind::Totals { .. } => self.node(fragment.node).parent,
        };
        while let Some(id) = current {
            if id == outer {
                return true;
            }
            current = self.node(id).parent;
        }
        false
    }

    /// The box absolutely positioned box `id` is hoisted to: the closest one
    /// around it that such boxes are hoisted to at all, since a box always
    /// takes over every one inside it. Its style does not tell: table rows
    /// can be `relative` and never take any.
    pub(super) fn containing_block(&self, id: BoxId) -> Option<BoxId> {
        let mut current = self.node(id).parent;
        while let Some(ancestor) = current {
            let node = self.node(ancestor);
            if !node.hoisted().is_empty() {
                debug_assert!(node.hoisted().contains(&id));
                return Some(ancestor);
            }
            current = node.parent;
        }
        None
    }
}

pub(super) fn navigation(
    tree: &BoxTree,
    pagination: &Pagination,
    mut positions: BTreeMap<BoxId, Position>,
    cancel: &crate::CancelToken,
) -> Result<(Vec<Anchor>, Vec<OutlineEntry>), crate::Error> {
    if !tree.nodes.iter().any(|node| {
        node.nav()
            .is_some_and(|nav| nav.id.is_some() || nav.bookmark.is_some())
    }) {
        return Ok(Default::default());
    }
    let mut placed = HashSet::new();
    for (page_index, page) in pagination.pages.iter().enumerate() {
        cancel.check()?;
        let fragments = page.fragments.iter().filter(|fragment| {
            // Once is enough for repeated table rows.
            matches!(
                fragment.kind,
                FragmentKind::Box { .. } | FragmentKind::Lines { .. }
            ) || placed.insert(fragment.node)
        });
        fragment_positions(tree, page_index, fragments, None, &mut positions);
    }
    let mut anchors = Vec::new();
    let mut outline = Vec::new();
    for (id, position) in positions {
        if let Some(nav) = tree.node(id).nav() {
            if let Some(name) = &nav.id {
                anchors.push(Anchor {
                    name: name.clone(),
                    position,
                });
            }
            if let Some(mark) = &nav.bookmark
                && tree.shows_anything(id)
            {
                outline.push(OutlineEntry {
                    title: mark.title.clone(),
                    level: mark.level,
                    position,
                });
            }
        }
    }
    Ok((anchors, outline))
}

/// Visits the roots and origins of the subtrees painted inside a whole
/// box. Hoisted boxes are visited at their containing block. The content of
/// a box with columns comes in its order, but with the origins it has in a
/// single column; see [`BoxTree::whole_columns`].
pub(super) fn painted_children(
    tree: &BoxTree,
    id: BoxId,
    x: f32,
    y: f32,
    mut visit: impl FnMut(BoxId, f32, f32),
) {
    let node = tree.node(id);
    match &node.kind {
        BoxKind::Container => {
            let content_y = y + node.content_offset;
            for &child in &node.children {
                let child_node = tree.node(child);
                if child_node.is_out_of_flow() {
                    continue;
                }
                let (dx, dy) = child_node.flow.offset;
                let location = child_node.layout.location;
                visit(child, x + location.x + dx, content_y + location.y + dy);
            }
        }
        BoxKind::Table(table) => {
            for row in &table.rows {
                let row_node = tree.node(row.id);
                if row_node.is_hidden() {
                    continue;
                }
                let row_x = x + row_node.layout.location.x;
                let row_y = y + row_node.layout.location.y;
                for cell in table.row_cells(row) {
                    let cell_node = tree.node(cell.id);
                    let (dx, dy) = cell_node.flow.offset;
                    let location = cell_node.layout.location;
                    visit(cell.id, row_x + location.x + dx, row_y + location.y + dy);
                }
            }
        }
        BoxKind::Text(_) | BoxKind::Image(_) | BoxKind::Field(_) => {}
    }
    hoisted_children(tree, id, x, y, visit);
}

/// Visits the hoisted boxes of a box with their origins.
pub(super) fn hoisted_children(
    tree: &BoxTree,
    id: BoxId,
    x: f32,
    y: f32,
    mut visit: impl FnMut(BoxId, f32, f32),
) {
    for &child in tree.node(id).hoisted() {
        let location = tree.node(child).layout.location;
        visit(child, x + location.x, y + location.y);
    }
}
