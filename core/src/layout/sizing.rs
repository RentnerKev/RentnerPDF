//! Sizes the unfragmented box tree. Page templates and running regions
//! share the same measurement and layout entry point.

mod aspect_ratio;
mod baseline;
mod block;
pub(super) mod cache;
mod content_limits;
mod flex;
mod frame;
mod grid;

use std::ops::Range;
use std::rc::Rc;

pub(super) use cache::LayoutCaches;
use cache::{GRID_WEIGHT, Measurement};
use frame::Frame;

use super::box_style::{Dimension, Display};
use super::geometry::{
    AvailableSpace, Candidate, Layout, LayoutInput, LayoutOutput, OwnSizes, Point, RequestedAxis,
    RunMode, Size, translate,
};
use super::table::compute_table_layout;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::style::{Align, Direction, Distribute, Overflow};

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
        // `resolve_content_widths`. The content of an image has one width,
        // whatever it is called.
        if frame.known.width.is_none()
            && input.own_sizes == OwnSizes::All
            && !(self.has_content_sizes && frame.style.has_fitting_limits())
            && !matches!(self.node(id).kind, BoxKind::Image(_))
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
        if frame.style.overflow == Overflow::Hidden {
            // Nothing outside of the box shows.
            let height = output.size.height;
            output.baseline = output.baseline.map(|first| first.clamp(0.0, height));
        }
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
            if self.contains_positioned(id) {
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
        let mut baseline = None;
        let size = match &mut self.nodes[id.index()].kind {
            BoxKind::Image(image) => {
                let mut input = input;
                if frame.style.has_content_limits() && !image.is_compressed(&frame.style, &input) {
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
                if self.has_baselines && input.needs_positions() {
                    let first = text.first_baseline(inner);
                    baseline = first.map(|first| frame.inset.top + first);
                }
                Size {
                    width,
                    height: frame.height(height),
                }
            }
            BoxKind::Field(field) => {
                let space = input.available_space.width;
                let space = space.limited(frame.inset.horizontal_axis_sum());
                let content = match space.definite() {
                    Some(space) => space.clamp(field.min_width, field.width),
                    None if space.is_minimum() => field.min_width,
                    None => field.width,
                };
                let height = frame.height(field.height);
                let mut top = frame.inset.top;
                if field.is_centered {
                    top += (height - frame.inset.vertical_axis_sum() - field.height) / 2.0;
                }
                baseline = field.baseline.map(|line| top + line);
                Size {
                    width: frame.width(content),
                    height,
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
            baseline,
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

/// Leading offset and extra inter-item space for one alignment axis, which
/// `reversed` says runs against the box.
fn distribute(mode: Distribute, free: f32, count: usize, reversed: bool) -> (f32, f32) {
    match mode {
        Distribute::At(alignment) => (alignment.offset(free, reversed), 0.0),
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

fn align_offset(mode: Align, free: f32, reversed: bool) -> f32 {
    match mode {
        Align::At(alignment) => alignment.offset(free, reversed),
        Align::Auto | Align::Baseline | Align::Stretch => 0.0,
    }
}

#[cfg(test)]
mod tests;
