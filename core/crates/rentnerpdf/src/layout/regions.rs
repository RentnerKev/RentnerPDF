//! Headers and footers per page: a region whose texts have placeholders is
//! filled with the page's values and laid out again before it is painted;
//! other regions are painted as laid out once. A header sits at the top of
//! the page's content box, a footer at its bottom, both at the page's
//! content width.

use std::collections::BTreeMap;

use super::fields::Facts;
use super::paginate::Pagination;
use super::paint::{PagePaint, SubtreePlacement, paint_subtree};
use super::structure::Tagging;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{ArtifactKind, Position};
use crate::error::Error;
use crate::ir::RegionKind;
use crate::text::Typesetter;

/// The headers and footers of every page.
pub(super) struct RegionPaint {
    /// Per page: the drawing items and clickable areas of its regions.
    pub(super) pages: Vec<PagePaint>,
    /// Per region: its greatest height on any page.
    pub(super) heights: Vec<f32>,
    /// Where anchors and outline entries in regions point.
    pub(super) positions: BTreeMap<BoxId, Position>,
}

/// Lays out and paints the header and footer of every page; in tagged
/// documents (`tags`) as header and footer artifacts.
///
/// # Errors
///
/// Font errors of texts with placeholders, with their IR path.
pub(super) fn paint_regions(
    tree: &mut BoxTree,
    pagination: &Pagination,
    facts: &Facts,
    typesetter: &mut Typesetter<'_>,
    tags: Option<&Tagging>,
) -> Result<RegionPaint, Error> {
    let mut heights = vec![0.0_f32; tree.regions.len()];
    let mut positions = BTreeMap::new();
    let mut pages = Vec::with_capacity(pagination.pages.len());
    for (index, page) in pagination.pages.iter().enumerate() {
        typesetter.check_cancel()?;
        let mut paint = PagePaint::default();
        for region in [page.look.header, page.look.footer].into_iter().flatten() {
            if tree.regions.get(region).is_some_and(|entry| entry.dynamic) {
                tree.fill_region(region, index, facts, typesetter)?;
            }
            let (Some(entry), Some(template)) =
                (tree.regions.get(region), tree.templates.get(page.template))
            else {
                continue;
            };
            let height = tree.node(entry.root).layout.size.height;
            if let Some(max) = heights.get_mut(region) {
                *max = max.max(height);
            }
            let (y, artifact) = match entry.kind {
                RegionKind::Header => (template.content_top, ArtifactKind::Header),
                RegionKind::Footer => (template.content_bottom - height, ArtifactKind::Footer),
            };
            paint_subtree(
                tree,
                entry.root,
                SubtreePlacement {
                    position: Position {
                        page: index,
                        x: page.shift,
                        y,
                    },
                    tags,
                    artifact,
                },
                &mut positions,
                &mut paint,
            );
        }
        pages.push(paint);
    }
    Ok(RegionPaint {
        pages,
        heights,
        positions,
    })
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
        let mut changed = false;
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
            let path = self.path(BoxId::from_index(node));
            if let Some(BoxKind::Text(leaf)) = self.nodes.get_mut(node).map(|node| &mut node.kind) {
                leaf.set_text(typesetter, &text)
                    .map_err(|error| error.at(path))?;
                changed = true;
            }
        }
        if changed {
            self.layout_region(index);
        }
        Ok(())
    }
}
