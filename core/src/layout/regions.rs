//! Headers and footers per page: a region whose texts have placeholders is
//! filled with the page's values and laid out again before it is painted;
//! other regions are painted as laid out once. A header sits at the top of
//! the page's content box, a footer at its bottom, both at the page's
//! content width.

use std::collections::{BTreeMap, HashMap};

use super::box_style::{Dimension, Display};
use super::fields::Facts;
use super::geometry::Rect;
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
                    subtree_positions(tree, root, at, None, &mut positions);
                }
                visited[region] = true;
            }
        }
    }
    Ok(RegionMeasurements { heights, positions })
}

/// A prepared header or footer for one page: either a reference into the
/// static paint cache or a dynamic subtree to paint directly into the page.
pub(super) enum PreparedRegion<'a> {
    Static(&'a PagePaint),
    Dynamic {
        root: BoxId,
        position: Position,
        artifact: ArtifactKind,
    },
}

/// A static region at the same origin has the same drawing and link areas.
/// Replaying its marks still makes fresh PDF identifiers for each page.
#[derive(Default)]
pub(super) struct RegionCache {
    template: Option<usize>,
    static_paints: HashMap<(usize, u32, u32), PagePaint>,
}

impl RegionCache {
    pub(super) fn prepare(
        &mut self,
        tree: &mut BoxTree,
        page: &Page,
        index: usize,
        facts: &Facts,
        typesetter: &mut Typesetter<'_>,
        tagged: bool,
    ) -> Result<[Option<PreparedRegion<'_>>; 2], Error> {
        // Pagination finishes every page of a template before starting the
        // next. Its regions are private to that template, so none of their
        // drawing needs to survive a template boundary.
        if self.template != Some(page.template) {
            self.static_paints.clear();
            self.template = Some(page.template);
        }
        enum Slot {
            None,
            Static((usize, u32, u32)),
            Dynamic {
                root: BoxId,
                position: Position,
                artifact: ArtifactKind,
            },
        }
        let mut slots = [Slot::None, Slot::None];
        for (slot, region) in slots.iter_mut().zip([page.look.header, page.look.footer]) {
            let Some(region) = region else { continue };
            let dynamic = tree.regions[region].dynamic;
            if dynamic {
                tree.fill_region(region, index, facts, typesetter)?;
            }
            let Some((position, artifact)) = placement(tree, region, page, index) else {
                continue;
            };
            if dynamic {
                *slot = Slot::Dynamic {
                    root: tree.regions[region].root,
                    position,
                    artifact,
                };
                continue;
            }
            let key = (region, position.x.to_bits(), position.y.to_bits());
            if let std::collections::hash_map::Entry::Vacant(entry) = self.static_paints.entry(key)
            {
                let paint = paint_subtree(
                    tree,
                    tree.regions[region].root,
                    SubtreePlacement {
                        position,
                        tagged,
                        artifact,
                    },
                )?;
                entry.insert(paint);
            }
            *slot = Slot::Static(key);
        }
        let map_slot = |slot: Slot| match slot {
            Slot::None => None,
            Slot::Static(key) => self.static_paints.get(&key).map(PreparedRegion::Static),
            Slot::Dynamic {
                root,
                position,
                artifact,
            } => Some(PreparedRegion::Dynamic {
                root,
                position,
                artifact,
            }),
        };
        let [header, footer] = slots;
        Ok([map_slot(header), map_slot(footer)])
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
        // The first layout did not know the number of pages.
        let mut relayout = region.layouts != facts.total();
        for node in range {
            let leaf_index = match self.nodes.get(node).map(|node| &node.kind) {
                Some(BoxKind::Text(leaf_index)) => *leaf_index,
                _ => continue,
            };
            let text = match &self.texts[leaf_index as usize].fields {
                Some(fields) => match facts
                    .changed_text(fields, page, self.max_text_bytes)
                    .map_err(|error| error.at(self.path(BoxId::from_index(node))))?
                {
                    Some(text) => text,
                    None => continue,
                },
                None => continue,
            };
            let id = BoxId::from_index(node);
            let old_metrics = {
                let entry = &self.nodes[node];
                let leaf = &self.texts[leaf_index as usize];
                match leaf.lines.lines.as_slice() {
                    [line] if Some(id) == fixed_leaf => {
                        let padding = entry.layout.padding;
                        let height = line.height() + (padding.top + padding.bottom);
                        (height.to_bits() == entry.layout.size.height.to_bits())
                            .then(|| (line.height(), line.baseline()))
                    }
                    _ => None,
                }
            };
            if let Err(error) = self.texts[leaf_index as usize].set_resolved(typesetter, text) {
                return Err(error.at(self.path(id)));
            }
            if let Some((height, baseline)) = old_metrics {
                let width = self.nodes[node].layout.content_box_width();
                let leaf = &mut self.texts[leaf_index as usize];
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
        if relayout {
            self.layout_region_on_page(index, facts.total());
        }
        Ok(())
    }

    /// A sole in-flow block text in the synthetic fixed-width region root
    /// stretches to its parent's content width. Restrict the shortcut to
    /// fixed insets and unconstrained sizing, so changes in glyph widths
    /// cannot reposition another box or change the width layout would use.
    fn single_line_region(&self, root: BoxId) -> Option<BoxId> {
        let parent = self.node(root);
        let [id] = parent.children.as_slice() else {
            return None;
        };
        let node = self.node(*id);
        let style = &node.style;
        let padding = node.layout.padding;
        // Measurement subtracts the combined horizontal insets, while paint
        // subtracts each inset in turn. At a wrap boundary the two widths
        // can produce different line counts.
        let width = node.layout.size.width;
        let measured = width - (padding.left + padding.right);
        let painted = width - padding.left - padding.right;
        let fixed = |v, pt| v == Dimension::points(pt);
        (parent.style.display == Display::FlowRoot
            && parent.style.direction == crate::style::Direction::Ltr
            && node.is_text()
            && style.display == Display::Block
            && style.direction == crate::style::Direction::Ltr
            && style.position == crate::style::Position::Static
            && style.size.width.is_auto()
            && style.size.height.is_auto()
            && style.min_size.width.is_auto()
            && style.max_size.width.is_auto()
            && style.min_size.height.is_auto()
            && style.max_size.height.is_auto()
            && style.overflow == crate::style::Overflow::Visible
            && style.margin == Rect::all(Dimension::ZERO)
            && style.border == Rect::all(Dimension::ZERO)
            && measured.to_bits() == painted.to_bits()
            && fixed(style.padding.left, padding.left)
            && fixed(style.padding.right, padding.right)
            && fixed(style.padding.top, padding.top)
            && fixed(style.padding.bottom, padding.bottom))
        .then_some(*id)
    }
}
