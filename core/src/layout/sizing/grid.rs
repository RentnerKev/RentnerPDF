//! Row-major grid placement and track sizing for explicit and implicit tracks.

use std::collections::BTreeMap;

use super::baseline::{SharedBaseline, TopRow};
use super::frame::Frame;
use super::*;
use crate::layout::box_style::BoxStyle;
use crate::layout::flow::EPSILON;
use crate::style::{GridLine, Track, TrackBreadth};

#[derive(Clone, Copy)]
struct Placement {
    start: Option<i64>,
    span: i64,
}

impl Placement {
    fn new([start, end]: [GridLine; 2], explicit: usize) -> Self {
        let line = |value| match value {
            GridLine::Line(n) if n < 0 => Some(explicit as i64 + i64::from(n) + 1),
            GridLine::Line(n) => Some(i64::from(n) - 1),
            _ => None,
        };
        let span = match (start, end) {
            (GridLine::Span(n), _) | (_, GridLine::Span(n)) => i64::from(n.max(1)),
            _ => 1,
        };
        match (line(start), line(end)) {
            (Some(a), Some(b)) => Self {
                start: Some(a.min(b)),
                span: (a - b).abs().max(1),
            },
            (start, end) => Self {
                start: start.or_else(|| end.map(|end| end - span)),
                span,
            },
        }
    }
}

struct GridItem {
    id: BoxId,
    column: Placement,
    row: Placement,
    x: i64,
    y: i64,
}

#[derive(Default)]
struct Occupancy {
    rows: BTreeMap<i64, Vec<Range<i64>>>,
    spanning: Vec<(Range<i64>, Range<i64>)>,
}

impl Occupancy {
    fn insert(&mut self, item: &GridItem) {
        let columns = item.x..item.x + item.column.span;
        if item.row.span == 1 {
            let row = self.rows.entry(item.y).or_default();
            if let Some(last) = row.last_mut()
                && last.end == columns.start
            {
                last.end = columns.end;
            } else {
                row.push(columns);
            }
        } else {
            self.spanning
                .push((item.y..item.y + item.row.span, columns));
        }
    }

    /// The end of an occupied area overlapping this trial placement. The
    /// sparse intervals also represent very large spans without a cell matrix.
    fn collision(&self, x: i64, y: i64, item: &GridItem) -> Option<(i64, i64)> {
        let end = x + item.column.span;
        let bottom = y + item.row.span;
        for (row, intervals) in self.rows.range(y..bottom) {
            if let Some(hit) = intervals.iter().find(|r| r.start < end && r.end > x) {
                return Some((hit.end, row + 1));
            }
        }
        self.spanning
            .iter()
            .find(|(r, c)| r.start < bottom && r.end > y && c.start < end && c.end > x)
            .map(|(r, c)| (c.end, r.end))
    }
}

fn place(items: &mut [GridItem], columns: usize, rows: usize) -> (Range<i64>, Range<i64>) {
    let first_column = items
        .iter()
        .filter_map(|i| i.column.start)
        .fold(0, i64::min);
    let first_row = items.iter().filter_map(|i| i.row.start).fold(0, i64::min);
    let mut end_column = columns as i64;
    let mut occupied = Occupancy::default();
    for item in &mut *items {
        if let Some(x) = item.column.start {
            end_column = end_column.max(x + item.column.span);
        }
        if let (Some(x), Some(y)) = (item.column.start, item.row.start) {
            item.x = x;
            item.y = y;
            occupied.insert(item);
        }
    }
    let mut next_by_row = BTreeMap::new();
    for item in items
        .iter_mut()
        .filter(|i| i.row.start.is_some() && i.column.start.is_none())
    {
        item.y = item.row.start.unwrap_or(first_row);
        item.x = *next_by_row.get(&item.y).unwrap_or(&first_column);
        while let Some((end, _)) = occupied.collision(item.x, item.y, item) {
            item.x = end;
        }
        occupied.insert(item);
        next_by_row.insert(item.y, item.x + item.column.span);
        end_column = end_column.max(item.x + item.column.span);
    }
    for item in items.iter().filter(|i| i.column.start.is_none()) {
        end_column = end_column.max(first_column + item.column.span);
    }
    let mut x = first_column;
    let mut y = first_row;
    for item in items.iter_mut().filter(|i| i.row.start.is_none()) {
        if let Some(fixed) = item.column.start {
            if fixed < x {
                y += 1;
            }
            x = fixed;
            while let Some((_, bottom)) = occupied.collision(x, y, item) {
                y = bottom;
            }
        } else {
            loop {
                if x + item.column.span > end_column {
                    x = first_column;
                    y += 1;
                }
                if let Some((right, _)) = occupied.collision(x, y, item) {
                    x = right;
                } else {
                    break;
                }
            }
        }
        item.x = x;
        item.y = y;
        occupied.insert(item);
    }
    let end_row = items
        .iter()
        .map(|i| i.y + i.row.span)
        .fold(rows as i64, i64::max);
    (first_column..end_column, first_row..end_row)
}

#[derive(Clone)]
struct TrackRun {
    count: f32,
    min: TrackBreadth,
    max: TrackBreadth,
    fixed_min: bool,
    base: f32,
    preferred: f32,
    cap: f32,
    fraction: f32,
}

#[derive(Clone)]
struct Tracks {
    /// Implicit tracks with identical contributors share one run even when
    /// large line numbers leave thousands of empty tracks.
    lines: Vec<i64>,
    runs: Vec<TrackRun>,
    gap: f32,
    extent: f32,
    /// The tracks and gaps alone, without the space of the grid they leave.
    used: f32,
    origins: Vec<f32>,
}

impl Tracks {
    fn new(
        template: &[Track],
        bounds: Range<i64>,
        spans: impl Iterator<Item = (i64, i64)>,
        basis: Option<f32>,
        font: f32,
        gap: f32,
    ) -> Self {
        let mut lines: Vec<_> = (0..=template.len() as i64).collect();
        lines.extend([bounds.start, bounds.end]);
        for (start, span) in spans {
            lines.extend([start, start + span]);
        }
        lines.sort_unstable();
        lines.dedup();
        let fixed = |breadth| match breadth {
            TrackBreadth::Length(length) if length.percent == 0.0 || basis.is_some() => {
                Some(length.resolve(basis.unwrap_or(0.0), font).max(0.0))
            }
            _ => None,
        };
        let runs = lines
            .windows(2)
            .map(|pair| {
                let track = usize::try_from(pair[0]).ok().and_then(|i| template.get(i));
                let (min, max) = match track {
                    Some(Track::Breadth(breadth @ TrackBreadth::Fr(_))) => {
                        (TrackBreadth::Auto, *breadth)
                    }
                    Some(Track::Breadth(breadth)) => (*breadth, *breadth),
                    Some(Track::MinMax(min, max)) => (*min, *max),
                    None => (TrackBreadth::Auto, TrackBreadth::Auto),
                };
                let floor = fixed(min);
                let cap = fixed(max).map_or(f32::INFINITY, |limit| limit.max(floor.unwrap_or(0.0)));
                TrackRun {
                    count: (pair[1] - pair[0]) as f32,
                    min,
                    max,
                    fixed_min: floor.is_some(),
                    base: floor.unwrap_or(0.0),
                    preferred: fixed(max).unwrap_or(floor.unwrap_or(0.0)).min(cap),
                    cap,
                    fraction: if let TrackBreadth::Fr(fr) = max {
                        fr
                    } else {
                        0.0
                    },
                }
            })
            .collect();
        Self {
            lines,
            runs,
            gap,
            extent: 0.0,
            used: 0.0,
            origins: Vec::new(),
        }
    }

    fn index(&self, line: i64) -> usize {
        self.lines.partition_point(|&value| value < line)
    }

    /// Grows the tracks an item spans to fit it: `minimum` for `auto`
    /// minimums, `min` and `max` (its min- and max-content contributions)
    /// for the content-sized ones.
    fn contribute(&mut self, start: i64, span: i64, minimum: f32, min: f32, max: f32) {
        let range = self.index(start)..self.index(start + span);
        let tracks = &mut self.runs[range];
        let gaps = self.gap * (span - 1) as f32;
        let current: f32 = tracks.iter().map(|t| t.base * t.count).sum();
        let eligible: f32 = tracks
            .iter()
            .filter(|t| !t.fixed_min)
            .map(|t| t.count)
            .sum();
        let flexible_span = span > 1 && tracks.iter().any(|t| t.fraction > 0.0);
        for track in &mut *tracks {
            if !track.fixed_min && eligible > 0.0 {
                let contribution = match track.min {
                    TrackBreadth::MaxContent => max,
                    TrackBreadth::Auto if flexible_span => 0.0,
                    TrackBreadth::Auto => minimum,
                    _ => min,
                };
                track.base += ((contribution - current - gaps) / eligible).max(0.0);
            }
            track.preferred = track.preferred.max(track.base);
        }
        let current: f32 = tracks.iter().map(|t| t.preferred * t.count).sum();
        let eligible: f32 = tracks
            .iter()
            .filter(|t| t.cap.is_infinite())
            .map(|t| t.count)
            .sum();
        if eligible > 0.0 {
            for track in tracks.iter_mut().filter(|t| t.cap.is_infinite()) {
                let contribution = if track.max == TrackBreadth::MinContent {
                    min
                } else {
                    max
                };
                track.preferred += ((contribution - current - gaps) / eligible).max(0.0);
            }
        }
    }

    fn resolve(&mut self, available: AvailableSpace, alignment: Distribute) {
        let count =
            self.lines.last().copied().unwrap_or(0) - self.lines.first().copied().unwrap_or(0);
        let gaps = (count - 1).max(0) as f32 * self.gap;
        let definite = available.definite();
        let base_sum = self.runs.iter().map(|t| t.base * t.count).sum::<f32>();
        let mut free = definite.map_or(f32::INFINITY, |value| (value - gaps - base_sum).max(0.0));
        if !available.is_minimum() {
            // Grow non-flexible tracks evenly until they meet their individual
            // growth limits. Only the remaining space is available to fr tracks.
            loop {
                let growing: f32 = self
                    .runs
                    .iter()
                    .filter(|t| t.fraction == 0.0 && t.preferred > t.base)
                    .map(|t| t.count)
                    .sum();
                if free <= 0.0 || growing == 0.0 {
                    break;
                }
                let share = free / growing;
                let mut consumed = 0.0;
                for track in self
                    .runs
                    .iter_mut()
                    .filter(|t| t.fraction == 0.0 && t.preferred > t.base)
                {
                    let before = track.base;
                    track.base = (track.base + share).min(track.preferred);
                    consumed += (track.base - before) * track.count;
                }
                if consumed == 0.0 {
                    break;
                }
                free -= consumed;
            }
            let mut space = definite.map(|v| {
                v - gaps
                    - self
                        .runs
                        .iter()
                        .filter(|t| t.fraction == 0.0)
                        .map(|t| t.base * t.count)
                        .sum::<f32>()
            });
            let unit = if let Some(mut space) = space.take() {
                let mut fractions: f32 = self.runs.iter().map(|t| t.fraction * t.count).sum();
                let mut ordered: Vec<_> = self.runs.iter().filter(|t| t.fraction > 0.0).collect();
                ordered.sort_by(|a, b| (b.base / b.fraction).total_cmp(&(a.base / a.fraction)));
                for t in ordered {
                    if t.base <= t.fraction * space / fractions.max(1.0) {
                        break;
                    }
                    fractions -= t.fraction * t.count;
                    space -= t.base * t.count;
                }
                space / fractions.max(1.0)
            } else {
                self.runs
                    .iter()
                    .filter(|t| t.fraction > 0.0)
                    .map(|t| t.preferred / t.fraction.max(1.0))
                    .fold(0.0_f32, f32::max)
            };
            for track in &mut self.runs {
                track.base = track.base.max(unit * track.fraction);
            }
        }
        let used = self.runs.iter().map(|t| t.base * t.count).sum::<f32>() + gaps;
        let rest = definite.map_or(0.0, |v| v - used);
        let (mut leading, mut extra) = distribute(alignment, rest, count as usize, false);
        let autos: f32 = self
            .runs
            .iter()
            .filter(|t| t.max == TrackBreadth::Auto)
            .map(|t| t.count)
            .sum();
        if rest > 0.0
            && autos > 0.0
            && matches!(alignment, Distribute::Normal | Distribute::Stretch)
        {
            for t in self.runs.iter_mut().filter(|t| t.max == TrackBreadth::Auto) {
                t.base += rest / autos;
            }
            leading = 0.0;
            extra = 0.0;
        }
        self.gap += extra;
        self.origins.clear();
        let mut offset = leading;
        self.origins.push(offset);
        for track in &self.runs {
            offset += (track.base + self.gap) * track.count;
            self.origins.push(offset);
        }
        self.used = used;
        self.extent = definite.unwrap_or(used);
    }

    /// Whether the content can change the tracks. In a grid with a `known`
    /// size, `minmax(0, 1fr)` only depends on that.
    fn follow_content(&self, known: bool) -> bool {
        self.runs
            .iter()
            .any(|t| !t.fixed_min || t.cap.is_infinite() && !(known && t.fraction > 0.0))
    }

    fn area(&self, start: i64, span: i64) -> (f32, f32) {
        let origin = self.origins[self.index(start)];
        let end = self.origins[self.index(start + span)];
        (origin, (end - self.gap - origin).max(0.0))
    }
}

/// Whether an item with `style` stretches to the height of its row in `grid`.
fn fills_row(style: &BoxStyle, grid: &BoxStyle) -> bool {
    style.size.height.is_auto()
        && style.align(grid) == Align::Stretch
        && !(style.margin.top.is_auto() || style.margin.bottom.is_auto())
}

impl BoxTree {
    /// Whether the height of its row can set the width of item `id`: through
    /// an aspect ratio, its own or that of a box in it.
    fn takes_width_from_row(&self, id: BoxId, grid: &BoxStyle) -> bool {
        let node = self.node(id);
        let style = &node.style;
        node.holds_ratio
            && !matches!(node.kind, BoxKind::Image(_))
            && style.size.width.resolve(None).is_none()
            && (style.is_percentage_tall() || fills_row(style, grid))
    }

    /// Adds the widths that `items` need to `columns`. With `rows`, items
    /// that take their width from the row do so.
    fn contribute_widths(
        &mut self,
        columns: &mut Tracks,
        items: &[&GridItem],
        grid: &BoxStyle,
        inner: Size<Option<f32>>,
        smallest: AvailableSpace,
        rows: Option<&Tracks>,
    ) {
        // The only row is at least as tall as the grid. The height of other
        // rows is not known before the columns.
        let grid_height = inner
            .height
            .filter(|_| self.has_content_sizes && items.iter().all(|i| i.y == items[0].y));
        for i in items {
            let margins = self.node(i.id).style.margin.resolve(inner.width);
            let margin = margins.horizontal_axis_sum();
            let mut parent = inner;
            let mut height = None;
            let mut smallest = smallest;
            let node = self.node(i.id);
            if matches!(node.kind, BoxKind::Image(_)) {
                // The width of the columns is not known yet, so that of a
                // picture in percent of them is automatic.
                parent.width = None;
                // Columns do not shrink a picture that asks for its whole
                // width.
                if node.style.size.width == Dimension::MaxContent {
                    smallest = AvailableSpace::MaxContent;
                }
            }
            if self.takes_width_from_row(i.id, grid) {
                let row = rows.map(|rows| rows.area(i.y, i.row.span).1);
                parent.height = row.or(grid_height);
                height = row
                    .filter(|_| fills_row(&self.node(i.id).style, grid))
                    .map(|row| (row - margins.vertical_axis_sum()).max(0.0));
            }
            let mut width = |mode| {
                let mut query = LayoutInput::intrinsic(parent, mode);
                query.known_dimensions.height = height;
                self.compute_child_layout(i.id, query).size.width + margin
            };
            let min = width(smallest);
            let max = width(AvailableSpace::MaxContent);
            // An item that hides its overflow has no content-based minimum
            // (CSS Grid §6.6), so `truncate` text lets a `1fr` column shrink.
            // Neither has one that holds an aspect ratio and has a minimum of
            // its own (`min-w-0`), unless its width is a length.
            let node = self.node(i.id);
            let own_minimum = node.holds_ratio
                && !node.style.min_size.width.is_auto()
                && node.style.size.width.resolve(None).is_none();
            let minimum = if (node.style.overflow == Overflow::Hidden || own_minimum)
                && !node.style.min_size.width.is_content()
            {
                let item = Frame::new(&node.style, LayoutInput::new(inner));
                let inset = item.inset.horizontal_axis_sum();
                item.min.width.map_or(inset, |width| width.max(inset)) + margin
            } else {
                min
            };
            columns.contribute(i.x, i.column.span, minimum, min, max);
        }
    }

    /// Sizes `rows` for `items`, sorted by the rows they span, in `columns`.
    /// Returns the height of the grid, which is no less than `smallest`, and
    /// the baselines of the rows that align theirs.
    fn size_rows(
        &mut self,
        rows: &mut Tracks,
        items: &[&GridItem],
        columns: &Tracks,
        frame: &Frame,
        smallest: f32,
    ) -> (f32, BTreeMap<i64, SharedBaseline>) {
        let style = &frame.style;
        let inner = frame.inner();
        let mut baselines = BTreeMap::<i64, SharedBaseline>::new();
        let mut row_heights = Vec::with_capacity(items.len());
        for i in items {
            let (_, width) = columns.area(i.x, i.column.span);
            let node = self.node(i.id);
            let margin = node.style.margin.resolve(Some(width));
            let area = Size {
                width: Some(width),
                height: None,
            };
            let mut query = LayoutInput::item(area, margin);
            // Between automatic margins, or if it is aligned, an item is as
            // wide as its content, and its aspect ratio makes the height
            // follow.
            let narrower = node.style.fits_content_across(style)
                && (node.style.aspect_ratio.is_some()
                    || node.style.justify(style) != Align::Stretch);
            let keeps_width = matches!(node.kind, BoxKind::Image(_))
                || node.style.width_follows_height(query.parent_size);
            if node.style.size.width.is_auto()
                && !narrower
                && (!keeps_width || node.style.is_stretched_across(style))
            {
                let width = (width - margin.horizontal_axis_sum()).max(0.0);
                query.known_dimensions.width =
                    Some(node.style.width_in_columns(style, width, query.parent_size));
            }
            let at_baseline = node.style.is_at_baseline(style);
            if at_baseline {
                query.run_mode = RunMode::FindBaseline;
            }
            let measured = self.compute_child_layout(i.id, query);
            let height = measured.size.height + margin.vertical_axis_sum();
            let position = at_baseline.then(|| margin.top + measured.baseline_or_edge());
            if let Some(position) = position {
                baselines.entry(i.y).or_default().add(position, height);
            }
            row_heights.push((height, position));
        }
        for (i, (height, position)) in items.iter().zip(row_heights) {
            // What moves the item down to the baseline adds to its height.
            let shift = position.map_or(0.0, |position| baselines[&i.y].position() - position);
            let height = height + shift;
            rows.contribute(i.y, i.row.span, height, height, height);
        }
        rows.resolve(
            inner
                .height
                .map_or(AvailableSpace::MaxContent, AvailableSpace::Definite),
            style.align_content,
        );
        let height = frame.height(rows.used).max(smallest);
        let inner_height = height - frame.inset.vertical_axis_sum();
        if frame.needs_content_height() && inner_height != rows.extent {
            rows.resolve(AvailableSpace::Definite(inner_height), style.align_content);
        }
        (height, baselines)
    }

    pub(super) fn grid_layout(
        &mut self,
        id: BoxId,
        frame: &Frame,
        input: LayoutInput,
    ) -> LayoutOutput {
        let style = &frame.style;
        let font = self.node(id).font_size;
        let mut items = Vec::new();
        let mut absolute = Vec::new();
        for &child in &self.node(id).children {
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
            items.push(GridItem {
                id: child,
                column: Placement::new(node.style.grid_column, style.grid_template_columns.len()),
                row: Placement::new(node.style.grid_row, style.grid_template_rows.len()),
                x: 0,
                y: 0,
            });
        }
        let (column_bounds, row_bounds) = place(
            &mut items,
            style.grid_template_columns.len(),
            style.grid_template_rows.len(),
        );
        let inner = frame.inner();
        let column_gap = style.gap.width.resolve(inner.width).unwrap_or(0.0).max(0.0);
        let row_gap = style
            .gap
            .height
            .resolve(inner.height)
            .unwrap_or(0.0)
            .max(0.0);
        let empty_columns = || {
            Tracks::new(
                &style.grid_template_columns,
                column_bounds.clone(),
                items.iter().map(|i| (i.x, i.column.span)),
                inner.width,
                font,
                column_gap,
            )
        };
        let mut columns = empty_columns();
        let mut order: Vec<_> = items.iter().collect();
        order.sort_by_key(|i| i.column.span);
        let smallest = match input.available_space.width {
            AvailableSpace::CutContent => AvailableSpace::CutContent,
            _ => AvailableSpace::MinContent,
        };
        self.contribute_widths(&mut columns, &order, style, inner, smallest, None);
        let resolve = |columns: &mut Tracks| {
            let mut available = inner.width.map_or(
                input
                    .available_space
                    .width
                    .limited(frame.inset.horizontal_axis_sum()),
                AvailableSpace::Definite,
            );
            if inner.width.is_none() {
                // The min- and max-width of the grid apply before the columns
                // fill it.
                let extent = |mode| {
                    let mut tracks = columns.clone();
                    tracks.resolve(mode, style.justify_content);
                    tracks.extent
                };
                let inset = frame.inset.horizontal_axis_sum();
                match available {
                    // Without a known width (`w-fit`, positioned, a flex item
                    // that is not stretched) the grid shrinks to fit like a
                    // block.
                    AvailableSpace::Definite(space) => {
                        let natural = extent(AvailableSpace::MaxContent)
                            .min(space)
                            .max(extent(AvailableSpace::MinContent));
                        available = AvailableSpace::Definite(frame.width(natural) - inset);
                    }
                    // `w-max`, `w-min` and measurements of the content.
                    mode if frame.min.width.is_some() || frame.max.width.is_some() => {
                        let natural = extent(mode) + inset;
                        let limited = frame.clamp_width(natural);
                        // However small the difference is, it can wrap a text.
                        if (limited - natural).abs() > 0.0 {
                            available = AvailableSpace::Definite(limited - inset);
                        }
                    }
                    _ => {}
                }
            }
            columns.resolve(available, style.justify_content);
            frame.width(columns.extent)
        };
        let mut width = resolve(&mut columns);
        // Once the rows are known, such items can ask for other widths:
        // columns and rows are sized once more (CSS Grid §12.1).
        let sized_again = (self.has_content_sizes
            && columns.follow_content(inner.width.is_some())
            && items.iter().any(|i| self.takes_width_from_row(i.id, style)))
        .then(|| order.clone());
        let only_width = input.axis == RequestedAxis::Horizontal;
        if only_width && (sized_again.is_none() || inner.width.is_some()) {
            return LayoutOutput::from_outer_size(Size { width, height: 0.0 });
        }
        let empty_rows = || {
            Tracks::new(
                &style.grid_template_rows,
                row_bounds.clone(),
                items.iter().map(|i| (i.y, i.row.span)),
                inner.height,
                font,
                row_gap,
            )
        };
        let mut rows = empty_rows();
        order.sort_by_key(|i| i.row.span);
        let (mut height, mut baselines) = self.size_rows(&mut rows, &order, &columns, frame, 0.0);
        if let Some(items) = sized_again {
            let mut again = empty_columns();
            self.contribute_widths(&mut again, &items, style, inner, smallest, Some(&rows));
            width = resolve(&mut again);
            if !only_width && again.origins != columns.origins {
                columns = again;
                rows = empty_rows();
                // The columns are made for rows of this height.
                (height, baselines) = self.size_rows(&mut rows, &order, &columns, frame, height);
            }
        }
        let mut output = LayoutOutput::from_outer_size(Size { width, height });
        if !input.needs_positions() {
            return output;
        }
        let mut top_row = TopRow::default();
        let first = items.iter().map(|item| (item.y, item.x)).min();
        for item in items {
            let (x, area_width) = columns.area(item.x, item.column.span);
            let (y, area_height) = rows.area(item.y, item.row.span);
            let node = self.node(item.id);
            let properties = Rc::clone(&node.style);
            let replaced = matches!(node.kind, BoxKind::Image(_));
            let align = properties.align(style);
            let at_baseline = properties.is_at_baseline(style);
            let auto = properties.margin.map(Dimension::is_auto);
            let area = Size {
                width: Some(area_width),
                height: Some(area_height),
            };
            let margin = properties.margin.resolve(area.width);
            let mut query = LayoutInput::item(area, margin);
            query.run_mode = input.run_mode;
            let has_ratio = properties.aspect_ratio.is_some();
            // An item with an aspect ratio fills the column and takes its
            // height from there. One that does not fill the column, or is
            // asked to stretch, fills the row and takes its width from there
            // (CSS Grid §6.2).
            let by_default = has_ratio && properties.stretches_by_default(style);
            let stretch = properties.size.height.is_auto()
                && !replaced
                && align == Align::Stretch
                && !(auto.top || auto.bottom)
                && !(by_default && !properties.fits_content_across(style));
            if stretch {
                let height = (area_height - margin.vertical_axis_sum()).max(0.0);
                query.known_dimensions.height = Some(height);
                if let Some(ratio) = properties.aspect_ratio.filter(|_| by_default) {
                    let measure = LayoutInput {
                        run_mode: RunMode::ComputeSize,
                        axis: RequestedAxis::Horizontal,
                        ..query
                    };
                    let width = self.compute_child_layout(item.id, measure).size.width;
                    // The maximum height narrows the item, though not its
                    // column.
                    let width = width.min(properties.transfer_height_limits(f32::INFINITY, area));
                    query.known_dimensions.width = Some(width);
                    if (width - height * ratio).abs() > EPSILON {
                        // Limited to another width, it keeps its ratio
                        // instead of filling the row.
                        query.known_dimensions.height = None;
                    }
                }
            }
            let keeps_width =
                replaced || has_ratio && stretch || properties.width_follows_height(area);
            if properties.size.width.is_auto()
                && properties.fills_columns(style)
                && (!keeps_width || properties.is_stretched_across(style))
            {
                let width = (area_width - margin.horizontal_axis_sum()).max(0.0);
                query.known_dimensions.width =
                    Some(properties.width_in_columns(style, width, area));
            }
            let mut child = self.compute_child_layout(item.id, query);
            let free_x = area_width - child.size.width - margin.horizontal_axis_sum();
            let free_y = area_height - child.size.height - margin.vertical_axis_sum();
            let rtl = style.direction == Direction::Rtl;
            let offset = |start, end, alignment| match (start, end) {
                (true, true) => alignment / 2.0_f32,
                (true, false) => alignment,
                _ => 0.0,
            };
            let left = if auto.left || auto.right {
                offset(auto.left, auto.right, free_x.max(0.0))
            } else {
                let start = align_offset(properties.justify(style), free_x, false);
                if rtl { free_x - start } else { start }
            };
            let top = if auto.top || auto.bottom {
                offset(auto.top, auto.bottom, free_y.max(0.0))
            } else if let Some(row) = baselines.get(&item.y).filter(|_| at_baseline) {
                row.position() - margin.top - child.baseline_or_edge()
            } else {
                align_offset(align, free_y, false)
            };
            let x = if rtl {
                columns.extent - x - area_width
            } else {
                x
            };
            let origin = Point {
                x: frame.inset.left + x + margin.left + left,
                y: frame.inset.top + y + margin.top + top,
            };
            if let Some(first) = first
                && (at_baseline && item.y == first.0 || (item.y, item.x) == first)
            {
                top_row.add(origin.y + child.baseline_or_edge(), at_baseline, false);
            }
            self.place_child(item.id, origin, &mut child, &mut output.oof_candidates);
        }
        output.baseline = top_row.baseline();
        // Right to left, the static position is at the right content edge.
        let end = style.direction == Direction::Rtl;
        for id in absolute {
            output.oof_candidates.push(Candidate {
                id,
                origin: Point {
                    x: if end {
                        width - frame.inset.right
                    } else {
                        frame.inset.left
                    },
                    y: frame.inset.top,
                },
                end,
            });
        }
        output
    }
}
