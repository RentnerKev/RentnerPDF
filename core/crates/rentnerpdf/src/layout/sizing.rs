//! Sizing: Taffy's block, flexbox and grid algorithms run on the box tree
//! through the low-level API (`LayoutPartialTree`, `CacheTree`, the
//! container traits and `LayoutContainingBlock`), with text leaves measured
//! by the text pipeline. Each page template is laid out once at its content
//! width with unlimited height; pagination fragments that result. Headers
//! and footers are laid out on their own, again for every page when their
//! texts have placeholders.

use std::ops::Range;
use std::rc::Rc;

use taffy::{
    AvailableSpace, BlockContext, CacheTree, LayoutBlockContainer, LayoutContainingBlock,
    LayoutFlexboxContainer, LayoutGridContainer, LayoutInput, LayoutOutput, LayoutPartialTree,
    NodeId, RequestedAxis, RunMode, TraversePartialTree, TraverseTree, compute_block_layout,
    compute_cached_layout, compute_flexbox_layout, compute_grid_layout, compute_hidden_layout,
    compute_leaf_layout, compute_oof_layout, compute_root_layout,
};

use super::table::compute_table_layout;
use super::tree::{BoxId, BoxKind, BoxTree};

// Linear WebAssembly memory cannot shrink. Small blocks can reuse free
// space between prior allocations instead of growing memory for one arena.
#[cfg(any(target_arch = "wasm32", test))]
const CACHE_BLOCK_LEN: usize = 1024;

#[cfg(not(any(target_arch = "wasm32", test)))]
type CacheEntries = Vec<taffy::Cache>;

#[derive(Default)]
pub(super) struct LayoutCaches {
    /// Dense cache slots in tree order when any node skips caching.
    slots: Option<Vec<u32>>,
    /// First node in the cache (zero during document layout).
    first_node: usize,
    region_only: bool,
    entries: CacheEntries,
}

impl LayoutCaches {
    const SKIPPED: u32 = u32::MAX;

    fn new(node_count: usize, mut slots: Option<Vec<u32>>) -> Self {
        let count = if let Some(slots) = &mut slots {
            // BoxId bounds the number of tree nodes to u32::MAX.
            let mut count = 0;
            for slot in slots {
                if *slot != Self::SKIPPED {
                    *slot = count;
                    count += 1;
                }
            }
            count as usize
        } else {
            node_count
        };
        #[cfg(not(any(target_arch = "wasm32", test)))]
        let entries = std::iter::repeat_with(taffy::Cache::new)
            .take(count)
            .collect();
        #[cfg(any(target_arch = "wasm32", test))]
        let entries = CacheEntries::new(count);
        Self {
            slots,
            first_node: 0,
            region_only: false,
            entries,
        }
    }

    pub(super) fn is_skipped(&self, index: usize) -> bool {
        self.slots.as_ref().and_then(|slots| slots.get(index)) == Some(&Self::SKIPPED)
    }

    fn slot(&self, index: usize) -> Option<usize> {
        match &self.slots {
            Some(slots) => slots.get(index).map(|&slot| slot as usize),
            None => index.checked_sub(self.first_node),
        }
    }

    fn get(&self, index: usize) -> Option<&taffy::Cache> {
        self.entries.get(self.slot(index)?)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut taffy::Cache> {
        let slot = self.slot(index)?;
        self.entries.get_mut(slot)
    }

    fn clear_range(&mut self, range: Range<usize>) {
        #[cfg(not(any(target_arch = "wasm32", test)))]
        if self.slots.is_none() {
            let local = range.start.saturating_sub(self.first_node)
                ..range.end.saturating_sub(self.first_node);
            for cache in self.entries.get_mut(local).unwrap_or(&mut []) {
                cache.clear();
            }
            return;
        }
        for index in range {
            if let Some(cache) = self.get_mut(index) {
                cache.clear();
            }
        }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
#[derive(Default)]
struct CacheEntries {
    first: Box<[taffy::Cache]>,
    rest: Vec<Box<[taffy::Cache]>>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl CacheEntries {
    fn new(count: usize) -> Self {
        let block = |len| {
            std::iter::repeat_with(taffy::Cache::new)
                .take(len)
                .collect()
        };
        let first = count.min(CACHE_BLOCK_LEN);
        let remaining = count - first;
        Self {
            first: block(first),
            rest: (0..remaining)
                .step_by(CACHE_BLOCK_LEN)
                .map(|start| block((remaining - start).min(CACHE_BLOCK_LEN)))
                .collect(),
        }
    }

    fn get(&self, index: usize) -> Option<&taffy::Cache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get(index);
        }
        self.rest
            .get(index / CACHE_BLOCK_LEN - 1)?
            .get(index % CACHE_BLOCK_LEN)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut taffy::Cache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get_mut(index);
        }
        self.rest
            .get_mut(index / CACHE_BLOCK_LEN - 1)?
            .get_mut(index % CACHE_BLOCK_LEN)
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut taffy::Cache> {
        self.first.iter_mut().chain(self.rest.iter_mut().flatten())
    }
}

/// Children of a node as Taffy ids.
pub(super) struct ChildIds<'a>(std::slice::Iter<'a, BoxId>);

impl Iterator for ChildIds<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        self.0.next().copied().map(NodeId::from)
    }
}

impl BoxTree {
    fn by_node(&self, node: NodeId) -> &super::tree::BoxNode {
        &self.nodes[usize::from(node)]
    }

    fn by_node_mut(&mut self, node: NodeId) -> &mut super::tree::BoxNode {
        &mut self.nodes[usize::from(node)]
    }

    /// Lays out every header and footer that still needs its first layout.
    pub(super) fn compute_region_sizes(&mut self) {
        for index in 0..self.regions.len() {
            if !self.regions[index].laid_out {
                self.layout_region(index);
            }
        }
    }

    /// Lays out region `index` again from scratch, so texts set for another
    /// page take effect, and breaks its texts into lines.
    pub(super) fn layout_region(&mut self, index: usize) {
        let Some(region) = self.regions.get(index) else {
            return;
        };
        let (root, end) = (region.root, region.end);
        let width = usize::try_from(self.node(root).child_index)
            .ok()
            .and_then(|template| self.templates.get(template))
            .map_or(0.0, |template| template.width);
        let range = root.index()..end;
        // After pagination only regions can need Taffy again. Keep one
        // bounded cache for the active region instead of the full tree.
        if self.caches.region_only {
            if self
                .caches
                .entries
                .get(range.len().saturating_sub(1))
                .is_none()
            {
                self.caches = LayoutCaches::new(range.len(), None);
                self.caches.region_only = true;
            }
            self.caches.first_node = range.start;
        }
        self.caches.clear_range(range.clone());
        compute_root_layout(
            self,
            root.into(),
            taffy::Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::MaxContent,
            },
        );
        self.set_text_widths(range.clone());
        self.compute_flows_in(range);
        self.regions[index].laid_out = true;
    }

    /// Lays out every page template's content at its content width; the
    /// page box is at least `min_heights[template]` tall.
    pub(super) fn compute_page_sizes(&mut self, min_heights: &[f32]) {
        for index in 0..self.templates.len() {
            let template = &self.templates[index];
            let (root, end, width) = (template.root, template.content_end, template.width);
            if let Some(&height) = min_heights.get(index) {
                // Page roots never share their style.
                Rc::make_mut(&mut self.node_mut(root).style).min_size.height =
                    taffy::LengthPercentageAuto::length(height.max(0.0));
            }
            compute_root_layout(
                self,
                root.into(),
                taffy::Size {
                    width: AvailableSpace::Definite(width),
                    height: AvailableSpace::MaxContent,
                },
            );
            self.set_text_widths(root.index()..end);
        }
    }

    /// Forgets every cached measurement, for another layout pass.
    pub(super) fn clear_caches(&mut self) {
        for cache in self.caches.entries.iter_mut() {
            cache.clear();
        }
    }

    /// Creates empty measurement caches for boxes that Taffy sizes.
    pub(super) fn create_caches(&mut self) {
        self.caches = self.table_layout_caches(true);
    }

    pub(super) fn table_layout_caches(&self, simple_cells: bool) -> LayoutCaches {
        let count = self.nodes.len();
        let mut slots = None;
        if simple_cells {
            self.visit_simple_cell_boxes(|id| {
                slots.get_or_insert_with(|| vec![0; count])[id.index()] = LayoutCaches::SKIPPED;
            });
        }
        LayoutCaches::new(count, slots)
    }

    /// Frees the measurement caches once layout is done: a cache is larger
    /// than the rest of its box, and painting a large document needs the
    /// memory for its display list.
    pub(super) fn drop_caches(&mut self) {
        self.caches = LayoutCaches {
            region_only: true,
            ..LayoutCaches::default()
        };
    }

    /// Breaks the text leaves of `range` into lines at their final content
    /// width.
    fn set_text_widths(&mut self, range: Range<usize>) {
        for node in self.nodes.get_mut(range).unwrap_or(&mut []) {
            let layout = &node.layout;
            let content_width = layout.size.width
                - layout.padding.left
                - layout.padding.right
                - layout.border.left
                - layout.border.right;
            if let BoxKind::Text(leaf) = &mut node.kind {
                leaf.set_width(content_width);
            }
        }
    }

    fn compute_node(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        // An ancestor with `display: none` hides the whole subtree.
        if inputs.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, inputs, |tree, node, inputs| {
            let has_children = tree.child_count(node) > 0;
            let entry = tree.by_node(node);
            let display = entry.style.display;
            if matches!(entry.kind, BoxKind::Table(_)) && display != taffy::Display::None {
                let mut output = compute_table_layout(tree, node, inputs);
                // Absolutely positioned boxes in cells that are no
                // containing block themselves.
                if inputs.run_mode == RunMode::PerformLayout {
                    compute_oof_layout(tree, node, &mut output);
                }
                return output;
            }
            let mut output = match (display, has_children) {
                (taffy::Display::None, _) => compute_hidden_layout(tree, node),
                (taffy::Display::Block, true) => {
                    compute_block_layout(tree, node, inputs, block_ctx)
                }
                (taffy::Display::FlowRoot, true) => compute_block_layout(tree, node, inputs, None),
                (taffy::Display::Flex, true) => compute_flexbox_layout(tree, node, inputs),
                (taffy::Display::Grid, true) => compute_grid_layout(tree, node, inputs),
                (_, false) => {
                    let calc = &tree.calc;
                    let entry = &mut tree.nodes[usize::from(node)];
                    let style = &*entry.style;
                    let resolve = |handle, basis| calc.resolve(handle, basis);
                    match &mut entry.kind {
                        // Taffy passes no known size to the measure function when
                        // it performs layout, so a known width was shrunk to fit
                        // and clamped to the min-content width. Lines break at the
                        // box's final width (a word wider than the box overflows
                        // it), so the height must be measured at that width too.
                        //
                        // A width-only size query needs no line breaking: Taffy
                        // caches its result for that axis alone, and its own
                        // containers answer it with a zero height as well.
                        BoxKind::Text(leaf) => {
                            let width_only = inputs.run_mode == RunMode::ComputeSize
                                && inputs.axis == RequestedAxis::Horizontal;
                            compute_leaf_layout(inputs, style, resolve, |known, available| {
                                let known = known.or(inputs.known_dimensions);
                                if width_only {
                                    taffy::Size {
                                        width: leaf.width_at(known.width, available.width),
                                        height: 0.0,
                                    }
                                } else {
                                    leaf.measure(known, available)
                                }
                            })
                        }
                        // A replaced box: its own used size becomes the known size.
                        BoxKind::Image(leaf) => {
                            let size = leaf.size(style, &inputs, resolve);
                            let inputs = LayoutInput {
                                known_dimensions: size.map(Some),
                                ..inputs
                            };
                            compute_leaf_layout(inputs, style, resolve, |_, _| taffy::Size::ZERO)
                        }
                        // An empty box is as large as its padding, borders and sizes.
                        BoxKind::Container | BoxKind::Table(_) => {
                            compute_leaf_layout(inputs, style, resolve, |_, _| taffy::Size::ZERO)
                        }
                    }
                }
            };
            // Absolutely positioned boxes whose containing block this node is.
            if inputs.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, node, &mut output);
            }
            output
        })
    }
}

impl TraversePartialTree for BoxTree {
    type ChildIter<'a> = ChildIds<'a>;

    fn child_ids(&self, parent: NodeId) -> Self::ChildIter<'_> {
        ChildIds(self.by_node(parent).children.iter())
    }

    fn child_count(&self, parent: NodeId) -> usize {
        self.by_node(parent).children.len()
    }

    fn get_child_id(&self, parent: NodeId, index: usize) -> NodeId {
        self.by_node(parent).children[index].into()
    }
}

impl TraverseTree for BoxTree {}

impl LayoutPartialTree for BoxTree {
    type CoreContainerStyle<'a> = &'a taffy::Style;
    type CustomIdent = String;

    fn get_core_container_style(&self, node: NodeId) -> Self::CoreContainerStyle<'_> {
        &self.by_node(node).style
    }

    fn resolve_calc_value(&self, value: taffy::CalcHandle, basis: f32) -> f32 {
        self.calc.resolve(value, basis)
    }

    fn set_unrounded_layout(&mut self, node: NodeId, layout: &taffy::Layout) {
        self.by_node_mut(node).layout = *layout;
    }

    fn compute_child_layout(&mut self, node: NodeId, inputs: LayoutInput) -> LayoutOutput {
        self.compute_node(node, inputs, None)
    }
}

impl CacheTree for BoxTree {
    fn cache_get(&self, node: NodeId, inputs: &LayoutInput) -> Option<LayoutOutput> {
        self.caches.get(usize::from(node))?.get(inputs)
    }

    fn cache_store(&mut self, node: NodeId, inputs: &LayoutInput, output: LayoutOutput) {
        if let Some(cache) = self.caches.get_mut(usize::from(node)) {
            cache.store(inputs, output);
        }
    }

    fn cache_clear(&mut self, node: NodeId) {
        if let Some(cache) = self.caches.get_mut(usize::from(node)) {
            cache.clear();
        }
    }
}

impl LayoutContainingBlock for BoxTree {
    type OofItemStyle<'a> = &'a taffy::Style;

    fn get_oof_item_style(&self, node: NodeId) -> Self::OofItemStyle<'_> {
        &self.by_node(node).style
    }

    fn clear_hoisted_children(&mut self, node: NodeId) {
        self.by_node_mut(node).clear_hoisted();
    }

    fn add_hoisted_children(&mut self, node: NodeId, hoisted: &[NodeId]) {
        self.by_node_mut(node).extend_hoisted(hoisted);
    }
}

impl LayoutBlockContainer for BoxTree {
    type BlockContainerStyle<'a> = &'a taffy::Style;
    type BlockItemStyle<'a> = &'a taffy::Style;

    fn get_block_container_style(&self, node: NodeId) -> Self::BlockContainerStyle<'_> {
        &self.by_node(node).style
    }

    fn get_block_child_style(&self, child: NodeId) -> Self::BlockItemStyle<'_> {
        &self.by_node(child).style
    }

    fn compute_block_child_layout(
        &mut self,
        node: NodeId,
        inputs: LayoutInput,
        block_ctx: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.compute_node(node, inputs, block_ctx)
    }
}

impl LayoutFlexboxContainer for BoxTree {
    type FlexboxContainerStyle<'a> = &'a taffy::Style;
    type FlexboxItemStyle<'a> = &'a taffy::Style;

    fn get_flexbox_container_style(&self, node: NodeId) -> Self::FlexboxContainerStyle<'_> {
        &self.by_node(node).style
    }

    fn get_flexbox_child_style(&self, child: NodeId) -> Self::FlexboxItemStyle<'_> {
        &self.by_node(child).style
    }
}

impl LayoutGridContainer for BoxTree {
    type GridContainerStyle<'a> = &'a taffy::Style;
    type GridItemStyle<'a> = &'a taffy::Style;

    fn get_grid_container_style(&self, node: NodeId) -> Self::GridContainerStyle<'_> {
        &self.by_node(node).style
    }

    fn get_grid_child_style(&self, child: NodeId) -> Self::GridItemStyle<'_> {
        &self.by_node(child).style
    }
}

#[cfg(test)]
mod tests {
    use super::{CACHE_BLOCK_LEN, LayoutCaches};

    #[test]
    fn layout_caches_cover_node_ids_across_blocks() {
        let end = 2 * CACHE_BLOCK_LEN + 1;
        let mut slots = vec![0; end];
        slots.insert(CACHE_BLOCK_LEN, LayoutCaches::SKIPPED);
        let mut caches = LayoutCaches::new(end + 1, Some(slots));
        assert_eq!(caches.entries.first.len(), CACHE_BLOCK_LEN);
        assert_eq!(caches.entries.rest.len(), 2);
        for index in 0..=end {
            let present = index != CACHE_BLOCK_LEN;
            assert_eq!(caches.get(index).is_some(), present);
            assert_eq!(caches.get_mut(index).is_some(), present);
        }
        assert!(caches.is_skipped(CACHE_BLOCK_LEN));
        assert!(caches.get(end + 1).is_none());
        assert!(caches.get_mut(end + 1).is_none());
        assert!(LayoutCaches::default().get(0).is_none());
    }
}
