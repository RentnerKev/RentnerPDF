//! The boxes of the layout, drawn over the finished pages (`debugLayout`).
//!
//! A solid line runs along the border edge of every box, in the color of its
//! kind. The padding is tinted green, with a dotted line around the content,
//! and the margin orange, with a dashed line around it, so they can be told
//! apart without colors, too. A box split over pages is open where it goes
//! on, and each column of a box has a dotted line of its own.
//!
//! The frames come last on their page, so no background covers them, and
//! overflow clips and opacities do not apply to them. Transforms do.

use super::Painter;
use super::shapes::{Bounds, Radii, outside};
use crate::display::{
    ArtifactKind, DisplayItem, Fill, FillRule, FilledPath, LineCap, Mark, Segment, StrokedPath,
    VectorPath,
};
use crate::geometry::Affine;
use crate::layout::geometry::Rect;
use crate::layout::paginate::Page;
use crate::layout::template::Area;
use crate::layout::tree::{BoxId, BoxKind, BoxNode, BoxTree, PageTemplate};

const LINE: f32 = 0.5;
const DASHES: [f32; 2] = [3.0, 2.0];
const DOTS: [f32; 2] = [LINE, 1.5];

const BOX: Fill = color(0x25_63_eb);
const TEXT: Fill = color(0xdb_27_77);
const TABLE: Fill = color(0x93_33_ea);
const PICTURE: Fill = color(0x08_91_b2);
const PADDING: Fill = color(0x16_a3_4a);
const MARGIN: Fill = color(0xea_58_0c);
const TINT: f32 = 0.2;

const fn color(rgb: u32) -> Fill {
    let [_, r, g, b] = rgb.to_be_bytes();
    Fill {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        opacity: 1.0,
    }
}

/// The part of a box on a page.
#[derive(Clone)]
pub(super) struct Frame {
    id: BoxId,
    bounds: Bounds,
    /// The space above and below it for its margin: a break drops what is
    /// outside of the content of the page or of the column.
    space: [f32; 2],
    first: bool,
    last: bool,
    /// The transforms around and of the box, if there are any.
    transform: Option<Affine>,
    artifact: ArtifactKind,
}

/// The sides of a rectangle that a line is drawn along.
#[derive(Clone, Copy)]
struct Sides {
    top: bool,
    bottom: bool,
}

const ALL_SIDES: Sides = Sides {
    top: true,
    bottom: true,
};

impl Painter<'_, '_> {
    /// Keeps the part `bounds` of box `id` for [`Self::draw_frames`].
    pub(super) fn frame(&mut self, id: BoxId, bounds: Bounds, (first, last): (bool, bool)) {
        // The box around the content, a header or a footer has the padding of
        // its page, see `page_frame`.
        if self.tree.node(id).parent.is_none() {
            return;
        }
        let Some(transform) = self.frame_transform() else {
            return;
        };
        let space = self.margin_space(id, bounds);
        if self.tree.node(id).columns().is_some() {
            let insets = content_insets(self.tree.node(id), first, last);
            let area = Area {
                top: bounds.y + insets[0],
                bottom: bounds.y + bounds.height - insets[1],
            };
            self.column_areas.insert(id, area);
        }
        self.frames.push(Frame {
            id,
            bounds,
            space,
            first,
            last,
            transform,
            artifact: self.artifact.unwrap_or(ArtifactKind::Layout),
        });
    }

    /// How far the margin above and below the part `bounds` of box `id` can
    /// go. An absolutely positioned box has all of its margin.
    fn margin_space(&self, id: BoxId, bounds: Bounds) -> [f32; 2] {
        let mut space = [f32::MAX; 2];
        let mut clamp = |area: &Area| {
            space[0] = space[0].min(bounds.y - area.top);
            space[1] = space[1].min(area.bottom - bounds.y - bounds.height);
        };
        let mut node = self.tree.node(id);
        while !node.is_out_of_flow() {
            let Some(parent) = node.parent else {
                self.area.iter().for_each(clamp);
                break;
            };
            if let Some(area) = self.column_areas.get(&parent) {
                clamp(area);
            }
            node = self.tree.node(parent);
        }
        space
    }

    /// Draws the frames of the page so far; the last thing on it.
    pub(super) fn draw_frames(&mut self) {
        self.column_areas.clear();
        for frame in std::mem::take(&mut self.frames) {
            self.mark(Mark::Artifact(frame.artifact));
            if let Some(transform) = frame.transform {
                let matrix = transform.as_coeffs().map(|value| value as f32);
                self.items
                    .push(DisplayItem::PushTransform(crate::display::Affine(matrix)));
            }
            draw(&mut self.items, self.tree, &frame);
            if frame.transform.is_some() {
                self.items.push(DisplayItem::PopTransform);
            }
        }
    }

    /// Draws the padding of a page, which is around its content, header and
    /// footer.
    pub(super) fn page_frame(&mut self, page: &Page, template: &PageTemplate) {
        let padding = self.tree.node(template.root).layout.padding;
        let sheet = Bounds {
            x: 0.0,
            y: 0.0,
            width: template.width,
            height: template.height,
        };
        let insets = [
            template.content_top,
            padding.right - page.shift,
            template.height - template.content_bottom,
            padding.left + page.shift,
        ];
        self.mark(Mark::Artifact(ArtifactKind::Layout));
        ring(&mut self.items, sheet, insets, PADDING, ALL_SIDES);
        line(&mut self.items, sheet, ALL_SIDES, BOX, None);
    }
}

/// The border and padding above and below the content of a part of a box.
fn content_insets(node: &BoxNode, first: bool, last: bool) -> [f32; 2] {
    let (border, padding) = (node.layout.border, node.layout.padding);
    [
        if first { border.top + padding.top } else { 0.0 },
        if last {
            border.bottom + padding.bottom
        } else {
            0.0
        },
    ]
}

fn draw(items: &mut Vec<DisplayItem>, tree: &BoxTree, frame: &Frame) {
    let &Frame {
        id,
        bounds,
        space,
        first,
        last,
        ..
    } = frame;
    let node = tree.node(id);
    let sides = Sides {
        top: first,
        bottom: last,
    };
    let insets = |edges: Rect<f32>| {
        [
            if first { edges.top.max(0.0) } else { 0.0 },
            edges.right.max(0.0),
            if last { edges.bottom.max(0.0) } else { 0.0 },
            edges.left.max(0.0),
        ]
    };
    let mut margin = insets(node.layout.margin);
    margin[0] = margin[0].min(space[0].max(0.0));
    margin[2] = margin[2].min(space[1].max(0.0));
    if margin.iter().any(|&side| side > 0.0) {
        let outer = bounds.outset(margin);
        tint(items, outer, bounds, MARGIN);
        line(items, outer, sides, MARGIN, Some(DASHES));
    }
    let padding_box = bounds.inset(insets(node.layout.border));
    let padding = insets(node.layout.padding);
    if let Some(padding_box) = padding_box {
        match (node.columns(), padding_box.inset(padding)) {
            (Some(columns), Some(content)) => {
                tint(items, padding_box, content, PADDING);
                for index in 0..columns.count {
                    let column = Bounds {
                        x: content.x + columns.offset(index),
                        width: columns.width,
                        ..content
                    };
                    line(items, column, sides, PADDING, Some(DOTS));
                }
            }
            _ => ring(items, padding_box, padding, PADDING, sides),
        }
    }
    line(items, bounds, sides, kind_color(tree, id), None);
}

/// The color of the border edge of box `id`.
fn kind_color(tree: &BoxTree, id: BoxId) -> Fill {
    let node = tree.node(id);
    if node.field().is_some() {
        return PICTURE;
    }
    match node.kind {
        BoxKind::Text(_) => TEXT,
        BoxKind::Image(_) | BoxKind::Field(_) => PICTURE,
        BoxKind::Table(_) => TABLE,
        BoxKind::Container => {
            // A row, or a cell of one.
            let row = node.parent.map(|parent| tree.node(parent));
            let table = row.and_then(|row| row.parent).map(|table| tree.node(table));
            let is_table = [row, table]
                .into_iter()
                .flatten()
                .any(|ancestor| ancestor.table().is_some());
            if is_table { TABLE } else { BOX }
        }
    }
}

/// Tints the area of `insets` inside of `outer` and draws a dotted line
/// around what is left in the middle.
fn ring(items: &mut Vec<DisplayItem>, outer: Bounds, insets: [f32; 4], fill: Fill, sides: Sides) {
    if insets.iter().all(|&side| side <= 0.0) {
        return;
    }
    let Some(inner) = outer.inset(insets) else {
        let empty = Bounds {
            width: 0.0,
            height: 0.0,
            ..outer
        };
        return tint(items, outer, empty, fill);
    };
    tint(items, outer, inner, fill);
    line(items, inner, sides, fill, Some(DOTS));
}

/// Fills what is in `outer` and not in `inner`.
fn tint(items: &mut Vec<DisplayItem>, outer: Bounds, inner: Bounds, fill: Fill) {
    items.push(DisplayItem::Path(Box::new(FilledPath {
        path: outside(outer, inner, &Radii::default()),
        rule: FillRule::NonZero,
        fill: Fill {
            opacity: TINT,
            ..fill
        },
    })));
}

/// Draws a line along the inside of `bounds`, open at the sides that are not
/// in `sides`.
fn line(
    items: &mut Vec<DisplayItem>,
    bounds: Bounds,
    sides: Sides,
    fill: Fill,
    dash: Option<[f32; 2]>,
) {
    // The line of a box without a width or height is one stroke.
    let inset = |length: f32| (LINE / 2.0).min(length.max(0.0) / 2.0);
    let (x, y) = (inset(bounds.width), inset(bounds.height));
    let (left, right) = (bounds.x + x, bounds.x + bounds.width - x);
    let top = bounds.y + if sides.top { y } else { 0.0 };
    let bottom = bounds.y + bounds.height - if sides.bottom { y } else { 0.0 };
    let segments = match (sides.top, sides.bottom) {
        (true, true) => vec![
            Segment::MoveTo(left, top),
            Segment::LineTo(right, top),
            Segment::LineTo(right, bottom),
            Segment::LineTo(left, bottom),
            Segment::Close,
        ],
        (true, false) => vec![
            Segment::MoveTo(left, bottom),
            Segment::LineTo(left, top),
            Segment::LineTo(right, top),
            Segment::LineTo(right, bottom),
        ],
        (false, true) => vec![
            Segment::MoveTo(left, top),
            Segment::LineTo(left, bottom),
            Segment::LineTo(right, bottom),
            Segment::LineTo(right, top),
        ],
        (false, false) => vec![
            Segment::MoveTo(left, top),
            Segment::LineTo(left, bottom),
            Segment::MoveTo(right, top),
            Segment::LineTo(right, bottom),
        ],
    };
    items.push(DisplayItem::Stroke(Box::new(StrokedPath {
        path: VectorPath { segments },
        width: LINE,
        fill,
        cap: LineCap::Butt,
        dash: dash.map(|pattern| (pattern.to_vec(), 0.0)),
    })));
}
