//! Counts how often the images of a document are painted, without painting.

use super::image_content_size;
use crate::error::Error;
use crate::layout::paginate::{FragmentKind, Pagination};
use crate::layout::placements::painted_children;
use crate::layout::regions;
use crate::layout::tree::{BoxKind, BoxTree};

/// Count up to two emitted placements per candidate without materializing
/// the display pages. Candidates are sorted by asset slot. Regions whose
/// geometry can change per page stay on the inline path unless another
/// part proves the repetition.
pub(in crate::layout) fn count_images(
    tree: &BoxTree,
    pagination: &Pagination,
    candidates: &mut [(u32, u8)],
    cancel: &crate::cancel::CancelToken,
) -> Result<(), Error> {
    if candidates.is_empty() {
        return Ok(());
    }
    let mut unconfirmed = candidates.len();
    let mut pending = Vec::new();
    for (index, page) in pagination.pages.iter().enumerate() {
        cancel.check()?;
        pending.extend(page.fragments.iter().filter_map(|fragment| {
            matches!(
                fragment.kind,
                FragmentKind::Atomic { .. } | FragmentKind::Positioned
            )
            .then_some((fragment.node, fragment.x, fragment.y))
        }));
        for region in [page.look.header, page.look.footer].into_iter().flatten() {
            let entry = &tree.regions[region];
            if !entry.dynamic
                && let Some((at, _)) = regions::placement(tree, region, page, index)
            {
                pending.push((entry.root, at.x, at.y));
            }
        }
        while let Some((id, x, y)) = pending.pop() {
            let node = tree.node(id);
            if node.is_hidden() {
                continue;
            }
            if let BoxKind::Image(leaf) = &node.kind
                && node.visible
                && let Ok(index) = candidates.binary_search_by_key(&leaf.asset, |&(asset, _)| asset)
                && candidates[index].1 < 2
                && let Some((width, height)) = image_content_size(&node.layout)
            {
                let placement = leaf.placement(width, height);
                if placement.width.is_normal()
                    && placement.width > 0.0
                    && placement.height.is_normal()
                    && placement.height > 0.0
                {
                    let count = &mut candidates[index].1;
                    *count += 1;
                    if *count == 2 {
                        unconfirmed -= 1;
                        if unconfirmed == 0 {
                            return Ok(());
                        }
                    }
                }
            }
            painted_children(tree, id, x, y, |child, x, y| pending.push((child, x, y)));
        }
    }
    Ok(())
}
