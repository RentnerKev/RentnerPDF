//! Painting: page fragments become display-list items in fragment order, so
//! a box's background and borders come before its content. Link boxes get a
//! clickable area per fragment; anchors and outline entries point at the
//! first fragment of their box. Each page shows its background, letterhead,
//! header and footer (painted per page by `regions`), then its content.
//! Texts with placeholders show the values of the page they are painted on
//! (split paragraphs: the page they start on).
//!
//! Boxes with `overflow: hidden` or `clip` clip their content and the
//! absolutely positioned boxes they contain to their padding box (rounded
//! by their radii); a box split over pages clips the fragments of its
//! content on every page. Images are clipped to their rounded content box.
//!
//! A box with an opacity below 1 is painted as a group: its background,
//! borders, content and outline are blended with what is below them once,
//! together. A box split over pages has a group on every page, a table row
//! one with its cells, and an inline span one on every line. A page's
//! opacity groups everything on it. An absolutely positioned box whose
//! containing block is outside of a group is painted there, too, in a group
//! of its own with the same opacity.
//!
//! The items of a transformed box, with its group, clip and outline, are
//! those of the box without the transform, between the start and the end of
//! one (`layout::transform`). Links, elements and figures are where the
//! transform moves them.
//!
//! Outlines come after the content around their box: where the clip around
//! them ends, before the next positioned box and at the end of the page, so
//! that no background of a later box covers them.
//!
//! With `debugLayout`, the frames of all boxes come last on every page
//! (`frames`).
//!
//! In tagged documents every item belongs to a [`MarkSpan`]: the content of
//! a box (a leaf of the structure tree) or an artifact. Backgrounds,
//! borders, the page background and letterhead, headers and footers,
//! decorative subtrees, running totals and repeated table rows (an atomic
//! box painted again) are artifacts.

mod background;
mod frames;
mod gradient;
mod inline;
mod inline_boxes;
mod lists;
mod marks;
mod notes;
mod repeats;
mod scopes;
mod shadow;
mod shapes;
mod table_lines;
mod text;
mod text_lines;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use crate::notes::NoteArea;
use frames::Frame;
use gradient::Slices;
use inline::SpanLines;
use lists::PendingMark;
pub(super) use repeats::count_images;
use scopes::{PendingOutline, Scope};
pub(crate) use shapes::BorderLine;
use shapes::{Borders, Bounds, Radii};
use text::FieldPaint;

use super::fields::Facts;
use super::geometry::Layout;
use super::image::ImageLeaf;
use super::paginate::{Fragment, FragmentKind, Pagination};
use super::placements::{hoisted_children, painted_children};
use super::regions::{PreparedRegion, RegionCache};
use super::structure::Tagging;
use super::template::Area;
use super::text::TextLeaf;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{
    ArtifactKind, Clip, ContentKey, DisplayItem, DisplayPage, ElementArea, ElementKind,
    FigureBounds, Fill, FilledRect, ImageItem, LinkArea, Mark, MarkSpan, PageGlyphs, PageLabel,
    PdfPageItem, Position, Structure,
};
use crate::error::Error;
use crate::forms::FieldArea;
use crate::style::Overflow;
use crate::text::{TextContext, Typesetter};

fn image_content_size(layout: &Layout) -> Option<(f32, f32)> {
    let width = layout.size.width
        - layout.border.left
        - layout.border.right
        - layout.padding.left
        - layout.padding.right;
    let height = layout.size.height
        - layout.border.top
        - layout.border.bottom
        - layout.padding.top
        - layout.padding.bottom;
    (width > 0.0 && height > 0.0).then_some((width, height))
}

/// Drawing items, their marks and clickable areas of one page.
#[derive(Clone, Default)]
pub(super) struct PagePaint {
    pub(super) items: Vec<DisplayItem>,
    glyphs: PageGlyphs,
    pub(super) marks: Vec<MarkSpan>,
    pub(super) links: Vec<LinkArea>,
    pub(super) forms: Vec<FieldArea>,
    notes: Vec<NoteArea>,
    elements: Vec<ElementArea>,
    /// Drawn at the end of the page, see [`Painter::draw_frames`].
    frames: Vec<Frame>,
}

/// The place and structure marks of a subtree painted as an artifact.
pub(super) struct SubtreePlacement {
    pub(super) position: Position,
    pub(super) tagged: bool,
    pub(super) artifact: ArtifactKind,
}

/// Paints a header or footer subtree at its final page coordinates.
pub(super) fn paint_subtree(
    tree: &BoxTree,
    id: BoxId,
    placement: SubtreePlacement,
) -> Result<PagePaint, Error> {
    let Position { page, x, y } = placement.position;
    let mut seen = HashSet::new();
    let mut painter = Painter {
        tree,
        page,
        items: Vec::new(),
        glyphs: PageGlyphs::default(),
        marks: Vec::new(),
        links: Vec::new(),
        forms: Vec::new(),
        notes: Vec::new(),
        elements: Vec::new(),
        error: None,
        texts: &[],
        overrides: Vec::new(),
        fields: None,
        tagged: placement.tagged,
        tags: None,
        figures: None,
        artifact: Some(placement.artifact),
        seen: &mut seen,
        repeated: None,
        scopes: Vec::new(),
        outlines: Vec::new(),
        pending_marks: Vec::new(),
        span_lines: HashMap::new(),
        slices: None,
        column_parts: None,
        frames: Vec::new(),
        area: None,
        column_areas: HashMap::new(),
    };
    painter.subtree(id, x, y);
    painter.draw_outlines(0);
    if let Some(error) = painter.error {
        return Err(error);
    }
    Ok(PagePaint {
        items: painter.items,
        glyphs: painter.glyphs,
        marks: painter.marks,
        links: painter.links,
        forms: painter.forms,
        notes: painter.notes,
        elements: painter.elements,
        frames: painter.frames,
    })
}

/// Paints each paginated page, including its headers and footers;
/// `texts` are the shaped running sums that [`FragmentKind::Totals`]
/// fragments index, `facts` the values of placeholders per page. Tagged
/// documents get marks and bounds for their single-page figures. Pages
/// outside `pages` are skipped.
///
/// # Errors
///
/// Font errors of texts with placeholders, with their IR path.
// Share the paint loop between the writer and validation-only callers.
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    tree: &mut BoxTree,
    pagination: &Pagination,
    texts: &[TextLeaf],
    facts: &Facts,
    text: TextContext<'_>,
    tags: Option<Tagging>,
    pages: &Range<usize>,
    emit: &mut dyn FnMut(usize, &mut DisplayPage) -> Result<(), Error>,
) -> Result<Option<Structure>, Error> {
    const ITEM_CAPACITY: usize = 4_096;
    let mut regions = RegionCache::default();
    let mut region_typesetter = Typesetter::new(text);
    let mut region_kids = BTreeMap::new();
    let labeled = tree
        .templates
        .iter()
        .any(|template| template.numbering.labeled);
    let mut fields = FieldPaint {
        typesetter: Typesetter::new(text),
        facts,
    };
    // Atomic boxes painted so far: painted again, they are repeated rows.
    let mut seen = HashSet::new();
    let mut figures = HashMap::new();
    let mut slices = Slices::new(pagination);
    let mut items = Vec::new();
    let mut glyphs = PageGlyphs::default();
    for (index, page) in pagination.pages.iter().enumerate() {
        if !pages.contains(&index) {
            if index < pages.start && !(tree.list_marks.is_empty() && tree.notes.is_empty()) {
                let atomic =
                    |fragment: &&Fragment| matches!(fragment.kind, FragmentKind::Atomic { .. });
                let atomic = page.fragments.iter().filter(atomic);
                seen.extend(atomic.map(|fragment| fragment.node));
            }
            continue;
        }
        text.cancel.check()?;
        let prepared_regions = regions.prepare(
            tree,
            page,
            index,
            facts,
            &mut region_typesetter,
            tags.is_some(),
        )?;
        let Some(template) = tree.templates.get(page.template) else {
            continue;
        };
        let mut painter = Painter {
            tree,
            page: index,
            items,
            glyphs,
            marks: Vec::new(),
            links: Vec::new(),
            forms: Vec::new(),
            notes: Vec::new(),
            elements: Vec::new(),
            texts,
            error: None,
            overrides: Vec::new(),
            fields: Some(&mut fields),
            tagged: tags.is_some(),
            tags: tags.as_ref(),
            figures: tags.is_some().then_some(&mut figures),
            artifact: None,
            seen: &mut seen,
            repeated: None,
            scopes: Vec::new(),
            outlines: Vec::new(),
            pending_marks: Vec::new(),
            span_lines: HashMap::new(),
            slices: Some(&mut slices),
            column_parts: None,
            frames: Vec::new(),
            area: None,
            column_areas: HashMap::new(),
        };
        let faded = template.opacity < 1.0;
        if faded {
            painter
                .items
                .push(DisplayItem::PushOpacity(template.opacity));
        }
        let is_covered = template
            .gradient
            .as_ref()
            .is_some_and(|gradient| gradient.is_opaque());
        let is_visible = tree.node(template.root).visible;
        if let Some(background) = template.background.filter(|_| is_visible && !is_covered) {
            painter.mark(Mark::Artifact(ArtifactKind::Background));
            painter.rect(0.0, 0.0, template.width, template.height, background);
        }
        if let Some(gradient) = template.gradient.as_ref().filter(|_| is_visible) {
            painter.mark(Mark::Artifact(ArtifactKind::Background));
            let sheet = Bounds {
                x: 0.0,
                y: 0.0,
                width: template.width,
                height: template.height,
            };
            gradient::background(
                &mut painter.items,
                sheet,
                &Radii::default(),
                gradient,
                sheet,
            );
        }
        if let Some(image) = template.image.as_ref().filter(|_| is_visible) {
            painter.mark(Mark::Artifact(ArtifactKind::Background));
            let sheet = Bounds {
                x: 0.0,
                y: 0.0,
                width: template.width,
                height: template.height,
            };
            let path = tree.path(template.root) + ".background";
            let square = Radii::default();
            background::image(&mut painter.items, sheet, &square, image, sheet, path);
        }
        if let Some(letterhead) = page
            .look
            .letterhead
            .and_then(|letterhead| tree.letterheads.get(letterhead))
            .filter(|_| is_visible)
        {
            painter.mark(Mark::Artifact(ArtifactKind::Background));
            painter
                .items
                .push(DisplayItem::PdfPage(Box::new(PdfPageItem {
                    asset: letterhead.asset,
                    page: letterhead.page,
                    x: 0.0,
                    y: 0.0,
                    width: letterhead.width,
                    height: letterhead.height,
                    path: letterhead.path.clone(),
                })));
        }
        for region in prepared_regions.into_iter().flatten() {
            match region {
                PreparedRegion::Static(paint) => {
                    if tags.is_some() {
                        let areas = (&*paint.links, &*paint.forms, &*paint.notes);
                        region_annotations(&mut region_kids, areas);
                    }
                    painter.extend_ref(paint)?;
                }
                PreparedRegion::Dynamic {
                    root,
                    position,
                    artifact,
                } => {
                    let links = painter.links.len();
                    let forms = painter.forms.len();
                    let notes = painter.notes.len();
                    let saved_fields = painter.fields.take();
                    let saved_tags = painter.tags.take();
                    let saved_figures = painter.figures.take();
                    painter.as_artifact(artifact, |painter| {
                        painter.subtree(root, position.x, position.y);
                        painter.draw_outlines(0);
                    });
                    painter.fields = saved_fields;
                    painter.tags = saved_tags;
                    painter.figures = saved_figures;
                    if painter
                        .marks
                        .last()
                        .is_some_and(|last| last.start >= painter.items.len())
                    {
                        painter.marks.pop();
                    }
                    if let Some(error) = painter.error.take() {
                        return Err(error);
                    }
                    if tags.is_some() {
                        let areas = (
                            &painter.links[links..],
                            &painter.forms[forms..],
                            &painter.notes[notes..],
                        );
                        region_annotations(&mut region_kids, areas);
                    }
                }
            }
        }
        let is_first = index
            .checked_sub(1)
            .is_none_or(|before| pagination.pages[before].template != page.template);
        if is_first && !tree.notes.is_empty() {
            painter.page_notes(template.root, template.width);
        }
        painter.area = Some(page.area);
        for fragment in &page.fragments {
            painter.fragment(fragment);
        }
        painter.leave_scopes(None);
        painter.draw_outlines(0);
        if faded {
            painter.end_group(DisplayItem::PopOpacity);
        }
        if tree.shows_frames {
            painter.page_frame(page, template);
            painter.draw_frames();
        }
        if let Some(error) = painter.error {
            return Err(error);
        }
        notes::keep_on_page(&mut painter.notes, template.width, template.height);
        let label = facts
            .pages
            .get(index)
            .filter(|_| labeled)
            .map(|facts| PageLabel {
                style: facts.format,
                number: facts.number,
            });
        let mut display = DisplayPage {
            width: template.width,
            height: template.height,
            items: painter.items,
            glyphs: painter.glyphs,
            marks: painter.marks,
            links: painter.links,
            fields: painter.forms,
            notes: painter.notes,
            elements: painter.elements,
            label,
        };
        emit(index, &mut display)?;
        items = display.items;
        items.clear();
        if items.capacity() > ITEM_CAPACITY {
            items = Vec::new();
        }
        glyphs = display.glyphs.recycle();
    }
    Ok(tags.map(|tags| tags.into_structure(figures, region_kids)))
}

/// Keeps what links and fields in headers and footers are called. They and
/// the notes get elements of their own, because the text around them is not in
/// the tree.
fn region_annotations(
    kids: &mut BTreeMap<ContentKey, (ElementKind, Option<String>)>,
    (links, fields, notes): (&[LinkArea], &[FieldArea], &[NoteArea]),
) {
    for link in links {
        kids.entry(link.key)
            .or_insert_with(|| (ElementKind::Link, link.alt.clone()));
    }
    for area in fields {
        kids.entry(area.key).or_insert_with(|| {
            let label = area.field.field.label().to_owned();
            (ElementKind::Form, Some(label))
        });
    }
    for area in notes {
        kids.entry(area.key)
            .or_insert_with(|| (ElementKind::Note, None));
    }
}

struct Painter<'t, 'f> {
    tree: &'t BoxTree,
    error: Option<Error>,
    /// Index of the page in the output.
    page: usize,
    items: Vec<DisplayItem>,
    glyphs: PageGlyphs,
    /// Tagged documents: the marks of `items`.
    marks: Vec<MarkSpan>,
    links: Vec<LinkArea>,
    /// Fields of a form.
    forms: Vec<FieldArea>,
    notes: Vec<NoteArea>,
    elements: Vec<ElementArea>,
    texts: &'t [TextLeaf],
    /// Text boxes painted with another text while painting a running-total
    /// row: the box and the index of its text in `texts`.
    overrides: Vec<(BoxId, usize)>,
    /// Placeholders in the content; `None` for headers and footers, whose
    /// texts are set for each page before they are painted.
    fields: Option<&'t mut FieldPaint<'f>>,
    tagged: bool,
    /// The structure tree's flags; `None` for untagged documents.
    tags: Option<&'t Tagging>,
    /// Enclosing rectangle for each figure, or `None` for a multi-page figure.
    figures: Option<&'t mut HashMap<usize, Option<FigureBounds>>>,
    /// Paints everything as this kind of artifact (headers, footers,
    /// repeated rows, running totals).
    artifact: Option<ArtifactKind>,
    /// Atomic boxes painted before, on any page.
    seen: &'t mut HashSet<BoxId>,
    /// The header or footer row that is painted again on a later page.
    repeated: Option<BoxId>,
    /// The open transforms, opacity groups and clips, outermost first.
    scopes: Vec<Scope>,
    /// Outlines still to be drawn, in the order of their boxes.
    outlines: Vec<PendingOutline>,
    /// List markers that wait for the end of a scope.
    pending_marks: Vec<PendingMark<'t>>,
    /// The widths of the spans of the text that is painted, by their styles.
    span_lines: HashMap<usize, SpanLines>,
    /// `None` for headers and footers, whose boxes are never split by pages.
    slices: Option<&'t mut Slices<'f>>,
    /// The split boxes of the box with columns that is painted whole.
    column_parts: Option<gradient::Parts>,
    /// The boxes on the page whose frames are drawn at its end.
    frames: Vec<Frame>,
    /// Where the content of the page is, for boxes in it.
    area: Option<Area>,
    /// Where the columns of the boxes in `frames` are on the page.
    column_areas: HashMap<BoxId, Area>,
}

impl Painter<'_, '_> {
    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, fill: Fill) {
        if width > 0.0 && height > 0.0 {
            self.items.push(DisplayItem::Rect(FilledRect {
                x,
                y,
                width,
                height,
                fill,
            }));
        }
    }

    fn fragment(&mut self, fragment: &Fragment) {
        self.leave_scopes(Some(fragment));
        match &fragment.kind {
            FragmentKind::Box { first, last } => {
                let bounds = Bounds {
                    x: fragment.x,
                    y: fragment.y,
                    width: self.tree.node(fragment.node).layout.size.width,
                    height: fragment.height,
                };
                let opacity = self.tree.node(fragment.node).style.opacity;
                self.start_box(fragment.node, bounds, opacity, *first, *last);
            }
            FragmentKind::Lines { lines, .. } => {
                self.navigate(fragment.node, fragment.x, fragment.y, fragment.height);
                let tree = self.tree;
                if let Some(leaf) = tree.text(fragment.node) {
                    // A split paragraph keeps the values of its first page,
                    // so its lines stay those it was laid out with.
                    let page = self
                        .fields
                        .as_ref()
                        .and_then(|fields| fields.facts.first_pages.get(&fragment.node))
                        .copied()
                        .unwrap_or(self.page);
                    let laid_out = leaf.lines.lines.len();
                    let filled = self.field_text(fragment.node, leaf, page);
                    let leaf = filled.as_ref().unwrap_or(leaf);
                    let count = leaf.lines.lines.len();
                    // Values that still changed in the last pass can wrap
                    // to more lines than were paginated: the last fragment
                    // paints the rest below its own lines.
                    let end = if lines.end >= laid_out {
                        count
                    } else {
                        lines.end.min(count)
                    };
                    let range = lines.start.min(count)..end;
                    self.lines(fragment.node, leaf, fragment.x, fragment.y, range);
                }
            }
            FragmentKind::Atomic { .. } => {
                // A header or footer row painted again on a later page.
                let matters = self.tags.is_some()
                    || (self.artifact.is_none()
                        && !(self.tree.list_marks.is_empty() && self.tree.notes.is_empty()));
                if matters && !self.seen.insert(fragment.node) {
                    let outer = self.repeated.replace(fragment.node);
                    self.as_artifact(ArtifactKind::Pagination, |painter| {
                        painter.subtree(fragment.node, fragment.x, fragment.y);
                    });
                    self.repeated = outer;
                } else {
                    self.subtree(fragment.node, fragment.x, fragment.y);
                }
            }
            FragmentKind::Positioned => {
                self.draw_outlines_below(fragment.node);
                self.subtree(fragment.node, fragment.x, fragment.y);
            }
            FragmentKind::TableLines(rows) => {
                self.outside_clip(fragment.node, |painter| {
                    painter.table_lines(fragment.node, fragment.x, fragment.y, rows);
                });
            }
            FragmentKind::Totals { texts, .. } => {
                let texts = texts.clone();
                self.as_artifact(ArtifactKind::Pagination, |painter| {
                    painter.totals(fragment.node, fragment.x, fragment.y, texts);
                });
            }
        }
    }

    /// Paints what box `id` has below its content in the part `bounds` and
    /// starts the transform, the group and the clip for its content. Most
    /// boxes have little of it, so this asks before it calls anything.
    #[inline]
    fn start_box(&mut self, id: BoxId, bounds: Bounds, opacity: f32, first: bool, last: bool) {
        let node = self.tree.node(id);
        if self.tree.has_transforms {
            self.push_transform(id, bounds);
        }
        if self.tree.shows_frames {
            self.frame(id, bounds, (first, last));
        }
        if node.nav().is_some() {
            self.navigate(id, bounds.x, bounds.y, bounds.height);
        }
        if opacity < 1.0 {
            self.push_opacity(id, opacity);
        }
        if node.decoration.is_some() {
            self.decoration(id, bounds.x, bounds.y, bounds.height, first, last);
        }
        if let Some(field) = node.field() {
            self.form_field(id, field, bounds);
        }
        if first && !self.tree.notes.is_empty() {
            self.box_notes(id, bounds);
        }
        if node.style.overflow != Overflow::Visible {
            self.push_overflow_clip(id, bounds, first, last);
        }
        if first && !self.tree.list_marks.is_empty() {
            self.box_marks(id, bounds);
        }
    }

    /// Shadows, background and borders of a box fragment `height` tall; the top
    /// border belongs to the first fragment, the bottom border to the last.
    fn decoration(&mut self, id: BoxId, x: f32, y: f32, height: f32, first: bool, last: bool) {
        let node = self.tree.node(id);
        let Some(decoration) = node
            .decoration
            .as_deref()
            .filter(|decoration| node.visible && decoration.is_visible())
        else {
            return;
        };
        let artifact = self.artifact.unwrap_or(ArtifactKind::Layout);
        self.mark(Mark::Artifact(artifact));
        let bounds = Bounds {
            x,
            y,
            width: node.layout.size.width,
            height,
        };
        let border = node.layout.border;
        let radii = self.radii(id, first, last, height);
        if let Some(outline) = decoration.outline.as_deref() {
            self.outlines.push(PendingOutline {
                id,
                artifact,
                lines: Borders::outline(outline, bounds, radii, (first, last)),
            });
        }
        let gradient = decoration.gradient.as_deref();
        let is_covered = gradient.is_some_and(crate::style::Gradient::is_opaque);
        let background = decoration.background.filter(|_| !is_covered);
        let edge = shadow::Edge { bounds, radii };
        let has_opaque_background =
            is_covered || background.is_some_and(|fill| fill.opacity >= 1.0);
        let (shadows, ends) = (&decoration.shadows, [first, true, last, true]);
        shadow::outer(&mut self.items, shadows, edge, ends, has_opaque_background);
        if let Some(background) = background {
            shapes::background(&mut self.items, bounds, &radii, background);
        }
        if gradient.is_some() || decoration.image.is_some() {
            // The whole box, of which this fragment shows a slice.
            let parts = if first && last {
                None
            } else if self.column_parts.is_some() {
                self.column_parts.as_ref()
            } else {
                self.slices
                    .as_deref_mut()
                    .map(|slices| slices.parts(self.tree))
            };
            let (offset, whole) = parts
                .and_then(|parts| parts.slice(id, self.page, bounds))
                .unwrap_or((0.0, height));
            let border_box = Bounds {
                y: y - offset,
                height: whole,
                ..bounds
            };
            let padding_box = border_box
                .inset([border.top, border.right, border.bottom, border.left])
                .unwrap_or(border_box);
            if let Some(gradient) = gradient {
                gradient::background(&mut self.items, bounds, &radii, gradient, padding_box);
            }
            if let Some(image) = decoration.image.as_deref() {
                let path = self.tree.path(id) + ".background";
                background::image(&mut self.items, bounds, &radii, image, padding_box, path);
            }
        }
        let widths = [
            if first { border.top } else { 0.0 },
            border.right,
            if last { border.bottom } else { 0.0 },
            border.left,
        ];
        if !shadows.is_empty()
            && let Some(padding_box) = bounds.inset(widths)
        {
            let edge = shadow::Edge {
                bounds: padding_box,
                radii: radii.inset(widths),
            };
            shadow::inset(&mut self.items, shadows, edge, ends);
        }
        let [top, right, bottom, left] = decoration.borders;
        Borders {
            bounds,
            widths,
            colors: [top.filter(|_| first), right, bottom.filter(|_| last), left],
            line: decoration.line,
            radii,
        }
        .paint(&mut self.items);
    }

    /// An image in the content box of the image box at `x`, `y`.
    fn image(&mut self, id: BoxId, leaf: &ImageLeaf, x: f32, y: f32) {
        let layout = &self.tree.node(id).layout;
        let content_x = x + layout.border.left + layout.padding.left;
        let content_y = y + layout.border.top + layout.padding.top;
        let Some((width, height)) = image_content_size(layout) else {
            return;
        };
        let placement = leaf.placement(width, height);
        let image_x = content_x + placement.x;
        let image_y = content_y + placement.y;
        if let Some(figure) = self.figure(id) {
            let mut edges = [
                image_x,
                image_y,
                image_x + placement.width,
                image_y + placement.height,
            ];
            if placement.clip {
                edges[0] = edges[0].max(content_x);
                edges[1] = edges[1].max(content_y);
                edges[2] = edges[2].min(content_x + width);
                edges[3] = edges[3].min(content_y + height);
            }
            self.figure_rect(figure, edges);
        }
        self.mark(self.content_mark(id));
        // The content of a replaced element follows the curve of its
        // content edge.
        let radii = self.radii(id, true, true, layout.size.height).inset([
            layout.border.top + layout.padding.top,
            layout.border.right + layout.padding.right,
            layout.border.bottom + layout.padding.bottom,
            layout.border.left + layout.padding.left,
        ]);
        let tinted = leaf.tinted(image_x, image_y, &placement);
        // Other content brings its rectangular clip along.
        let clips = !radii.is_zero() || (placement.clip && tinted.is_some());
        if clips {
            let content = Bounds {
                x: content_x,
                y: content_y,
                width,
                height,
            };
            self.items
                .push(DisplayItem::PushClip(shapes::rounded_path(content, &radii)));
        }
        let is_cropped = leaf.tint_overflows();
        if is_cropped {
            let drawing = Bounds {
                x: image_x,
                y: image_y,
                width: placement.width,
                height: placement.height,
            };
            let path = shapes::rounded_path(drawing, &Radii::default());
            self.items.push(DisplayItem::PushClip(path));
        }
        self.items.push(match tinted {
            Some(path) => DisplayItem::Path(Box::new(path)),
            None => DisplayItem::Image(Box::new(ImageItem {
                asset: leaf.asset,
                x: image_x,
                y: image_y,
                width: placement.width,
                height: placement.height,
                clip: placement.clip.then_some(Clip {
                    x: content_x,
                    y: content_y,
                    width,
                    height,
                }),
                path: self.tree.path(id),
            })),
        });
        for _ in 0..u8::from(is_cropped) + u8::from(clips) {
            self.items.push(DisplayItem::PopClip);
        }
    }

    /// The columns of box `id` painted whole at `x`, `y`; `false` without any.
    #[inline]
    fn columns(&mut self, id: BoxId, x: f32, y: f32) -> bool {
        self.tree.node(id).columns().is_some() && self.whole_columns(id, x, y)
    }

    fn whole_columns(&mut self, id: BoxId, x: f32, y: f32) -> bool {
        let Some(fragments) = self.tree.whole_columns(id, self.page, x, y) else {
            return false;
        };
        let mut parts = gradient::Parts::default();
        parts.add(self.tree, self.page, &fragments);
        let outer = self.column_parts.replace(parts);
        for fragment in &fragments {
            self.fragment(fragment);
        }
        self.column_parts = outer;
        true
    }

    /// A whole box with its in-flow and positioned descendants; `x` and `y`
    /// are its border-box origin, including its own relative offset.
    fn subtree(&mut self, id: BoxId, x: f32, y: f32) {
        let node = self.tree.node(id);
        if node.is_hidden() {
            return;
        }
        let height = node.layout.size.height;
        let bounds = Bounds {
            x,
            y,
            width: node.layout.size.width,
            height,
        };
        let outer_scopes = self.scopes.len();
        let outlines = self.outlines.len();
        self.start_box(id, bounds, self.opacity(id), true, true);
        let has_hoisted = !node.hoisted().is_empty();
        match &node.kind {
            BoxKind::Text(leaf_index) => {
                let leaf = self.tree.text_at(*leaf_index);
                let top = y + node.flow.head;
                let texts = self.texts;
                let leaf = if self.overrides.is_empty() {
                    leaf
                } else {
                    self.overrides
                        .iter()
                        .find(|(text, _)| *text == id)
                        .and_then(|&(_, index)| texts.get(index))
                        .unwrap_or(leaf)
                };
                let filled = if leaf.fields.is_some() {
                    self.field_text(id, leaf, self.page)
                } else {
                    None
                };
                let leaf = filled.as_ref().unwrap_or(leaf);
                self.lines(id, leaf, x, top, 0..leaf.lines.lines.len());
            }
            BoxKind::Image(leaf) if node.visible => self.image(id, leaf, x, y),
            BoxKind::Image(_) | BoxKind::Field(_) | BoxKind::Container => {}
            BoxKind::Table(table) => {
                // Rows first, then cells, so cells spanning rows stay on top.
                // A row that is a group comes with its cells.
                for row in &table.rows {
                    let row_node = self.tree.node(row.id);
                    if row_node.is_hidden() || row_node.is_group() && !row.cells.is_empty() {
                        continue;
                    }
                    let scopes = self.scopes.len();
                    self.row(row.id, x, y);
                    self.pop_scopes(scopes);
                }
            }
        }
        let is_leaf = matches!(
            node.kind,
            BoxKind::Text(_) | BoxKind::Image(_) | BoxKind::Field(_)
        );
        if !has_hoisted && is_leaf {
            self.pop_scopes(outer_scopes);
            return;
        }
        let own_scopes = self.scopes.len();
        if self.columns(id, x, y) {
            self.pop_scopes(own_scopes);
            hoisted_children(self.tree, id, x, y, |child, child_x, child_y| {
                self.draw_outlines(outlines);
                self.draw_outline_of_clip(id);
                self.subtree(child, child_x, child_y);
            });
            self.pop_scopes(outer_scopes);
            return;
        }
        let Some(table) = node.table() else {
            painted_children(self.tree, id, x, y, |child, child_x, child_y| {
                if has_hoisted && self.tree.node(child).is_out_of_flow() {
                    self.draw_outlines(outlines);
                    self.draw_outline_of_clip(id);
                }
                self.subtree(child, child_x, child_y);
            });
            self.pop_scopes(outer_scopes);
            return;
        };
        let mut row_group = None;
        // Below the positioned boxes, if the table has any.
        let mut lines = self.tree.placed_rows(table);
        painted_children(self.tree, id, x, y, |child, child_x, child_y| {
            let row = self.row_group(id, child);
            if row != row_group {
                self.pop_scopes(own_scopes);
                if let Some(row) = row {
                    self.row(row, x, y);
                }
                row_group = row;
            }
            if self.tree.node(child).is_out_of_flow()
                && let Some(rows) = lines.take()
            {
                self.outside_clip(id, |painter| painter.table_lines(id, x, y, &rows));
            }
            if has_hoisted && self.tree.node(child).is_out_of_flow() {
                self.draw_outlines(outlines);
                self.draw_outline_of_clip(id);
            }
            self.subtree(child, child_x, child_y);
        });
        if let Some(rows) = lines {
            self.pop_scopes(own_scopes);
            self.outside_clip(id, |painter| painter.table_lines(id, x, y, &rows));
        }
        self.pop_scopes(outer_scopes);
    }
}
