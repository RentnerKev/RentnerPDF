//! Counts how often the images of a document are painted, without painting.

use super::image_content_size;
use crate::error::Error;
use crate::layout::paginate::{FragmentKind, Pagination};
use crate::layout::placements::painted_children;
use crate::layout::regions;
use crate::layout::tree::{BoxId, BoxKind, BoxTree};

/// Count up to two emitted placements per candidate, also behind boxes,
/// without materializing the display pages. Candidates are sorted by asset slot. Regions whose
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
    // Returns whether the counts of all candidates are known.
    let mut count = |asset: u32| {
        if let Ok(index) = candidates.binary_search_by_key(&asset, |&(asset, _)| asset)
            && candidates[index].1 < 2
        {
            candidates[index].1 += 1;
            unconfirmed -= usize::from(candidates[index].1 == 2);
        }
        unconfirmed == 0
    };
    let background = |id: BoxId| {
        let node = tree.node(id);
        let image = node.decoration.as_deref()?.image.as_deref()?;
        node.visible.then_some(image.asset)
    };
    let mut pending = Vec::new();
    for (index, page) in pagination.pages.iter().enumerate() {
        cancel.check()?;
        let template = tree.templates.get(page.template);
        let image = template.and_then(|template| template.image.as_deref());
        if image.is_some_and(|image| count(image.asset)) {
            return Ok(());
        }
        for fragment in &page.fragments {
            match fragment.kind {
                FragmentKind::Atomic { .. } | FragmentKind::Positioned => {
                    pending.push((fragment.node, fragment.x, fragment.y));
                }
                _ if background(fragment.node).is_some_and(&mut count) => return Ok(()),
                _ => {}
            }
        }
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
            if background(id).is_some_and(&mut count) {
                return Ok(());
            }
            if let BoxKind::Image(leaf) = &node.kind
                && node.visible
                && let Some((width, height)) = image_content_size(&node.layout)
            {
                let placement = leaf.placement(width, height);
                if placement.width.is_normal()
                    && placement.width > 0.0
                    && placement.height.is_normal()
                    && placement.height > 0.0
                    && count(leaf.asset)
                {
                    return Ok(());
                }
            }
            painted_children(tree, id, x, y, |child, x, y| pending.push((child, x, y)));
        }
    }
    Ok(())
}
