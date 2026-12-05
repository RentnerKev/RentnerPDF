//! Headers and footers per page: a region whose texts have placeholders is
//! filled with the page's values and laid out again before it is painted;
//! other regions are painted as laid out once. A header sits at the top of
//! the page's content box, a footer at its bottom, both at the page's
//! content width.

use std::collections::{BTreeMap, HashMap};

use super::fields::Facts;
use super::paginate::{Page, Pagination};
use super::paint::{PagePaint, SubtreePlacement, paint_subtree};
use super::placements::subtree_positions;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{ArtifactKind, Position};
use crate::error::Error;
use crate::ir::RegionKind;
use crate::text::Typesetter;

/// Layout facts needed before any PDF page can be emitted.
pub(super) struct RegionMeasurements {
    pub(super) heights: Vec<f32>,
    pub(super) positions: BTreeMap<BoxId, Position>,
}

pub(super) fn placement(
    tree: &BoxTree,
    region: usize,
    page: &Page,
    index: usize,
) -> Option<(Position, ArtifactKind)> {
    let entry = tree.regions.get(region)?;
    let template = tree.templates.get(page.template)?;
    let (y, kind) = match entry.kind {
        RegionKind::Header => (template.content_top, ArtifactKind::Header),
        RegionKind::Footer => (
            template.content_bottom - tree.node(entry.root).layout.size.height,
            ArtifactKind::Footer,
        ),
    };
    Some((
        Position {
            page: index,
            x: page.shift,
            y,
        },
        kind,
    ))
}

/// Measure dynamic regions against the page facts of this pass. Navigation
/// uses the actual geometry of a region's first occurrence, including fields
/// that change its height or move a destination inside it.
pub(super) fn measure_regions(
    tree: &mut BoxTree,
    pagination: &Pagination,
    facts: &Facts,
    typesetter: &mut Typesetter<'_>,
) -> Result<RegionMeasurements, Error> {
    let mut heights = vec![0.0_f32; tree.regions.len()];
    let mut positions = BTreeMap::new();
    if tree.regions.is_empty() {
        return Ok(RegionMeasurements { heights, positions });
    }
    let mut visited = vec![false; tree.regions.len()];
    for (index, page) in pagination.pages.iter().enumerate() {
        typesetter.check_cancel()?;
        for region in [page.look.header, page.look.footer].into_iter().flatten() {
            if tree.regions[region].dynamic {
                tree.fill_region(region, index, facts, typesetter)?;
            } else if visited[region] {
                continue;
            }
            let root = tree.regions[region].root;
            heights[region] = heights[region].max(tree.node(root).layout.size.height);
            if !visited[region] {
                if let Some((at, _)) = placement(tree, region, page, index) {
                    subtree_positions(tree, root, at, &mut positions);
                }
                visited[region] = true;
            }
        }
    }
    Ok(RegionMeasurements { heights, positions })
}

/// A static region at the same origin has the same drawing and link areas.
/// Replaying its marks still makes fresh PDF identifiers for each page.
#[derive(Default)]
pub(super) struct RegionCache {
    template: Option<usize>,
    static_paints: HashMap<(usize, u32, u32), PagePaint>,
}

impl RegionCache {
    pub(super) fn paint(
        &mut self,
        tree: &mut BoxTree,
        page: &Page,
        index: usize,
        facts: &Facts,
        typesetter: &mut Typesetter<'_>,
        tagged: bool,
    ) -> Result<[Option<PagePaint>; 2], Error> {
        // Pagination finishes every page of a template before starting the
        // next. Its regions are private to that template, so none of their
        // drawing needs to survive a template boundary.
        if self.template != Some(page.template) {
            self.static_paints.clear();
            self.template = Some(page.template);
        }
        let mut paints = [None, None];
        for (out, region) in paints.iter_mut().zip([page.look.header, page.look.footer]) {
            let Some(region) = region else { continue };
            let dynamic = tree.regions[region].dynamic;
            if dynamic {
                tree.fill_region(region, index, facts, typesetter)?;
            }
            let Some((position, artifact)) = placement(tree, region, page, index) else {
                continue;
            };
            let key = (region, position.x.to_bits(), position.y.to_bits());
            if !dynamic && let Some(paint) = self.static_paints.get(&key) {
                *out = Some(paint.clone());
                continue;
            }
            let paint = paint_subtree(
                tree,
                tree.regions[region].root,
                SubtreePlacement {
                    position,
                    tagged,
                    artifact,
                },
            )?;
            if !dynamic {
                self.static_paints.insert(key, paint.clone());
            }
            *out = Some(paint);
        }
        Ok(paints)
    }
}

impl BoxTree {
    /// Sets the texts of region `index` to page `page`'s values and lays the
    /// region out again if one changed.
    fn fill_region(
        &mut self,
        index: usize,
        page: usize,
        facts: &Facts,
        typesetter: &mut Typesetter<'_>,
    ) -> Result<(), Error> {
        let Some(region) = self.regions.get(index) else {
            return Ok(());
        };
        let range = region.root.index()..region.end;
        let fixed_leaf = self.single_line_region(region.root);
        let mut relayout = false;
        for node in range {
            let text = match self.nodes.get(node).map(|node| &node.kind) {
                Some(BoxKind::Text(leaf)) => match &leaf.fields {
                    Some(fields) => {
                        let text = facts
                            .resolve(&fields.segments, page, self.max_text_bytes)
                            .map_err(|error| error.at(self.path(BoxId::from_index(node))))?;
                        if text == fields.current {
                            continue;
                        }
                        text
                    }
                    None => continue,
                },
                _ => continue,
            };
            let id = BoxId::from_index(node);
            let entry = self.node_mut(id);
            if let BoxKind::Text(leaf) = &mut entry.kind {
                let old_metrics = match leaf.lines.lines.as_slice() {
                    [line] if Some(id) == fixed_leaf => {
                        let padding = entry.layout.padding;
                        let height = line.height() + (padding.top + padding.bottom);
                        (height.to_bits() == entry.layout.size.height.to_bits())
                            .then(|| (line.height(), line.baseline()))
                    }
                    _ => None,
                };
                leaf.set_text(typesetter, &text)
                    .map_err(|error| error.at(self.path(id)))?;
                let entry = self.node_mut(id);
                if let (Some((height, baseline)), BoxKind::Text(leaf)) =
                    (old_metrics, &mut entry.kind)
                {
                    let layout = &entry.layout;
                    let width = layout.size.width
                        - layout.padding.left
                        - layout.padding.right
                        - layout.border.left
                        - layout.border.right;
                    // Build the new line and align its own glyphs. Reusing the
                    // previous line after set_text would keep obsolete ranges.
                    leaf.set_width(width);
                    if let [line] = leaf.lines.lines.as_slice()
                        && line.width() <= width
                        && line.height().to_bits() == height.to_bits()
                        && line.baseline().to_bits() == baseline.to_bits()
                    {
                        continue;
                    }
                }
                relayout = true;
            }
        }
        if relayout {
            self.layout_region(index);
        }
        Ok(())
    }

    /// A sole in-flow block text in the synthetic fixed-width region root
    /// stretches to its parent's content width. Restrict the shortcut to
    /// fixed insets and unconstrained sizing, so changes in glyph widths
    /// cannot reposition another box or change the width Taffy would use.
    fn single_line_region(&self, root: BoxId) -> Option<BoxId> {
        let parent = self.node(root);
        let [id] = parent.children.as_slice() else {
            return None;
        };
        let node = self.node(*id);
        let style = &node.style;
        let padding = node.layout.padding;
        // Taffy subtracts the combined horizontal insets, while paint
        // subtracts each inset in turn. At a wrap boundary the two widths
        // can produce different line counts.
        let width = node.layout.size.width;
        let measured = width - (padding.left + padding.right);
        let painted = width - padding.left - padding.right;
        let fixed = |v, pt| v == taffy::LengthPercentage::length(pt);
        let defaults: taffy::Style = taffy::Style::DEFAULT;
        (parent.style.display == taffy::Display::FlowRoot
            && parent.style.justify_items == defaults.justify_items
            && parent.style.direction == defaults.direction
            && node.text().is_some()
            && style.display == taffy::Display::Block
            && style.direction == defaults.direction
            && style.position == taffy::Position::Static
            && style.size.width.is_auto()
            && style.size.height.is_auto()
            && style.min_size.width.is_auto()
            && style.max_size.width.is_auto()
            && style.min_size.height.is_auto()
            && style.max_size.height.is_auto()
            && style.aspect_ratio.is_none()
            && !style.item_is_replaced
            && style.justify_self.is_none()
            && style.contain == defaults.contain
            && style.overflow == defaults.overflow
            && style.margin == taffy::Rect::zero()
            && style.border == taffy::Rect::zero()
            && measured.to_bits() == painted.to_bits()
            && fixed(style.padding.left, padding.left)
            && fixed(style.padding.right, padding.right)
            && fixed(style.padding.top, padding.top)
            && fixed(style.padding.bottom, padding.bottom))
        .then_some(*id)
    }
}
