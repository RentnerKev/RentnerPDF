//! Flex line collection, flexible length resolution and alignment in logical axes.

use super::baseline::{SharedBaseline, TopRow};
use super::frame::Frame;
use super::*;
use crate::layout::box_style::BoxStyle;
use crate::layout::geometry::Rect;
use crate::style::{FlexDirection, FlexWrap};

#[derive(Clone, Copy)]
struct Axes {
    row: bool,
    reverse: bool,
    cross_reverse: bool,
    /// Whether `flex-*-reverse` turns the main axis and `flex-wrap-reverse`
    /// the cross axis around.
    flipped: [bool; 2],
}

impl Axes {
    fn new(style: &BoxStyle) -> Self {
        let row = matches!(
            style.flex_direction,
            FlexDirection::Row | FlexDirection::RowReverse
        );
        let rtl = style.direction == Direction::Rtl;
        let reverse = matches!(
            style.flex_direction,
            FlexDirection::RowReverse | FlexDirection::ColumnReverse
        );
        Self {
            row,
            reverse: reverse ^ (row && rtl),
            cross_reverse: (style.flex_wrap == FlexWrap::WrapReverse) ^ (!row && rtl),
            flipped: [reverse, style.flex_wrap == FlexWrap::WrapReverse],
        }
    }

    fn main<T: Copy>(self, size: Size<T>) -> T {
        if self.row { size.width } else { size.height }
    }

    fn cross<T: Copy>(self, size: Size<T>) -> T {
        if self.row { size.height } else { size.width }
    }

    fn size<T>(self, main: T, cross: T) -> Size<T> {
        if self.row {
            Size {
                width: main,
                height: cross,
            }
        } else {
            Size {
                width: cross,
                height: main,
            }
        }
    }

    fn sides<T>(self, rect: Rect<T>) -> [T; 4] {
        let (mut start, mut end, mut before, mut after) = if self.row {
            (rect.left, rect.right, rect.top, rect.bottom)
        } else {
            (rect.top, rect.bottom, rect.left, rect.right)
        };
        if self.reverse {
            std::mem::swap(&mut start, &mut end);
        }
        if self.cross_reverse {
            std::mem::swap(&mut before, &mut after);
        }
        [start, end, before, after]
    }
}

struct Item {
    id: BoxId,
    /// Asks the item for its size in the box.
    query: LayoutInput,
    basis: f32,
    min: f32,
    max: f32,
    grow: f32,
    shrink: f32,
    inset: f32,
    margins: [f32; 4],
    auto: [bool; 4],
    align: Align,
    /// Whether the item meets others of its row at their baselines.
    at_baseline: bool,
    stretch: bool,
    main: f32,
    /// The height that an item with an aspect ratio inside has from its
    /// content, in a column without a height.
    natural_height: Option<f32>,
    origin: f32,
    cross: f32,
    frozen: bool,
}

struct FlexLine {
    range: Range<usize>,
    cross: f32,
    baseline: SharedBaseline,
}

impl Item {
    fn outer_main(&self) -> f32 {
        self.main + self.margins[0] + self.margins[1]
    }
    fn outer_cross(&self) -> f32 {
        self.cross + self.margins[2] + self.margins[3]
    }
    /// The distance from the start of the line to the baseline of this item,
    /// laid out as `output`, if the item is at that start.
    fn before_baseline(&self, output: &LayoutOutput, axes: Axes) -> f32 {
        let baseline = output.baseline_or_edge();
        self.margins[2]
            + if axes.cross_reverse {
                output.size.height - baseline
            } else {
                baseline
            }
    }
    /// Whether the content alone sets the height of this column item. Boxes
    /// in the item cannot refer to such a height.
    fn keeps_natural_height(&self) -> bool {
        self.natural_height == Some(self.main)
    }
}

/// Freezes items that violate a minimum or maximum and redistributes the
/// remaining space among the other items (CSS Flexible Box Layout §9.7).
fn flex_lengths(items: &mut [Item], available: f32, gaps: f32) {
    let extra = available - gaps;
    let growing = items.iter().map(Item::outer_main).sum::<f32>() < extra;
    let factor = |item: &Item| if growing { item.grow } else { item.shrink };
    for item in &mut *items {
        item.frozen = factor(item) == 0.0
            || if growing {
                item.basis > item.main
            } else {
                item.basis < item.main
            };
    }
    let remaining = |items: &[Item]| {
        extra
            - items
                .iter()
                .map(|item| {
                    (if item.frozen { item.main } else { item.basis })
                        + item.margins[0]
                        + item.margins[1]
                })
                .sum::<f32>()
    };
    let initial = remaining(items);
    loop {
        let mut factors = 0.0;
        let mut scaled = 0.0;
        for item in items.iter().filter(|item| !item.frozen) {
            factors += factor(item);
            scaled += item.shrink * (item.basis - item.inset).max(0.0);
        }
        if factors <= 0.0 {
            break;
        }
        let mut free = remaining(items);
        if factors < 1.0 && (initial * factors).abs() < free.abs() {
            free = initial * factors;
        }
        let target = |item: &Item| {
            if growing {
                item.basis + free * item.grow / factors
            } else if scaled > 0.0 {
                item.basis - free.abs() * item.shrink * (item.basis - item.inset).max(0.0) / scaled
            } else {
                item.basis
            }
        };
        let mut violation = 0.0;
        for item in items.iter_mut().filter(|item| !item.frozen) {
            let ideal = target(item);
            item.main = ideal.min(item.max).max(item.min);
            violation += item.main - ideal;
        }
        let mut changed = false;
        for item in items.iter_mut().filter(|item| !item.frozen) {
            let difference = item.main - target(item);
            if violation.abs() <= f32::EPSILON || difference * violation > 0.0 {
                item.frozen = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}

/// A size that follows from another one through an aspect ratio, unless it is
/// out of range.
fn finite(size: f32) -> Option<f32> {
    size.is_finite().then_some(size)
}

impl BoxTree {
    /// The width of a column item that follows from the height its line gave
    /// it, through its aspect ratio. Unlike with a height of its own, the
    /// content does not widen it.
    fn width_across(&self, item: &Item) -> Option<f32> {
        let node = self.node(item.id);
        let automatic = node.style.size.width.is_auto() && node.style.size.height.is_auto();
        if !automatic || matches!(node.kind, BoxKind::Image(_)) {
            return None;
        }
        let width = item.main * node.style.aspect_ratio?;
        width.is_finite().then_some(width)
    }

    /// The width that column item `id` would have if its height was automatic,
    /// for limits of the height that depend on the content; nothing if there
    /// are none or the height is automatic.
    fn width_without_height(
        &mut self,
        id: BoxId,
        bounds: &Frame,
        query: LayoutInput,
    ) -> Option<f32> {
        if bounds.known.height.is_none() || !bounds.style.limits_height_to_content() {
            return None;
        }
        let mut style = BoxStyle::clone(&bounds.style);
        style.size.height = Dimension::Auto;
        let mut frame = Frame::new(&Rc::new(style), query);
        self.resolve_content_widths(id, &mut frame, query);
        let style = &frame.style;
        let width = frame.known.width.unwrap_or_else(|| {
            let mut query = query;
            query.own_sizes = OwnSizes::Content;
            query.axis = RequestedAxis::Horizontal;
            query.available_space.width = match style.size.width {
                Dimension::MinContent => AvailableSpace::MinContent,
                Dimension::MaxContent => AvailableSpace::MaxContent,
                _ => query.available_space.width,
            };
            let width = self.compute_child_layout(id, query).size.width;
            style.limit_through_ratio(width, query.parent_size)
        });
        Some(frame.clamp_width(width))
    }

    /// Asks column item `id`, whose size is in `query`, for that size. Its
    /// height is within its limits already; those from the content would
    /// follow from the stretched width now, through the aspect ratio.
    fn settle_ratio_height(&mut self, id: BoxId, query: &mut LayoutInput) {
        let node = self.node(id);
        if node.style.aspect_ratio.is_none()
            || !node.style.limits_height_to_content()
            || matches!(node.kind, BoxKind::Image(_))
            || query.known_dimensions.height.is_none()
        {
            return;
        }
        let mut bounds = Frame::new(&node.style, *query);
        self.resolve_content_widths(id, &mut bounds, *query);
        query.known_dimensions.width = bounds.known.width;
        query.own_sizes = OwnSizes::Content;
    }

    /// Whether a box in `id`, but not that box itself, has an aspect ratio.
    fn holds_ratio_inside(&self, id: BoxId) -> bool {
        let node = self.node(id);
        node.holds_ratio && node.style.aspect_ratio.is_none()
    }

    /// The height that a row with `style` and the inner size `parent` gives
    /// item `id` before its width is known, because it has only one line.
    /// Only an aspect ratio, of the item or in it, can turn that height into
    /// a width; other items get none.
    fn height_across(&self, id: BoxId, style: &BoxStyle, parent: Size<Option<f32>>) -> Option<f32> {
        let node = self.node(id);
        if !node.holds_ratio {
            return None;
        }
        let item = &node.style;
        let stretches = Axes::new(style).row
            && style.flex_wrap == FlexWrap::NoWrap
            && item.align(style) == Align::Stretch
            && item.size.height.is_auto()
            && !(item.margin.top.is_auto() || item.margin.bottom.is_auto());
        let margins = item.margin.resolve(parent.width).vertical_axis_sum();
        let height = parent.height.filter(|_| stretches)?;
        Some((height - margins).max(0.0))
    }

    pub(super) fn flex_layout(
        &mut self,
        id: BoxId,
        frame: &Frame,
        input: LayoutInput,
    ) -> LayoutOutput {
        let style = &frame.style;
        let axes = Axes::new(style);
        let [main_flipped, cross_flipped] = axes.flipped;
        let children = self.node(id).children.clone();
        let mut parent = frame.inner();
        let width_mode = input
            .available_space
            .width
            .limited(frame.inset.horizontal_axis_sum());
        let wrap = style.flex_wrap != FlexWrap::NoWrap;
        if parent.width.is_none() {
            let extent = |tree: &mut Self, mode| {
                let mut sum = 0.0_f32;
                let mut peak = 0.0_f32;
                let mut count = 0usize;
                for &child in &children {
                    let node = tree.node(child);
                    if node.is_out_of_flow() || node.is_hidden() {
                        continue;
                    }
                    let margin = node.style.margin.resolve(None).horizontal_axis_sum();
                    let mut query = LayoutInput::intrinsic(parent, mode);
                    query.known_dimensions.height = tree.height_across(child, style, parent);
                    let width = tree.compute_child_layout(child, query).size.width + margin;
                    sum += width;
                    peak = peak.max(width);
                    count += 1;
                }
                if axes.row && !(wrap && mode.is_minimum()) {
                    sum + (count.saturating_sub(1) as f32)
                        * style.gap.width.resolve(None).unwrap_or(0.0)
                } else {
                    peak
                }
            };
            let natural = match width_mode {
                AvailableSpace::Definite(available) => extent(self, AvailableSpace::MaxContent)
                    .min(available)
                    .max(extent(self, AvailableSpace::MinContent)),
                mode => extent(self, mode),
            };
            parent.width = Some(frame.width(natural) - frame.inset.horizontal_axis_sum());
        }
        let width = parent.width.unwrap_or(0.0);
        if input.axis == RequestedAxis::Horizontal {
            return LayoutOutput::from_outer_size(Size {
                width: frame.width(width),
                height: 0.0,
            });
        }
        let gap = Size {
            width: style
                .gap
                .width
                .resolve(parent.width)
                .unwrap_or(0.0)
                .max(0.0),
            height: style
                .gap
                .height
                .resolve(parent.height)
                .unwrap_or(0.0)
                .max(0.0),
        };
        let main_gap = axes.main(gap);
        let cross_gap = axes.cross(gap);
        let mut items = Vec::with_capacity(children.len());
        let mut absolute = Vec::new();
        for &child in &children {
            let node = self.node(child);
            if node.is_hidden() {
                continue;
            }
            if node.is_out_of_flow() {
                if input.place() {
                    absolute.push(child);
                }
                continue;
            }
            let properties = Rc::clone(&node.style);
            let replaced = matches!(node.kind, BoxKind::Image(_));
            let mut bounds = Frame::new(&properties, LayoutInput::new(parent));
            // In a row, the line sets the width of an item, not its content.
            let in_box = if axes.row {
                LayoutInput::new(parent)
            } else {
                LayoutInput::item(parent, bounds.margin)
            };
            if properties.has_content_limits() {
                self.resolve_content_widths(child, &mut bounds, in_box);
            }
            let inset = if axes.row {
                bounds.inset.horizontal_axis_sum()
            } else {
                bounds.inset.vertical_axis_sum()
            };
            let margins = axes.sides(bounds.margin);
            let auto = axes.sides(properties.margin.map(Dimension::is_auto));
            let align = properties.align(style);
            let stretch = align == Align::Stretch
                && axes.cross(properties.size).is_auto()
                && !auto[2]
                && !auto[3];
            // With an aspect ratio, the size on the cross axis sets the one
            // on the main axis.
            let across = self.height_across(child, style, parent);
            let ratio = properties.aspect_ratio.filter(|_| !replaced);
            let mut transferred = ratio
                .filter(|_| axes.row)
                .zip(across.or(bounds.known.height))
                .map(|(ratio, height)| finite(bounds.clamp_height(height) * ratio).unwrap_or(0.0));
            // A width from the content (`w-fit`) is then that size.
            let specified = axes
                .main(properties.size.resolve(parent))
                .or(transferred.filter(|_| properties.size.width.is_content()));
            let basis = properties
                .flex_basis
                .resolve(axes.main(parent))
                .or(specified);
            let mut query = in_box;
            // Items of a column that wraps stretch to their line, which is not
            // known yet.
            if !axes.row && stretch && !(wrap && ratio.is_some()) {
                query.known_dimensions.width = Some((width - margins[2] - margins[3]).max(0.0));
            }
            let item = query;
            // In a column, that is the width.
            if properties.aspect_ratio.is_some() && !axes.row {
                let width = query.known_dimensions.width.or(bounds.known.width);
                let width = width.unwrap_or_else(|| {
                    let query = LayoutInput {
                        axis: RequestedAxis::Horizontal,
                        ..query
                    };
                    self.compute_child_layout(child, query).size.width
                });
                query.known_dimensions.width = Some(width);
                transferred = ratio.and_then(|ratio| finite(bounds.clamp_width(width) / ratio));
            }
            if !axes.row {
                let height = ratio.and_then(|ratio| {
                    let width = self.width_without_height(child, &bounds, item)?;
                    finite(width / ratio)
                });
                match height {
                    Some(height) => bounds.limit_height_to_content(height),
                    None => self.resolve_content_heights(child, &mut bounds, query),
                }
            }
            let mut natural_height = None;
            let basis = basis
                .unwrap_or_else(|| {
                    if axes.row {
                        let mode = if properties.flex_basis == Dimension::MinContent {
                            AvailableSpace::MinContent
                        } else {
                            AvailableSpace::MaxContent
                        };
                        let mut query = LayoutInput::intrinsic(parent, mode);
                        query.known_dimensions.height = across;
                        self.compute_child_layout(child, query).size.width
                    } else if let Some(height) = transferred {
                        // Taller content counts as the minimum.
                        height
                    } else {
                        let height = self.compute_child_layout(child, query).size.height;
                        natural_height = Some(height);
                        height
                    }
                })
                .max(inset);
            let minimum = axes
                .main(bounds.min)
                .unwrap_or_else(|| {
                    if properties.overflow == Overflow::Hidden {
                        return inset;
                    }
                    let content = if axes.row {
                        let node = self.node(child);
                        if let Some(text) = self.text(child) {
                            text.width_at(None, AvailableSpace::MinContent) + inset
                        } else if node.children.is_empty() && !replaced {
                            inset
                        } else {
                            let mut query =
                                LayoutInput::intrinsic(parent, AvailableSpace::MinContent);
                            query.own_sizes = OwnSizes::Limits;
                            query.known_dimensions.height = across;
                            self.compute_child_layout(child, query).size.width
                        }
                    } else if properties.aspect_ratio.is_some() {
                        let query = LayoutInput {
                            own_sizes: OwnSizes::Limits,
                            ..query
                        };
                        self.compute_child_layout(child, query).size.height
                    } else {
                        *natural_height.get_or_insert_with(|| {
                            self.compute_child_layout(child, query).size.height
                        })
                    };
                    // The size that follows from the cross axis counts as
                    // content as well (Flexbox §4.5).
                    let content = match ratio {
                        Some(ratio) => {
                            let content = content.max(transferred.unwrap_or(0.0));
                            if axes.row {
                                properties.limit_through_ratio(content, parent)
                            } else {
                                bounds.limit_height_through_ratio(content, ratio)
                            }
                        }
                        None => content,
                    };
                    content.min(specified.unwrap_or(f32::INFINITY))
                })
                .max(inset);
            let maximum = axes.main(bounds.max).unwrap_or(f32::INFINITY).max(inset);
            let min = if axes.main(bounds.min).is_some() {
                minimum
            } else {
                minimum.min(maximum)
            };
            items.push(Item {
                id: child,
                query: in_box,
                basis,
                min,
                max: maximum,
                grow: properties.flex_grow,
                shrink: properties.flex_shrink,
                inset,
                margins,
                auto,
                align,
                at_baseline: axes.row && properties.is_at_baseline(style),
                stretch,
                main: basis.min(maximum).max(min),
                natural_height: natural_height
                    .filter(|_| parent.height.is_none() && self.holds_ratio_inside(child)),
                origin: 0.0,
                cross: 0.0,
                frozen: false,
            });
        }
        let sum: f32 = items.iter().map(Item::outer_main).sum::<f32>()
            + main_gap * items.len().saturating_sub(1) as f32;
        let main = if axes.row {
            width
        } else {
            frame.height(sum) - frame.inset.vertical_axis_sum()
        };
        let mut lines = Vec::new();
        let mut start = 0;
        let mut line_length = 0.0;
        for (index, item) in items.iter().enumerate() {
            // Within `EPSILON`, an item still fits: three `w-1/3` items sum
            // to a hair over the line in `f32`.
            if index > start
                && wrap
                && line_length + main_gap + item.outer_main() > main + super::super::flow::EPSILON
            {
                lines.push(FlexLine {
                    range: start..index,
                    cross: 0.0,
                    baseline: SharedBaseline::default(),
                });
                start = index;
                line_length = 0.0;
            }
            line_length += item.outer_main() + if index > start { main_gap } else { 0.0 };
        }
        if start < items.len() {
            lines.push(FlexLine {
                range: start..items.len(),
                cross: 0.0,
                baseline: SharedBaseline::default(),
            });
        }
        for line in &mut lines {
            let children = &mut items[line.range.clone()];
            flex_lengths(
                children,
                main,
                main_gap * children.len().saturating_sub(1) as f32,
            );
            for item in children {
                let mut measure = item.query;
                measure.known_dimensions = axes.size(Some(item.main), None);
                if item.keeps_natural_height() {
                    measure.known_dimensions.height = None;
                }
                if !axes.row && !wrap && item.stretch {
                    measure.known_dimensions.width =
                        Some((width - item.margins[2] - item.margins[3]).max(0.0));
                } else if !axes.row && !item.stretch {
                    measure.known_dimensions.width = self.width_across(item);
                }
                if item.at_baseline {
                    measure.run_mode = RunMode::FindBaseline;
                }
                let measured = self.compute_child_layout(item.id, measure);
                item.cross = axes.cross(measured.size);
                line.cross = line.cross.max(item.outer_cross());
                if item.at_baseline {
                    let position = item.before_baseline(&measured, axes);
                    line.baseline.add(position, item.outer_cross());
                }
            }
            line.cross = line.cross.max(line.baseline.extent());
        }
        let natural_cross = lines.iter().map(|line| line.cross).sum::<f32>()
            + cross_gap * lines.len().saturating_sub(1) as f32;
        let cross = if axes.row {
            frame.height(natural_cross) - frame.inset.vertical_axis_sum()
        } else {
            width
        };
        if !wrap && let Some(line) = lines.first_mut() {
            line.cross = cross;
        } else if matches!(
            style.align_content,
            Distribute::Normal | Distribute::Stretch
        ) && natural_cross < cross
        {
            let extra = (cross - natural_cross) / lines.len().max(1) as f32;
            for line in &mut lines {
                line.cross += extra;
            }
        }
        let size = axes.size(main, cross);
        let mut output = LayoutOutput::from_outer_size(Size {
            width: frame.width(size.width),
            height: frame.height(size.height),
        });
        if !input.needs_positions() {
            return output;
        }
        let line_sum = lines.iter().map(|line| line.cross).sum::<f32>()
            + cross_gap * lines.len().saturating_sub(1) as f32;
        let (mut line_start, between_lines) = distribute(
            style.align_content,
            cross - line_sum,
            lines.len(),
            cross_flipped,
        );
        let mut top_row = TopRow::default();
        let top_line = if cross_flipped {
            lines.len().saturating_sub(1)
        } else {
            0
        };
        for (index, line) in lines.into_iter().enumerate() {
            let group = &mut items[line.range.clone()];
            let free = main
                - (group.iter().map(Item::outer_main).sum::<f32>()
                    + main_gap * group.len().saturating_sub(1) as f32);
            let autos: usize = group
                .iter()
                .map(|i| usize::from(i.auto[0]) + usize::from(i.auto[1]))
                .sum();
            let auto_size = if autos > 0 {
                free.max(0.0) / autos as f32
            } else {
                0.0
            };
            let remaining = if auto_size > 0.0 { 0.0 } else { free };
            let (leading, between) =
                distribute(style.justify_content, remaining, group.len(), main_flipped);
            let mut cursor = if axes.reverse {
                remaining - leading - between * group.len().saturating_sub(1) as f32
            } else {
                leading
            };
            // Accumulate physical positions in painting coordinates. Reading
            // these positions in source order keeps absolute descendants ordered.
            let (first, last) = if axes.reverse { (1, 0) } else { (0, 1) };
            let mut advance = |item: &mut Item| {
                cursor += item.margins[first] + if item.auto[first] { auto_size } else { 0.0 };
                item.origin = cursor;
                cursor += item.main
                    + item.margins[last]
                    + if item.auto[last] { auto_size } else { 0.0 }
                    + main_gap
                    + between;
            };
            if axes.reverse {
                group.iter_mut().rev().for_each(advance);
            } else {
                group.iter_mut().for_each(&mut advance);
            }
            for item in group {
                let [_, _, before, after] = item.margins;
                let natural = if item.stretch {
                    (line.cross - before - after).max(0.0)
                } else {
                    item.cross
                };
                let mut query = item.query;
                query.run_mode = input.run_mode;
                query.known_dimensions = axes.size(Some(item.main), Some(natural));
                if item.keeps_natural_height()
                    || axes.row && !item.stretch && self.holds_ratio_inside(item.id)
                {
                    query.known_dimensions.height = None;
                }
                if !axes.row {
                    self.settle_ratio_height(item.id, &mut query);
                }
                let mut result = self.compute_child_layout(item.id, query);
                let actual = axes.cross(result.size);
                let space = line.cross - actual - before - after;
                let offset = if item.auto[2] || item.auto[3] {
                    if item.auto[2] {
                        space.max(0.0) / if item.auto[3] { 2.0 } else { 1.0 }
                    } else {
                        0.0
                    }
                } else if item.at_baseline {
                    line.baseline.position() - item.before_baseline(&result, axes)
                } else {
                    align_offset(item.align, space, cross_flipped)
                };
                let cross_pos = line_start + before + offset;
                let physical = axes.size(
                    item.origin,
                    if axes.cross_reverse {
                        cross - cross_pos - actual
                    } else {
                        cross_pos
                    },
                );
                let origin = Point {
                    x: frame.inset.left + physical.width,
                    y: frame.inset.top + physical.height,
                };
                if index == top_line {
                    let baseline = origin.y + result.baseline_or_edge();
                    top_row.add(baseline, item.at_baseline, main_flipped);
                }
                self.place_child(item.id, origin, &mut result, &mut output.oof_candidates);
            }
            line_start += line.cross + cross_gap + between_lines;
        }
        output.baseline = top_row.baseline();
        for child in absolute {
            let properties = &self.node(child).style;
            let mut query = LayoutInput::new(parent);
            query.parent_size = size.map(Some);
            let align = properties.align(style);
            let measured = self.compute_child_layout(child, query).size;
            let free_main = main - axes.main(measured);
            let free_cross = cross - axes.cross(measured);
            let (start, _) = distribute(style.justify_content, free_main, 1, main_flipped);
            let offset = align_offset(align, free_cross, cross_flipped);
            let origin = axes.size(
                if axes.reverse {
                    free_main - start
                } else {
                    start
                },
                if axes.cross_reverse {
                    free_cross - offset
                } else {
                    offset
                },
            );
            output.oof_candidates.push(Candidate {
                id: child,
                origin: Point {
                    x: frame.inset.left + origin.width,
                    y: frame.inset.top + origin.height,
                },
                end: false,
            });
        }
        output
    }
}
