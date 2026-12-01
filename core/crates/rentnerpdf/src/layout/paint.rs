//! Painting: page fragments become display-list items in fragment order, so
//! a box's background and borders come before its content.

use std::ops::Range;

use super::image::ImageLeaf;
use super::paginate::{Fragment, FragmentKind, Pagination};
use super::text::TextLeaf;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{Clip, DisplayItem, DisplayList, DisplayPage, Fill, FilledRect, ImageItem};
use crate::table::TotalsContent;

/// Paints `pagination`; `texts` are the shaped running sums that
/// [`FragmentKind::Totals`] fragments index.
pub(super) fn paint(tree: &BoxTree, pagination: &Pagination, texts: &[TextLeaf]) -> DisplayList {
    let pages = pagination
        .pages
        .iter()
        .filter_map(|page| {
            let template = tree.templates.get(page.template)?;
            let mut painter = Painter {
                tree,
                items: Vec::new(),
                texts,
                overrides: Vec::new(),
            };
            if let Some(background) = template.background {
                painter.rect(0.0, 0.0, template.width, template.height, background);
            }
            for fragment in &page.fragments {
                painter.fragment(fragment);
            }
            Some(DisplayPage {
                width: template.width,
                height: template.height,
                items: painter.items,
            })
        })
        .collect();
    DisplayList { pages }
}

struct Painter<'t> {
    tree: &'t BoxTree,
    items: Vec<DisplayItem>,
    texts: &'t [TextLeaf],
    /// Text boxes painted with another text while painting a running-total
    /// row: the box and the index of its text in `texts`.
    overrides: Vec<(BoxId, usize)>,
}

impl Painter<'_> {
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
            FragmentKind::Box { first, last } => self.decoration(
                fragment.node,
                fragment.x,
                fragment.y,
                fragment.height,
                *first,
                *last,
            ),
            FragmentKind::Lines { lines, .. } => {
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
