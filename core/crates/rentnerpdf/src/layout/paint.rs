//! Painting: page fragments become display-list items in fragment order, so
//! a box's background and borders come before its content. Link boxes get a
//! clickable area per fragment; anchors and outline entries point at the
//! first fragment of their box.

use std::collections::BTreeMap;
use std::ops::Range;

use super::image::ImageLeaf;
use super::paginate::{Fragment, FragmentKind, Pagination};
use super::text::TextLeaf;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{
    Anchor, Clip, DisplayItem, DisplayList, DisplayPage, Fill, FilledRect, ImageItem, LinkArea,
    OutlineEntry, PdfPageItem, Position,
};
use crate::table::TotalsContent;

/// Paints `pagination`; `texts` are the shaped running sums that
/// [`FragmentKind::Totals`] fragments index.
pub(super) fn paint(tree: &BoxTree, pagination: &Pagination, texts: &[TextLeaf]) -> DisplayList {
    // The first fragment of every box with an anchor or outline entry; box
    // ids follow document order.
    let mut positions = BTreeMap::new();
    let mut pages = Vec::with_capacity(pagination.pages.len());
    for page in &pagination.pages {
        let Some(template) = tree.templates.get(page.template) else {
            continue;
        };
        let mut painter = Painter {
            tree,
            page: pages.len(),
            items: Vec::new(),
            links: Vec::new(),
            positions: &mut positions,
            texts,
            overrides: Vec::new(),
        };
        if let Some(background) = template.background {
            painter.rect(0.0, 0.0, template.width, template.height, background);
        }
        if let Some(letterhead) = &template.letterhead {
            painter.items.push(DisplayItem::PdfPage(PdfPageItem {
                asset: letterhead.asset,
                page: letterhead.page,
                x: 0.0,
                y: 0.0,
                width: letterhead.width,
                height: letterhead.height,
                path: letterhead.path.clone(),
            }));
        }
        for fragment in &page.fragments {
            painter.fragment(fragment);
        }
        let (items, links) = (painter.items, painter.links);
        pages.push(DisplayPage {
            width: template.width,
            height: template.height,
            items,
            links,
        });
    }
    let mut anchors = Vec::new();
    let mut outline = Vec::new();
    for (id, position) in positions {
        let Some(nav) = &tree.node(id).nav else {
            continue;
        };
        if let Some(name) = &nav.id {
            anchors.push(Anchor {
                name: name.clone(),
                position,
            });
        }
        if let Some(mark) = &nav.bookmark {
            outline.push(OutlineEntry {
                title: mark.title.clone(),
                level: mark.level,
                position,
            });
        }
    }
    DisplayList {
        pages,
        anchors,
        outline,
    }
}

struct Painter<'t> {
    tree: &'t BoxTree,
    /// Index of the page in the output.
    page: usize,
    items: Vec<DisplayItem>,
    links: Vec<LinkArea>,
    positions: &'t mut BTreeMap<BoxId, Position>,
    texts: &'t [TextLeaf],
    /// Text boxes painted with another text while painting a running-total
    /// row: the box and the index of its text in `texts`.
    overrides: Vec<(BoxId, usize)>,
}

impl Painter<'_> {
    /// Records what a box fragment at `x`, `y` adds to navigation: the
    /// clickable area of a link and, for the box's first fragment, where
    /// its anchor and outline entry point.
    fn navigate(&mut self, id: BoxId, x: f32, y: f32, height: f32, first: bool) {
        let node = self.tree.node(id);
        let Some(nav) = &node.nav else {
            return;
        };
        let width = node.layout.size.width;
        if let Some(target) = &nav.link
            && width > 0.0
            && height > 0.0
        {
            self.links.push(LinkArea {
                x,
                y,
                width,
                height,
                target: target.clone(),
            });
        }
        if first && (nav.id.is_some() || nav.bookmark.is_some()) {
            self.positions.entry(id).or_insert(Position {
                page: self.page,
                x,
                y,
            });
        }
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, fill: Fill) {
        if width > 0.0 && height > 0.0 {
            self.items.push(DisplayItem::Rect(FilledRect {
                x,
                y,
                width,
                height,
                fill,
            }));
        }
    }

    fn fragment(&mut self, fragment: &Fragment) {
        match &fragment.kind {
            FragmentKind::Box { first, last } => {
                self.navigate(
                    fragment.node,
                    fragment.x,
                    fragment.y,
                    fragment.height,
                    *first,
                );
                self.decoration(
                    fragment.node,
                    fragment.x,
                    fragment.y,
                    fragment.height,
                    *first,
                    *last,
                );
            }
            FragmentKind::Lines { lines, .. } => {
                self.navigate(
                    fragment.node,
                    fragment.x,
                    fragment.y,
                    fragment.height,
                    lines.start == 0,
                );
                let tree = self.tree;
                if let Some(leaf) = tree.node(fragment.node).text() {
                    self.lines(fragment.node, leaf, fragment.x, fragment.y, lines.clone());
                }
            }
            FragmentKind::Atomic { .. } | FragmentKind::Positioned => {
                self.subtree(fragment.node, fragment.x, fragment.y);
            }
            FragmentKind::Totals { texts, .. } => {
                self.totals(fragment.node, fragment.x, fragment.y, texts.clone());
            }
        }
    }

    /// A running-total row: its label and empty cells as built, its sum
    /// cells with the texts shaped for this page.
    fn totals(&mut self, row: BoxId, x: f32, y: f32, texts: Range<usize>) {
        let tree = self.tree;
        let Some((_, generated)) = tree.generated_row(row) else {
            return;
        };
        self.overrides = generated
            .cells
            .iter()
            .filter(|cell| cell.content == TotalsContent::Sum)
            .map(|cell| cell.text)
            .zip(texts)
            .collect();
        self.subtree(row, x, y);
        self.overrides.clear();
    }

    /// Background and borders of a box fragment `height` tall; the top
    /// border belongs to the first fragment, the bottom border to the last.
    fn decoration(&mut self, id: BoxId, x: f32, y: f32, height: f32, first: bool, last: bool) {
        let node = self.tree.node(id);
        let decoration = node.decoration;
        if !decoration.is_visible() {
            return;
        }
        let width = node.layout.size.width;
        let border = node.layout.border;
        if let Some(background) = decoration.background {
            self.rect(x, y, width, height, background);
        }
        let [top, right, bottom, left] = decoration.borders;
        if let (Some(fill), true) = (top, first) {
            self.rect(x, y, width, border.top, fill);
        }
        if let (Some(fill), true) = (bottom, last) {
            self.rect(x, y + height - border.bottom, width, border.bottom, fill);
        }
        if let Some(fill) = left {
            self.rect(x, y, border.left, height, fill);
        }
        if let Some(fill) = right {
            self.rect(x + width - border.right, y, border.right, height, fill);
        }
    }

    /// Lines `range` of `leaf`, the text of box `id`, at `x`; `top` is the
    /// top of the first line.
    fn lines(&mut self, id: BoxId, leaf: &TextLeaf, x: f32, top: f32, range: Range<usize>) {
        let layout = &self.tree.node(id).layout;
        let content_x = x + layout.border.left + layout.padding.left;
        let lines = &leaf.lines.lines;
        let Some(first_top) = lines.get(range.start).map(|line| line.top) else {
            return;
        };
        for line in lines.get(range).unwrap_or(&[]) {
            let baseline = top + (line.top - first_top) + line.baseline;
            self.items.extend(
                leaf.shaped()
                    .glyph_runs(line, content_x, baseline, leaf.fill)
                    .into_iter()
                    .map(DisplayItem::Glyphs),
            );
        }
    }

    /// An image in the content box of the image box at `x`, `y`.
    fn image(&mut self, id: BoxId, leaf: &ImageLeaf, x: f32, y: f32) {
        let layout = &self.tree.node(id).layout;
        let content_x = x + layout.border.left + layout.padding.left;
        let content_y = y + layout.border.top + layout.padding.top;
        let width = layout.size.width
            - layout.border.left
            - layout.border.right
            - layout.padding.left
            - layout.padding.right;
        let height = layout.size.height
            - layout.border.top
            - layout.border.bottom
            - layout.padding.top
            - layout.padding.bottom;
        if !(width > 0.0 && height > 0.0) {
            return;
        }
        let placement = leaf.placement(width, height);
        self.items.push(DisplayItem::Image(ImageItem {
            asset: leaf.asset,
            x: content_x + placement.x,
            y: content_y + placement.y,
            width: placement.width,
            height: placement.height,
            clip: placement.clip.then_some(Clip {
                x: content_x,
                y: content_y,
                width,
                height,
            }),
            path: self.tree.path(id),
        }));
    }

    /// A whole box with its in-flow and positioned descendants; `x` and `y`
    /// are its border-box origin, including its own relative offset.
    fn subtree(&mut self, id: BoxId, x: f32, y: f32) {
        let node = self.tree.node(id);
        if node.is_hidden() {
            return;
        }
        self.navigate(id, x, y, node.layout.size.height, true);
        self.decoration(id, x, y, node.layout.size.height, true, true);
        match &node.kind {
            BoxKind::Text(leaf) => {
                let top = y + node.flow.head;
                let texts = self.texts;
                let leaf = self
                    .overrides
                    .iter()
                    .find(|(text, _)| *text == id)
                    .and_then(|&(_, index)| texts.get(index))
                    .unwrap_or(leaf);
                self.lines(id, leaf, x, top, 0..leaf.lines.lines.len());
            }
            BoxKind::Image(leaf) => self.image(id, leaf, x, y),
            BoxKind::Container => {
                let content_y = y + node.content_offset;
                for &child in &node.children {
                    let child_node = self.tree.node(child);
                    if child_node.is_out_of_flow() {
                        continue;
                    }
                    let (dx, dy) = child_node.flow.offset;
                    let location = child_node.layout.location;
                    self.subtree(child, x + location.x + dx, content_y + location.y + dy);
                }
            }
            BoxKind::Table(table) => {
                // Rows first, then cells, so cells spanning rows stay on top.
                for row in &table.rows {
                    let row_node = self.tree.node(row.id);
                    if row_node.is_hidden() {
                        continue;
                    }
                    let layout = &row_node.layout;
                    self.decoration(
                        row.id,
                        x + layout.location.x,
                        y + layout.location.y,
                        layout.size.height,
                        true,
                        true,
                    );
                }
                for row in &table.rows {
                    let row_node = self.tree.node(row.id);
                    if row_node.is_hidden() {
                        continue;
                    }
                    let row_x = x + row_node.layout.location.x;
                    let row_y = y + row_node.layout.location.y;
                    for cell in table.row_cells(row) {
                        let cell_node = self.tree.node(cell.id);
                        let (dx, dy) = cell_node.flow.offset;
                        let location = cell_node.layout.location;
                        self.subtree(cell.id, row_x + location.x + dx, row_y + location.y + dy);
                    }
                }
            }
        }
        for hoisted in &node.hoisted {
            let child = BoxId::from_node(*hoisted);
            let location = self.tree.node(child).layout.location;
            self.subtree(child, x + location.x, y + location.y);
        }
    }
}
