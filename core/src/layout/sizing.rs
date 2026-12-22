//! Sizes the unfragmented box tree. Page templates and running regions
//! share the same measurement and layout entry point.

mod aspect_ratio;
mod block;
mod content_limits;
mod flex;
mod grid;

use std::ops::Range;
use std::rc::Rc;

use super::box_style::{BoxStyle, Dimension, Display};
use super::geometry::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, Margins, OwnSizes, Point, Rect,
    RequestedAxis, RunMode, Size, clamp_size, translate,
};
use super::table::compute_table_layout;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::style::{Align, Direction, Distribute, Overflow, Position};

#[cfg(test)]
thread_local! {
    /// The work that this thread may still do, in the units of
    /// [`LayoutCaches::charge`]: tests of nested boxes read it from here.
    pub(super) static WORK_BUDGET: std::cell::Cell<usize> =
        const { std::cell::Cell::new(usize::MAX) };
    /// Stands for [`EXTRA_WORK`]: without a limit, or none at all.
    pub(super) static EXTRA_WORK_LIMIT: std::cell::Cell<ExtraWork> =
        const { std::cell::Cell::new(EXTRA_WORK) };
}

/// Measurements that a box with children gets in any case. Boxes in ordinary
/// documents need fewer than ten.
///
/// Some boxes, such as columns with a relative height and boxes with an
/// aspect ratio, measure a child at several sizes of their own. Nested in
/// each other, they can do so twice as often with every level, which only a
/// limit stops.
pub(super) const BOX_MEASUREMENTS: usize = 64;

/// The work that a layout can put into measurements beyond
/// [`BOX_MEASUREMENTS`], in the units of [`LayoutCaches::charge`]. A few
/// boxes may need many measurements, and all of them are exact until this is
/// used up.
#[derive(Clone, Copy, Default)]
pub(super) struct ExtraWork {
    /// For all boxes together. It does not depend on the size of the
    /// document, so other content next to these boxes changes nothing.
    pub(super) shared: usize,
    /// For each box before it takes from there, so that many small groups of
    /// nested boxes, such as the rows of a table, are exact too.
    pub(super) own: usize,
}

/// See [`ExtraWork`]: a layout that uses up the shared work takes a fraction
/// of a second longer.
pub(super) const EXTRA_WORK: ExtraWork = ExtraWork {
    shared: 1_000_000,
    own: 4096,
};

/// What a grid and its children count in units of [`LayoutCaches::charge`]:
/// sizing the tracks takes longer than a line of boxes.
const GRID_WEIGHT: usize = 4;

/// Measurements that every box can keep.
const KEPT_MEASUREMENTS: usize = 8;

/// Measurements that boxes can keep beyond [`KEPT_MEASUREMENTS`], all
/// together: enough for nested boxes, and little memory next to that of a
/// large document. A box with children keeps up to [`BOX_MEASUREMENTS`].
const SPARE_MEASUREMENTS: usize = 1 << 16;

/// A query and its answer.
struct Measurement {
    input: LayoutInput,
    size: Size<f32>,
    before: Margins,
    after: Margins,
    through: bool,
}

impl Measurement {
    fn new(input: LayoutInput, output: &LayoutOutput) -> Self {
        Self {
            input,
            size: output.size,
            before: output.before,
            after: output.after,
            through: output.through,
        }
    }

    /// The answer. Only placements pass on absolute descendants.
    fn output(&self) -> LayoutOutput {
        LayoutOutput {
            size: self.size,
            before: self.before,
            after: self.after,
            through: self.through,
            oof_candidates: Vec::new(),
        }
    }
}

/// Intrinsic and cross-axis measurements may be requested several times by
/// ancestors. Only measurement queries are cached. Placement always writes
/// the complete subtree for its chosen dimensions.
#[derive(Default)]
struct MeasurementCache {
    entries: Vec<Measurement>,
    /// How many of its [`BOX_MEASUREMENTS`] the box had.
    measured: u8,
    /// How much of its own [`EXTRA_WORK`] the box used.
    used: u16,
}

impl MeasurementCache {
    fn new() -> Self {
        Self::default()
    }

    fn clear(&mut self) {
        if self.entries.capacity() > KEPT_MEASUREMENTS {
            self.entries = Vec::new();
        }
        self.entries.clear();
        self.measured = 0;
        self.used = 0;
    }

    fn get(&self, input: LayoutInput) -> Option<LayoutOutput> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.input == input)
            .map(Measurement::output)
    }

    /// Keeps `entry`, in place of the oldest one without room for more,
    /// which comes from `spare` if there is any.
    fn store(&mut self, entry: Measurement, spare: Option<&mut usize>) {
        let len = self.entries.len();
        if len >= KEPT_MEASUREMENTS && len == self.entries.capacity() {
            if len < BOX_MEASUREMENTS
                && let Some(spare) = spare
                && len <= *spare
            {
                *spare -= len;
                self.entries.reserve_exact(len);
            } else {
                self.entries.remove(0);
            }
        }
        self.entries.push(entry);
    }

    /// The last answer to a query like `input` at another size, if any
    /// tells the size along the requested axis.
    fn latest(&self, input: LayoutInput) -> Option<LayoutOutput> {
        let answers = |entry: &&Measurement| {
            entry.input.axis == input.axis || entry.input.axis == RequestedAxis::Both
        };
        let alike = |entry: &&Measurement| {
            let key = &entry.input;
            // The size of the content, or one that was given.
            key.known_dimensions.width.is_some() == input.known_dimensions.width.is_some()
                && key.known_dimensions.height.is_some() == input.known_dimensions.height.is_some()
                && key.own_sizes == input.own_sizes
                && key.collapse == input.collapse
                && std::mem::discriminant(&key.available_space.width)
                    == std::mem::discriminant(&input.available_space.width)
        };
        let mut entries = self.entries.iter().rev().filter(answers);
        entries
            .clone()
            .find(alike)
            .or_else(|| entries.next())
            .map(Measurement::output)
    }
}

// Linear WebAssembly memory cannot shrink. Small blocks can reuse free
// space between prior allocations instead of growing memory for one arena.
#[cfg(any(target_arch = "wasm32", test))]
const CACHE_BLOCK_LEN: usize = 1024;

#[cfg(not(any(target_arch = "wasm32", test)))]
type CacheEntries = Vec<MeasurementCache>;

#[derive(Default)]
pub(super) struct LayoutCaches {
    /// Dense cache slots in tree order when any node skips caching.
    slots: Option<Vec<u32>>,
    /// First node in the cache (zero during document layout).
    first_node: usize,
    region_only: bool,
    /// What is left of [`EXTRA_WORK`], and what each box had.
    extra_work: ExtraWork,
    /// Whether the box that is measured now takes its work from there, as
    /// it or one around it had its [`BOX_MEASUREMENTS`].
    is_extra: bool,
    /// What is left to that box of its own.
    own_work: usize,
    /// What is left of [`SPARE_MEASUREMENTS`].
    spare: usize,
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
        let entries = std::iter::repeat_with(MeasurementCache::new)
            .take(count)
            .collect();
        #[cfg(any(target_arch = "wasm32", test))]
        let entries = CacheEntries::new(count);
        Self {
            slots,
            first_node: 0,
            region_only: false,
            extra_work: ExtraWork::default(),
            is_extra: false,
            own_work: 0,
            spare: 0,
            entries,
        }
    }

    /// Starts one of `layouts` layouts that share [`EXTRA_WORK`], without
    /// kept measurements. Nested boxes with aspect ratios soon use up what
    /// they get, so a document `with_content_sizes` has no work for each box
    /// and keeps all answers.
    fn start(&mut self, layouts: usize, with_content_sizes: bool) {
        #[cfg(not(test))]
        let work = EXTRA_WORK;
        #[cfg(test)]
        let work = EXTRA_WORK_LIMIT.get();
        let share = |work: usize| work / layouts.max(1);
        (self.extra_work.own, self.spare) = if with_content_sizes {
            (0, usize::MAX)
        } else {
            (share(work.own), SPARE_MEASUREMENTS)
        };
        self.extra_work.shared = share(work.shared);
    }

    /// Counts a measurement of the box with children at `index`. Returns
    /// false if it is one beyond [`BOX_MEASUREMENTS`].
    fn count(&mut self, index: usize) -> bool {
        self.get_mut(index).is_some_and(|cache| {
            let counts = usize::from(cache.measured) < BOX_MEASUREMENTS;
            cache.measured += u8::from(counts);
            counts
        })
    }

    /// Starts a measurement of the box at `index` beyond its
    /// [`BOX_MEASUREMENTS`]. Returns false if no [`EXTRA_WORK`] is left.
    fn start_extra(&mut self, index: usize) -> bool {
        if !self.is_extra {
            let used = self.get(index).map_or(0, |cache| cache.used);
            self.own_work = self.extra_work.own.saturating_sub(used.into());
            self.is_extra = true;
        }
        self.own_work > 0 || self.extra_work.shared > 0
    }

    /// Ends what [`Self::start_extra`] started for the box at `index`.
    fn end_extra(&mut self, index: usize) {
        self.is_extra = false;
        let used = self.extra_work.own - self.own_work;
        if let Some(cache) = self.get_mut(index) {
            cache.used = used.try_into().unwrap_or(u16::MAX);
        }
    }

    /// Takes work from [`EXTRA_WORK`] within a measurement that does so. One
    /// unit is a box or a child that it asks, a table cell, or a line or so
    /// of text; each takes about as long.
    #[inline]
    pub(super) fn charge(&mut self, work: impl FnOnce() -> usize) {
        if !cfg!(test) && !self.is_extra {
            return;
        }
        let work = work();
        #[cfg(test)]
        {
            let left = WORK_BUDGET.get();
            assert!(left >= work, "the work budget of the test is used up");
            WORK_BUDGET.set(left - work);
        }
        if self.is_extra {
            let own = self.own_work.min(work);
            self.own_work -= own;
            self.extra_work.shared = self.extra_work.shared.saturating_sub(work - own);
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

    fn get(&self, index: usize) -> Option<&MeasurementCache> {
        self.entries.get(self.slot(index)?)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut MeasurementCache> {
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
    first: Box<[MeasurementCache]>,
    rest: Vec<Box<[MeasurementCache]>>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl CacheEntries {
    fn new(count: usize) -> Self {
        let block = |len| {
            std::iter::repeat_with(MeasurementCache::new)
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

    fn get(&self, index: usize) -> Option<&MeasurementCache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get(index);
        }
        self.rest
            .get(index / CACHE_BLOCK_LEN - 1)?
            .get(index % CACHE_BLOCK_LEN)
    }

    fn get_mut(&mut self, index: usize) -> Option<&mut MeasurementCache> {
        if index < CACHE_BLOCK_LEN {
            return self.first.get_mut(index);
        }
        self.rest
            .get_mut(index / CACHE_BLOCK_LEN - 1)?
            .get_mut(index % CACHE_BLOCK_LEN)
    }

    fn iter_mut(&mut self) -> impl Iterator<Item = &mut MeasurementCache> {
        self.first.iter_mut().chain(self.rest.iter_mut().flatten())
    }
}

/// Resolved physical edges and border-box constraints for one measurement.
struct Frame {
    style: Rc<BoxStyle>,
    padding: Rect<f32>,
    border: Rect<f32>,
    inset: Rect<f32>,
    margin: Rect<f32>,
    known: Size<Option<f32>>,
    min: Size<Option<f32>>,
    max: Size<Option<f32>>,
    /// The known height comes from the aspect ratio, and taller content
    /// makes the box taller.
    grows_with_content: bool,
}

impl Frame {
    fn new(style: &Rc<BoxStyle>, input: LayoutInput) -> Self {
        let parent = input.parent_size;
        let padding = style.padding.non_negative(parent.width);
        let border = style.border.non_negative(parent.width);
        let inset = padding + border;
        let own = |size: Size<Dimension>| {
            if input.own_sizes == OwnSizes::Content {
                Size::NONE
            } else {
                size.resolve(parent)
            }
        };
        let min = own(style.min_size);
        let max = own(style.max_size);
        let mut size = own(style.size);
        if input.own_sizes == OwnSizes::Limits {
            size.width = None;
        }
        let known = Size {
            width: input
                .known_dimensions
                .width
                .or(size.width)
                .map(|w| clamp_size(w, min.width, max.width, inset.horizontal_axis_sum())),
            height: input
                .known_dimensions
                .height
                .or(size.height)
                .map(|h| clamp_size(h, min.height, max.height, inset.vertical_axis_sum())),
        };
        Self {
            style: Rc::clone(style),
            padding,
            border,
            inset,
            margin: style.margin.resolve(parent.width),
            known,
            min,
            max,
            grows_with_content: false,
        }
    }

    fn clamp_width(&self, width: f32) -> f32 {
        let inset = self.inset.horizontal_axis_sum();
        clamp_size(width, self.min.width, self.max.width, inset)
    }

    fn clamp_height(&self, height: f32) -> f32 {
        let inset = self.inset.vertical_axis_sum();
        clamp_size(height, self.min.height, self.max.height, inset)
    }

    fn width(&self, content: f32) -> f32 {
        let inset = self.inset.horizontal_axis_sum();
        self.clamp_width(self.known.width.unwrap_or(content + inset))
    }

    fn height(&self, content: f32) -> f32 {
        self.outer_height(content + self.inset.vertical_axis_sum())
    }

    /// The height of a box whose content, with its edges, is `content` tall.
    fn outer_height(&self, content: f32) -> f32 {
        self.clamp_height(match self.known.height {
            Some(height) if self.grows_with_content => height.max(content),
            Some(height) => height,
            None => content,
        })
    }

    /// The size of a box that is only measured and whose content has no say
    /// in it.
    fn settled_size(&self, input: LayoutInput) -> Option<Size<f32>> {
        let (Some(width), Some(height)) = (self.known.width, self.known.height) else {
            return None;
        };
        (!input.place() && !input.collapse && !self.grows_with_content)
            .then_some(Size { width, height })
    }

    /// Whether the height takes measuring the content.
    fn needs_content_height(&self) -> bool {
        self.known.height.is_none() || self.grows_with_content
    }

    /// Limits an automatic width by the height limits, through the aspect
    /// ratio.
    fn transfer_height_limits(&mut self, parent: Size<Option<f32>>) {
        let widest = self.style.transfer_height_limits(f32::INFINITY, parent);
        let narrowest = self.style.transfer_height_limits(0.0, parent);
        let max = self.max.width.unwrap_or(f32::INFINITY);
        if narrowest > 0.0 {
            self.min.width = Some(self.min.width.unwrap_or(0.0).max(narrowest.min(max)));
        }
        if widest.is_finite() {
            self.max.width = Some(max.min(widest));
        }
    }

    fn inner(&self) -> Size<Option<f32>> {
        Size {
            width: self
                .known
                .width
                .map(|width| width - self.inset.horizontal_axis_sum()),
            height: self
                .known
                .height
                .map(|height| height - self.inset.vertical_axis_sum()),
        }
    }
}

impl BoxTree {
    /// Lays out every header and footer that still needs its first layout.
    pub(super) fn compute_region_sizes(&mut self) {
        for index in 0..self.regions.len() {
            if self.regions[index].layouts == 0 {
                self.layout_region(index);
                self.regions[index].layouts = 1;
            }
        }
    }

    /// Lays out region `index` again from scratch, so texts set for another
    /// page take effect, and breaks its texts into lines.
    fn layout_region(&mut self, index: usize) {
        let Some(region) = self.regions.get(index) else {
            return;
        };
        let (root, end) = (region.root, region.end);
        let width = usize::try_from(self.node(root).child_index)
            .ok()
            .and_then(|template| self.templates.get(template))
            .map_or(0.0, |template| template.width);
        let range = root.index()..end;
        // After pagination only regions can need layout again. Keep one
        // bounded cache for the active region instead of the full tree.
        if self.caches.region_only {
            if self
                .caches
                .entries
                .get(range.len().saturating_sub(1))
                .is_none()
            {
                self.caches = LayoutCaches {
                    extra_work: self.caches.extra_work,
                    spare: self.caches.spare,
                    region_only: true,
                    ..LayoutCaches::new(range.len(), None)
                };
            }
            self.caches.first_node = range.start;
        }
        self.layout_root(root, width);
        // Texts set for another page need new measurements.
        self.caches.clear_range(range.clone());
        self.set_text_widths(range.clone());
        self.compute_flows_in(range);
    }

    /// Lays out region `index` again for one of `pages` pages. Each gets the
    /// same share of [`EXTRA_WORK`], so equal texts give equal sizes.
    pub(super) fn layout_region_on_page(&mut self, index: usize, pages: usize) {
        self.caches.start(pages, self.has_content_sizes);
        self.layout_region(index);
        self.regions[index].layouts = pages;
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
                    Dimension::points(height.max(0.0));
            }
            self.layout_root(root, width);
            self.set_text_widths(root.index()..end);
        }
    }

    /// Forgets every cached measurement, for another layout pass.
    pub(super) fn clear_caches(&mut self) {
        for cache in self.caches.entries.iter_mut() {
            cache.clear();
        }
        self.caches.start(1, self.has_content_sizes);
    }

    /// Creates empty measurement caches for boxes that need measurement.
    pub(super) fn create_caches(&mut self) {
        self.caches = self.table_layout_caches(true);
        self.caches.start(1, self.has_content_sizes);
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
        let texts = &mut self.texts;
        for node in self.nodes.get(range).unwrap_or(&[]) {
            if let BoxKind::Text(leaf_index) = node.kind {
                texts[leaf_index as usize].set_width(node.layout.content_box_width());
            }
        }
    }

    fn layout_root(&mut self, root: BoxId, width: f32) {
        let parent = Size {
            width: Some(width),
            height: None,
        };
        let output = self.compute_child_layout(
            root,
            LayoutInput {
                run_mode: RunMode::PerformLayout,
                ..LayoutInput::new(parent)
            },
        );
        self.position_descendants(root, output.oof_candidates);
    }

    pub(in crate::layout) fn compute_child_layout(
        &mut self,
        id: BoxId,
        mut input: LayoutInput,
    ) -> LayoutOutput {
        let mut frame = Frame::new(&self.node(id).style, input);
        // Limits that fit the available space need to know it, see
        // `resolve_content_widths`.
        if frame.known.width.is_none()
            && input.own_sizes == OwnSizes::All
            && !(self.has_content_sizes && frame.style.has_fitting_limits())
        {
            input.available_space.width = match frame.style.size.width {
                Dimension::MinContent => AvailableSpace::MinContent,
                Dimension::MaxContent => AvailableSpace::MaxContent,
                _ => input.available_space.width,
            };
        }
        let children = self.node(id).children.len();
        let is_leaf = children == 0;
        let is_extra = self.caches.is_extra;
        if !input.place() {
            let cache = self.caches.get(id.index());
            if let Some(output) = cache.and_then(|cache| cache.get(input)) {
                return output;
            }
            // Its parent limits the work of a box without children.
            if !is_leaf
                && (is_extra || !self.caches.count(id.index()))
                && !self.caches.start_extra(id.index())
                && let Some(output) = self.estimate(id, input, &frame)
            {
                self.caches.is_extra = is_extra;
                return output;
            }
        }
        self.caches.charge(|| {
            let weight = if frame.style.display == Display::Grid {
                GRID_WEIGHT
            } else {
                1
            };
            (1 + children) * weight
        });
        let replaced = matches!(self.node(id).kind, BoxKind::Image(_));
        if self.has_content_sizes {
            self.apply_measured_sizes(id, &mut frame, input);
        }
        let mut output = if frame.style.display == Display::None {
            LayoutOutput::default()
        } else if matches!(self.node(id).kind, BoxKind::Table(_)) {
            compute_table_layout(self, id, input, frame.min, frame.max)
        } else if let Some(size) = frame.settled_size(input)
            && !replaced
        {
            LayoutOutput::from_outer_size(size)
        } else if is_leaf {
            self.leaf(id, &frame, input)
        } else {
            match frame.style.display {
                Display::Flex => self.flex_layout(id, &frame, input),
                Display::Grid => self.grid_layout(id, &frame, input),
                Display::Block | Display::FlowRoot => self.block_layout(id, &frame, input),
                Display::None => LayoutOutput::default(),
            }
        };
        if input.place() {
            let node = self.node_mut(id);
            node.layout = Layout {
                size: output.size,
                padding: frame.padding,
                border: frame.border,
                margin: frame.margin,
                ..Layout::default()
            };
            node.clear_hoisted();
            if frame.style.position != Position::Static {
                self.position_descendants(id, std::mem::take(&mut output.oof_candidates));
            }
        } else {
            let mut spare = self.caches.spare;
            // Boxes without children are many and quick to measure.
            let may_grow = !is_leaf || self.has_content_sizes;
            if let Some(cache) = self.caches.get_mut(id.index()) {
                let entry = Measurement::new(input, &output);
                cache.store(entry, may_grow.then_some(&mut spare));
            }
            self.caches.spare = spare;
            if self.caches.is_extra && !is_extra {
                self.caches.end_extra(id.index());
            }
        }
        output
    }

    /// The answer of box `id` without another look at its content: known
    /// sizes and limits still hold, and the content counts as large as it was
    /// the last time.
    #[cold]
    #[inline(never)]
    fn estimate(&self, id: BoxId, input: LayoutInput, frame: &Frame) -> Option<LayoutOutput> {
        let mut output = self.caches.get(id.index())?.latest(input)?;
        output.size = Size {
            width: frame.clamp_width(frame.known.width.unwrap_or(output.size.width)),
            height: frame.clamp_height(frame.known.height.unwrap_or(output.size.height)),
        };
        Some(output)
    }

    /// Fills in the sizes of `frame` that take measuring the content of box
    /// `id` first: limits like `min-h-fit` and those from an aspect ratio.
    #[inline(never)]
    fn apply_measured_sizes(&mut self, id: BoxId, frame: &mut Frame, input: LayoutInput) {
        let replaced = matches!(self.node(id).kind, BoxKind::Image(_));
        if frame.style.has_content_limits() {
            self.resolve_content_widths(id, frame, input);
            if replaced {
                self.resolve_content_heights(id, frame, input);
            }
        }
        if frame.style.aspect_ratio.is_some() {
            self.apply_aspect_ratio(id, frame, input);
        }
        if replaced {
            // Done above: the width of an image depends on its height.
        } else if input.axis != RequestedAxis::Horizontal && frame.known.height.is_some() {
            self.resolve_content_heights(id, frame, input);
        } else if frame.style.min_size.height.is_content() {
            // An automatic height already is the content's, and the minimum
            // wins over a smaller maximum.
            frame.max.height = None;
        }
    }

    fn leaf(&mut self, id: BoxId, frame: &Frame, input: LayoutInput) -> LayoutOutput {
        let size = match &mut self.nodes[id.index()].kind {
            BoxKind::Image(image) => {
                let mut input = input;
                if frame.style.has_content_limits() {
                    input.known_dimensions = frame.known;
                }
                image.size(&frame.style, &input, frame.min, frame.max)
            }
            BoxKind::Text(leaf_index) => {
                let text = &mut self.texts[*leaf_index as usize];
                let inset = frame.inset.horizontal_axis_sum();
                let space = input.available_space.width.limited(inset);
                let preferred = text.width_at(frame.inner().width, space);
                let width = frame.width(preferred);
                let inner = (width - inset).max(0.0);
                let height =
                    if input.axis == RequestedAxis::Horizontal || !frame.needs_content_height() {
                        0.0
                    } else {
                        self.caches.charge(|| text.line_work(inner));
                        text.measure(
                            Size {
                                width: Some(inner),
                                height: None,
                            },
                            Size {
                                width: AvailableSpace::Definite(inner),
                                height: AvailableSpace::MaxContent,
                            },
                        )
                        .height
                    };
                Size {
                    width,
                    height: frame.height(height),
                }
            }
            _ => Size {
                width: frame.width(0.0),
                height: frame.height(0.0),
            },
        };
        let through = input.collapse
            && size.height == 0.0
            && frame.style.display == Display::Block
            && frame.style.overflow != Overflow::Hidden;
        LayoutOutput {
            through,
            ..LayoutOutput::from_outer_size(size)
        }
    }

    fn position_descendants(&mut self, parent: BoxId, candidates: Vec<Candidate>) {
        let layout = self.node(parent).layout;
        let containing = Size {
            width: Some((layout.size.width - layout.border.horizontal_axis_sum()).max(0.0)),
            height: Some((layout.size.height - layout.border.vertical_axis_sum()).max(0.0)),
        };
        for Candidate {
            id,
            origin,
            end: static_end,
        } in candidates
        {
            let style = Rc::clone(&self.node(id).style);
            let margin = style.margin.resolve(containing.width);
            let left = style.inset.left.resolve(containing.width);
            let right = style.inset.right.resolve(containing.width);
            let top = style.inset.top.resolve(containing.height);
            let bottom = style.inset.bottom.resolve(containing.height);
            let stretched =
                |start: Option<f32>, end: Option<f32>, size: Option<f32>, margin: f32| {
                    Some((size? - start? - end? - margin).max(0.0_f32))
                };
            let mut input = LayoutInput::new(containing);
            input.run_mode = RunMode::PerformLayout;
            let specified = style.size.resolve(containing);
            input.known_dimensions = Size {
                width: specified.width.or_else(|| {
                    if style.width_follows_height(containing) {
                        return None;
                    }
                    stretched(left, right, containing.width, margin.horizontal_axis_sum())
                        .map(|width| style.transfer_height_limits(width, containing))
                }),
                height: specified.height.or_else(|| {
                    stretched(top, bottom, containing.height, margin.vertical_axis_sum())
                }),
            };
            if style.aspect_ratio.is_some()
                && specified.height.is_none()
                && input.known_dimensions.width.is_some()
            {
                // The ratio takes precedence over stretching the height.
                input.known_dimensions.height = None;
            }
            // A shrink-to-fit width fits between the set inset (the static
            // position without insets) and the far edge, less the margins
            // (CSS 2.1 §10.3.7).
            if input.known_dimensions.width.is_none()
                && let Some(width) = containing.width
            {
                let (start, end) = match (left, right) {
                    (None, None) if static_end => (0.0, layout.border.left + width - origin.x),
                    (None, None) => (origin.x - layout.border.left, 0.0),
                    _ => (left.unwrap_or(0.0), right.unwrap_or(0.0)),
                };
                let available = width - start - end - margin.horizontal_axis_sum();
                input.available_space.width = AvailableSpace::Definite(available.max(0.0));
            }
            let size = self.compute_child_layout(id, input).size;
            let width = containing.width.unwrap_or(0.0);
            let height = containing.height.unwrap_or(0.0);
            let mut margin = margin;
            let rtl = style.direction == Direction::Rtl;
            // Two auto margins share the room; without room, the start
            // margin is zero (the left one; right to left, the right one).
            let auto_margins =
                |space: f32, start: bool, end: bool, end_first: bool| match (start, end) {
                    (true, true) if end_first && space < 0.0 => (space, 0.0),
                    (true, true) => (space.max(0.0) / 2.0, space - space.max(0.0) / 2.0),
                    (true, false) => (space, 0.0),
                    (false, true) => (0.0, space),
                    _ => (0.0, 0.0),
                };
            if let (Some(left), Some(right)) = (left, right) {
                let free = width - left - right - size.width - margin.horizontal_axis_sum();
                let (a, b) = auto_margins(
                    free,
                    style.margin.left.is_auto(),
                    style.margin.right.is_auto(),
                    rtl,
                );
                margin.left += a;
                margin.right += b;
            }
            if let (Some(top), Some(bottom)) = (top, bottom) {
                let free = height - top - bottom - size.height - margin.vertical_axis_sum();
                let (a, b) = auto_margins(
                    free,
                    style.margin.top.is_auto(),
                    style.margin.bottom.is_auto(),
                    false,
                );
                margin.top += a;
                margin.bottom += b;
            }
            let x = match (left, right) {
                (_, Some(right)) if left.is_none() || rtl => {
                    layout.border.left + width - right - margin.right - size.width
                }
                (Some(left), _) => layout.border.left + left + margin.left,
                _ if static_end => origin.x - margin.right - size.width,
                _ => origin.x + margin.left,
            };
            let y = top
                .map(|top| layout.border.top + top + margin.top)
                .or_else(|| {
                    bottom.map(|bottom| {
                        layout.border.top + height - bottom - margin.bottom - size.height
                    })
                })
                .unwrap_or(origin.y + margin.top);
            self.node_mut(id).layout.location = Point { x, y };
            self.node_mut(parent).extend_hoisted(&[id]);
        }
    }

    fn place_child(
        &mut self,
        id: BoxId,
        origin: Point,
        output: &mut LayoutOutput,
        candidates: &mut Vec<Candidate>,
    ) {
        self.node_mut(id).layout.location = origin;
        translate(&mut output.oof_candidates, origin);
        candidates.append(&mut output.oof_candidates);
    }

    fn intrinsic_width(
        &mut self,
        id: BoxId,
        parent: Size<Option<f32>>,
        width: AvailableSpace,
    ) -> f32 {
        self.compute_child_layout(id, LayoutInput::intrinsic(parent, width))
            .size
            .width
    }
}

/// Leading offset and extra inter-item space for one alignment axis.
fn distribute(mode: Distribute, free: f32, count: usize) -> (f32, f32) {
    match mode {
        Distribute::End => (free, 0.0),
        Distribute::Center => (free / 2.0, 0.0),
        Distribute::SpaceBetween if count > 1 && free > 0.0 => (0.0, free / (count - 1) as f32),
        Distribute::SpaceAround if count > 0 && free > 0.0 => {
            let step = free / count as f32;
            (step / 2.0, step)
        }
        Distribute::SpaceEvenly if count > 0 && free > 0.0 => {
            let step = free / (count + 1) as f32;
            (step, step)
        }
        Distribute::SpaceAround | Distribute::SpaceEvenly => (free / 2.0, 0.0),
        _ => (0.0, 0.0),
    }
}

fn align_offset(mode: Align, free: f32) -> f32 {
    match mode {
        Align::End => free,
        Align::Center => free / 2.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        BOX_MEASUREMENTS, CACHE_BLOCK_LEN, KEPT_MEASUREMENTS, LayoutCaches, LayoutInput,
        LayoutOutput, Measurement, MeasurementCache, Size,
    };

    #[test]
    fn boxes_keep_their_last_measurements() {
        let input = |width: usize| {
            LayoutInput::new(Size {
                width: Some(width as f32),
                height: None,
            })
        };
        for (may_grow, room, kept) in [
            (false, usize::MAX, KEPT_MEASUREMENTS),
            (true, usize::MAX, BOX_MEASUREMENTS),
            (true, KEPT_MEASUREMENTS, 2 * KEPT_MEASUREMENTS),
            (true, 0, KEPT_MEASUREMENTS),
        ] {
            let mut cache = MeasurementCache::new();
            let mut spare = room;
            for width in 0..100 {
                let entry = Measurement::new(input(width), &LayoutOutput::default());
                cache.store(entry, may_grow.then_some(&mut spare));
            }
            assert_eq!(cache.entries.len(), kept);
            assert_eq!(room - spare, kept - KEPT_MEASUREMENTS);
            assert!(cache.get(input(100 - kept)).is_some());
            assert!(cache.get(input(99 - kept)).is_none());
            cache.clear();
            assert!(cache.entries.capacity() <= KEPT_MEASUREMENTS);
        }
    }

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
