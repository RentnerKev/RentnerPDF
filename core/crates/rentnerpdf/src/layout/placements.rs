//! Which boxes the page fragments and regions place. References need only
//! the page, while painting also uses the position of each box.

use std::collections::{HashMap, HashSet};

use super::paginate::{FragmentKind, Pagination};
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
        if let Some(name) = node.nav.as_ref().and_then(|nav| nav.id.as_ref()) {
            self.anchors.entry(name.clone()).or_insert(page);
        }
        if node.text().is_some_and(|text| text.fields.is_some()) {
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

/// Visits the roots and origins of the subtrees painted inside a whole
/// box. Hoisted boxes are visited at their containing block.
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
        BoxKind::Text(_) | BoxKind::Image(_) => {}
    }
    for &hoisted in &node.hoisted {
        let child = BoxId::from_node(hoisted);
        let location = tree.node(child).layout.location;
        visit(child, x + location.x, y + location.y);
    }
}
