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
//! Outlines come after the content around their box: where the clip around
//! them ends, before the next positioned box and at the end of the page, so
//! that no background of a later box covers them.
//!
//! In tagged documents every item belongs to a [`MarkSpan`]: the content of
//! a box (a leaf of the structure tree) or an artifact. Backgrounds,
//! borders, the page background and letterhead, headers and footers,
//! decorative subtrees, running totals and repeated table rows (an atomic
//! box painted again) are artifacts.

mod gradient;
mod inline;
mod shapes;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use gradient::Slices;
use inline::{InlineLine, InlinePiece};
pub(crate) use shapes::BorderLine;
use shapes::{Borders, Bounds, Radii};

use super::fields::Facts;
use super::geometry::Layout;
use super::image::ImageLeaf;
use super::inline::InlineContent;
use super::paginate::{Fragment, FragmentKind, Pagination};
use super::placements::painted_children;
use super::regions::{PreparedRegion, RegionCache};
use super::structure::{Tagging, inline_key, key, link_alt};
use super::text::TextLeaf;
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::display::{
    ArtifactKind, Clip, DisplayItem, DisplayPage, ElementArea, FigureBounds, Fill, FilledRect,
    ImageItem, LinkArea, Mark, MarkSpan, PageGlyphs, PageLabel, PdfPageItem, Position, Structure,
    VectorPath,
};
use crate::error::{Error, ErrorCode};
use crate::navigation::ElementData;
use crate::table::TotalsContent;
use crate::text::{Line, ShapedParagraph, TextContext, Typesetter};

/// Count up to two emitted placements per candidate without materializing
/// the display pages. Candidates are sorted by asset slot. Regions whose
/// geometry can change per page stay on the inline path unless another
/// part proves the repetition.
pub(super) fn count_images(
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
                && let Some((at, _)) = super::regions::placement(tree, region, page, index)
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
    elements: Vec<ElementArea>,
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
        scopes: Vec::new(),
        outlines: Vec::new(),
        slices: None,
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
        elements: painter.elements,
    })
}

/// Reshapes texts with placeholders for the page they are painted on.
struct FieldPaint<'f> {
    typesetter: Typesetter<'f>,
    facts: &'f Facts,
}

impl FieldPaint<'_> {
    /// `leaf` with the values of page `page`, when they differ from the
    /// text it was laid out with.
    fn text(
        &mut self,
        tree: &BoxTree,
        id: BoxId,
        leaf: &TextLeaf,
        page: usize,
    ) -> Result<Option<TextLeaf>, Error> {
        let Some(fields) = leaf.fields.as_ref() else {
            return Ok(None);
        };
        let Some(text) = self.facts.changed_text(fields, page, tree.max_text_bytes)? else {
            return Ok(None);
        };
        let width = tree.node(id).layout.content_box_width();
        leaf.with_resolved_text(&mut self.typesetter, &text, width)
            .map(Some)
    }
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
    let mut region_links = BTreeMap::new();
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
            scopes: Vec::new(),
            outlines: Vec::new(),
            slices: Some(&mut slices),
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
        if let Some(background) = template.background.filter(|_| !is_covered) {
            painter.mark(Mark::Artifact(ArtifactKind::Background));
            painter.rect(0.0, 0.0, template.width, template.height, background);
        }
        if let Some(gradient) = &template.gradient {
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
        if let Some(letterhead) = page
            .look
            .letterhead
            .and_then(|letterhead| tree.letterheads.get(letterhead))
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
                        for link in &paint.links {
                            region_links
                                .entry(link.key)
                                .or_insert_with(|| link.alt.clone());
                        }
                    }
                    painter.extend_ref(paint)?;
                }
                PreparedRegion::Dynamic {
                    root,
                    position,
                    artifact,
                } => {
                    let links_before = painter.links.len();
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
                        for link in &painter.links[links_before..] {
                            region_links
                                .entry(link.key)
                                .or_insert_with(|| link.alt.clone());
                        }
                    }
                }
            }
        }
        for fragment in &page.fragments {
            painter.fragment(fragment);
        }
        painter.leave_scopes(None);
        painter.draw_outlines(0);
        if faded {
            painter.end_group();
        }
        if let Some(error) = painter.error {
            return Err(error);
        }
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
    Ok(tags.map(|tags| tags.into_structure(figures, region_links)))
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
    /// The open overflow clips and opacity groups, outermost first.
    scopes: Vec<Scope>,
    /// Outlines still to be drawn, in the order of their boxes.
    outlines: Vec<PendingOutline>,
    /// `None` for headers and footers, whose boxes are never split.
    slices: Option<&'t mut Slices<'f>>,
}

/// An open overflow clip or opacity group.
struct Scope {
    id: BoxId,
    /// `None` for an opacity group.
    clip: Option<OverflowClip>,
    /// How many outlines were pending before it: those after are inside.
    outlines: usize,
}

struct OverflowClip {
    /// The rectangle around the padding box, for link annotations; an empty
    /// clip hides all links.
    bounds: Option<Bounds>,
    /// The fragment of the box it belongs to, and whether that is the first
    /// and the last one.
    area: (Bounds, bool, bool),
}

struct PendingOutline {
    id: BoxId,
    artifact: ArtifactKind,
    lines: Borders,
}

impl Painter<'_, '_> {
    /// Starts a run of items with `mark` in tagged documents; an empty run
    /// before it is dropped.
    fn mark(&mut self, mark: Mark) {
        if self.tagged {
            self.push_span(self.items.len(), mark);
        }
    }

    /// Starts a run with `mark` at item `start`, the end of the items so far.
    fn push_span(&mut self, start: usize, mark: Mark) {
        if self.marks.last().is_some_and(|last| last.start >= start) {
            self.marks.pop();
        }
        if self.marks.last().is_none_or(|last| last.mark != mark) {
            self.marks.push(MarkSpan { start, mark });
        }
    }

    /// The mark of box `id`'s text or image.
    fn content_mark(&self, id: BoxId) -> Mark {
        match (self.artifact, self.tags) {
            (Some(kind), _) => Mark::Artifact(kind),
            (None, Some(tags)) if tags.is_artifact(id) => Mark::Artifact(ArtifactKind::Layout),
            _ => Mark::Content(key(id)),
        }
    }

    fn figure(&self, id: BoxId) -> Option<usize> {
        if self.artifact.is_some() {
            return None;
        }
        self.tags.and_then(|tags| tags.figure(id))
    }

    fn figure_rect(&mut self, figure: usize, edges: [f32; 4]) {
        let Some(figures) = &mut self.figures else {
            return;
        };
        let [left, top, right, bottom] = edges;
        if !edges.iter().all(|edge| edge.is_finite()) || right <= left || bottom <= top {
            return;
        }
        let entry = figures.entry(figure).or_insert(Some(FigureBounds {
            page: self.page,
            edges,
        }));
        if let Some(bounds) = entry {
            if bounds.page != self.page {
                *entry = None;
            } else {
                bounds.edges = [
                    bounds.edges[0].min(left),
                    bounds.edges[1].min(top),
                    bounds.edges[2].max(right),
                    bounds.edges[3].max(bottom),
                ];
            }
        }
    }

    /// Paints with `paint` as an artifact of `kind`.
    fn as_artifact(&mut self, kind: ArtifactKind, paint: impl FnOnce(&mut Self)) {
        let previous = self.artifact.replace(kind);
        paint(self);
        self.artifact = previous;
    }

    /// Appends items painted elsewhere, such as a page's cached static header
    /// or footer, with their marks.
    fn extend_ref(&mut self, paint: &PagePaint) -> Result<(), Error> {
        let offset = self.items.len();
        let count = paint.items.len();
        self.glyphs
            .append_ref(&paint.glyphs, &paint.items, &mut self.items)?;
        for (index, span) in paint.marks.iter().enumerate() {
            let end = paint.marks.get(index + 1).map_or(count, |next| next.start);
            if span.start >= end {
                continue;
            }
            self.push_span(offset + span.start, span.mark);
        }
        self.links.extend_from_slice(&paint.links);
        self.elements.extend_from_slice(&paint.elements);
        Ok(())
    }

    /// Records the clickable area of this link or element fragment.
    fn navigate(&mut self, id: BoxId, x: f32, y: f32, height: f32) {
        let node = self.tree.node(id);
        let Some(nav) = node.nav() else {
            return;
        };
        let area = Bounds {
            x,
            y,
            width: node.layout.size.width,
            height,
        };
        self.element(nav.element.as_ref(), area);
        if let Some(target) = &nav.link
            && let Some(bounds) = self.visible_link_area(area)
        {
            let alt = match self.tags {
                Some(tags) => tags.link_alt(id).map(str::to_owned),
                None if self.tagged => Some(link_alt(self.tree, id, target, None)),
                None => None,
            };
            self.links.push(LinkArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                target: target.clone(),
                key: key(id),
                alt,
            });
        }
    }

    /// Records where a fragment of an element is for a live preview.
    fn element(&mut self, element: Option<&Arc<ElementData>>, area: Bounds) {
        if self.tree.records_elements
            && let Some(element) = element
            && let Some(bounds) = self.visible_link_area(area)
        {
            // A paragraph consists of a box and the lines inside of it.
            let is_recorded = self.elements.last().is_some_and(|last| {
                Arc::ptr_eq(&last.element, element)
                    && last.x <= bounds.x
                    && last.y <= bounds.y
                    && last.x + last.width >= bounds.x + bounds.width
                    && last.y + last.height >= bounds.y + bounds.height
            });
            if is_recorded {
                return;
            }
            self.elements.push(ElementArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                element: Arc::clone(element),
            });
        }
    }

    fn visible_link_area(&self, mut bounds: Bounds) -> Option<Bounds> {
        for clip in self.scopes.iter().filter_map(|scope| scope.clip.as_ref()) {
            let clip = clip.bounds?;
            let right = (bounds.x + bounds.width).min(clip.x + clip.width);
            let bottom = (bounds.y + bounds.height).min(clip.y + clip.height);
            bounds.x = bounds.x.max(clip.x);
            bounds.y = bounds.y.max(clip.y);
            bounds.width = right - bounds.x;
            bounds.height = bottom - bounds.y;
        }
        (bounds.width > 0.0 && bounds.height > 0.0).then_some(bounds)
    }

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
                self.navigate(fragment.node, fragment.x, fragment.y, fragment.height);
                self.push_opacity(fragment.node, self.tree.node(fragment.node).style.opacity);
                self.decoration(
                    fragment.node,
                    fragment.x,
                    fragment.y,
                    fragment.height,
                    *first,
                    *last,
                );
                let bounds = Bounds {
                    x: fragment.x,
                    y: fragment.y,
                    width: self.tree.node(fragment.node).layout.size.width,
                    height: fragment.height,
                };
                self.push_overflow_clip(fragment.node, bounds, *first, *last);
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
                let repeated = self.tags.is_some() && !self.seen.insert(fragment.node);
                if repeated {
                    self.as_artifact(ArtifactKind::Pagination, |painter| {
                        painter.subtree(fragment.node, fragment.x, fragment.y);
                    });
                } else {
                    self.subtree(fragment.node, fragment.x, fragment.y);
                }
            }
            FragmentKind::Positioned => {
                self.draw_outlines_below(fragment.node);
                self.subtree(fragment.node, fragment.x, fragment.y);
            }
            FragmentKind::Totals { texts, .. } => {
                let texts = texts.clone();
                self.as_artifact(ArtifactKind::Pagination, |painter| {
                    painter.totals(fragment.node, fragment.x, fragment.y, texts);
                });
            }
        }
    }

    /// Ends the clips and groups of the boxes `fragment` is not inside; all
    /// of them without a fragment.
    fn leave_scopes(&mut self, fragment: Option<&Fragment>) {
        while let Some(scope) = self.scopes.last() {
            if fragment.is_some_and(|fragment| self.is_inside(scope.id, fragment)) {
                break;
            }
            self.pop_scope();
        }
    }

    /// Whether `fragment` is content of box `outer`: its lines, or a
    /// fragment of a descendant. An absolutely positioned box is inside the
    /// boxes around its containing block, as CSS clips it.
    fn is_inside(&self, outer: BoxId, fragment: &Fragment) -> bool {
        let tree = self.tree;
        let mut current = match fragment.kind {
            FragmentKind::Lines { .. } => Some(fragment.node),
            FragmentKind::Positioned => self.containing_block(fragment.node),
            FragmentKind::Box { .. }
            | FragmentKind::Atomic { .. }
            | FragmentKind::Totals { .. } => tree.node(fragment.node).parent,
        };
        while let Some(id) = current {
            if id == outer {
                return true;
            }
            current = tree.node(id).parent;
        }
        false
    }

    /// The box absolutely positioned box `id` is hoisted to: the closest one
    /// around it that such boxes are hoisted to at all, since a box always
    /// takes over every one inside it. Its style does not tell: table rows
    /// can be `relative` and never take any.
    fn containing_block(&self, id: BoxId) -> Option<BoxId> {
        let tree = self.tree;
        let mut current = tree.node(id).parent;
        while let Some(ancestor) = current {
            let node = tree.node(ancestor);
            if !node.hoisted().is_empty() {
                debug_assert!(node.hoisted().contains(&id));
                return Some(ancestor);
            }
            current = node.parent;
        }
        None
    }

    /// The opacity of box `id` when it is painted. An absolutely positioned
    /// box is outside of the groups between it and its containing block and
    /// takes their opacities along.
    fn opacity(&self, id: BoxId) -> f32 {
        let node = self.tree.node(id);
        let mut opacity = node.style.opacity;
        if node.is_out_of_flow() {
            let mut current = node.parent;
            while let Some(ancestor) = current {
                let node = self.tree.node(ancestor);
                // The containing block, see `containing_block`.
                if !node.hoisted().is_empty() {
                    break;
                }
                opacity *= node.style.opacity;
                current = node.parent;
            }
        }
        opacity
    }

    /// Starts the group of box `id` if it has an `opacity` below 1.
    fn push_opacity(&mut self, id: BoxId, opacity: f32) -> bool {
        if opacity >= 1.0 {
            return false;
        }
        self.items.push(DisplayItem::PushOpacity(opacity));
        self.scopes.push(Scope {
            id,
            clip: None,
            outlines: self.outlines.len(),
        });
        true
    }

    /// The corner radii of a fragment of box `id` `height` tall.
    fn radii(&self, id: BoxId, first: bool, last: bool, height: f32) -> Radii {
        let node = self.tree.node(id);
        let Some(decoration) = node
            .decoration
            .as_deref()
            .filter(|decoration| decoration.has_radius())
        else {
            return Radii::default();
        };
        let size = node.layout.size;
        Radii::resolve(&decoration.radii, size.width, size.height, node.font_size)
            .slice(first, last)
            .fit(size.width, height)
    }

    /// Starts a padding-box clip when this fragment hides or clips its overflow.
    fn push_overflow_clip(&mut self, id: BoxId, bounds: Bounds, first: bool, last: bool) -> bool {
        let node = self.tree.node(id);
        let overflow = node.style.overflow;
        if overflow == crate::style::Overflow::Visible {
            return false;
        }
        let border = node.layout.border;
        let insets = [
            if first { border.top } else { 0.0 },
            border.right,
            if last { border.bottom } else { 0.0 },
            border.left,
        ];
        let radii = self.radii(id, first, last, bounds.height).inset(insets);
        // A box without a padding box shows none of its content.
        let padding_box = bounds.inset(insets);
        let path = padding_box.map_or_else(VectorPath::default, |inner| {
            shapes::rounded_path(inner, &radii)
        });
        self.items.push(DisplayItem::PushClip(path));
        self.scopes.push(Scope {
            id,
            clip: Some(OverflowClip {
                bounds: padding_box,
                area: (bounds, first, last),
            }),
            outlines: self.outlines.len(),
        });
        true
    }

    /// Ends the innermost clip or group, after the outlines inside of it.
    fn pop_scope(&mut self) {
        self.draw_outlines(0);
        match self.scopes.pop() {
            Some(Scope { clip: Some(_), .. }) => self.items.push(DisplayItem::PopClip),
            Some(Scope { clip: None, .. }) => self.end_group(),
            None => {}
        }
    }

    /// Ends the items of the innermost opacity group; a group without items
    /// leaves nothing behind.
    fn end_group(&mut self) {
        if !matches!(self.items.last(), Some(DisplayItem::PushOpacity(_))) {
            self.items.push(DisplayItem::PopOpacity);
            return;
        }
        self.items.pop();
        while self
            .marks
            .last()
            .is_some_and(|mark| mark.start > self.items.len())
        {
            self.marks.pop();
        }
    }

    /// The index of the first pending outline inside the innermost clip or
    /// group.
    fn first_inner_outline(&self) -> usize {
        let first = self.scopes.last().map_or(0, |scope| scope.outlines);
        first.min(self.outlines.len())
    }

    /// Draws the pending outlines from index `from` on that are inside the
    /// innermost clip or group.
    fn draw_outlines(&mut self, from: usize) {
        let from = from
            .max(self.first_inner_outline())
            .min(self.outlines.len());
        for PendingOutline {
            artifact, lines, ..
        } in self.outlines.split_off(from)
        {
            self.mark(Mark::Artifact(artifact));
            lines.paint(&mut self.items);
        }
    }

    /// Draws the outlines of the box that positioned box `id` belongs to
    /// and of its content: the positioned box is above them.
    fn draw_outlines_below(&mut self, id: BoxId) {
        if self.outlines.is_empty() {
            return;
        }
        let Some(container) = self.containing_block(id) else {
            return;
        };
        let inside = |mut id: BoxId| loop {
            if id == container {
                break true;
            }
            match self.tree.node(id).parent {
                Some(parent) => id = parent,
                None => break false,
            }
        };
        // The content of the box came last, and so did its outlines.
        let below = self.outlines[self.first_inner_outline()..]
            .iter()
            .rev()
            .take_while(|outline| inside(outline.id))
            .count();
        self.draw_outlines(self.outlines.len() - below);
        self.draw_outline_of_clip(container);
    }

    /// Draws the outline of box `id` if it is still pending and the clip of
    /// that box is the innermost one, which does not apply to it: the clip
    /// ends for the outline and starts again.
    fn draw_outline_of_clip(&mut self, id: BoxId) {
        let Some(&Scope {
            id: clip,
            clip:
                Some(OverflowClip {
                    area: (bounds, first, last),
                    ..
                }),
            outlines,
        }) = self.scopes.last()
        else {
            return;
        };
        let own = outlines.wrapping_sub(1);
        if clip != id
            || self
                .outlines
                .get(own)
                .is_none_or(|outline| outline.id != id)
        {
            return;
        }
        self.pop_scope();
        self.draw_outlines(own);
        self.push_overflow_clip(id, bounds, first, last);
    }

    /// A running-total row: its label and empty cells as built, its sum
    /// cells with the texts shaped for this page.
    fn totals(&mut self, row: BoxId, x: f32, y: f32, texts: Range<usize>) {
        let tree = self.tree;
        let Some((_, generated)) = tree.generated_row(row) else {
            return;
        };
        self.overrides = generated
            .cells
            .iter()
            .filter(|cell| cell.content == TotalsContent::Sum)
            .map(|cell| cell.text)
            .zip(texts)
            .collect();
        self.subtree(row, x, y);
        self.overrides.clear();
    }

    /// The text of `leaf` with page `page`'s values, if it has placeholders
    /// whose values differ from those it was laid out with.
    fn field_text(&mut self, id: BoxId, leaf: &TextLeaf, page: usize) -> Option<TextLeaf> {
        let tree = self.tree;
        match self.fields.as_mut()?.text(tree, id, leaf, page) {
            Ok(leaf) => leaf,
            Err(error) => {
                self.error.get_or_insert_with(|| error.at(tree.path(id)));
                None
            }
        }
    }

    /// Background and borders of a box fragment `height` tall; the top
    /// border belongs to the first fragment, the bottom border to the last.
    fn decoration(&mut self, id: BoxId, x: f32, y: f32, height: f32, first: bool, last: bool) {
        let node = self.tree.node(id);
        let Some(decoration) = node
            .decoration
            .as_deref()
            .filter(|decoration| decoration.is_visible())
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
        if let Some(background) = decoration.background.filter(|_| !is_covered) {
            shapes::background(&mut self.items, bounds, &radii, background);
        }
        if let Some(gradient) = gradient {
            // The whole box, of which this fragment shows a slice.
            let (offset, whole) = self
                .slices
                .as_deref_mut()
                .filter(|_| !(first && last))
                .and_then(|slices| slices.slice(self.tree, id, self.page))
                .unwrap_or((0.0, height));
            let border_box = Bounds {
                y: y - offset,
                height: whole,
                ..bounds
            };
            let padding_box =
                border_box.inset([border.top, border.right, border.bottom, border.left]);
            gradient::background(
                &mut self.items,
                bounds,
                &radii,
                gradient,
                padding_box.unwrap_or(border_box),
            );
        }
        let [top, right, bottom, left] = decoration.borders;
        Borders {
            bounds,
            widths: [
                if first { border.top } else { 0.0 },
                border.right,
                if last { border.bottom } else { 0.0 },
                border.left,
            ],
            colors: [top.filter(|_| first), right, bottom.filter(|_| last), left],
            line: decoration.line,
            radii,
        }
        .paint(&mut self.items);
    }

    /// Lines `range` of `leaf`, the text of box `id`, at `x`; `top` is the
    /// top of the first line.
    fn lines(&mut self, id: BoxId, leaf: &TextLeaf, x: f32, top: f32, range: Range<usize>) {
        let layout = &self.tree.node(id).layout;
        let content_x = x + layout.border.left + layout.padding.left;
        let lines = &leaf.lines.lines;
        let Some(first_top) = lines.get(range.start).map(|line| line.top) else {
            return;
        };
        let content = self.tagged.then(|| self.content_mark(id));
        let figure = if self.tagged { self.figure(id) } else { None };
        let paragraph = leaf
            .lines
            .paragraph
            .as_deref()
            .unwrap_or(&leaf.shaped().paragraph);
        for line in lines.get(range).unwrap_or(&[]) {
            let line_top = top + (line.top - first_top);
            let baseline = line_top + line.baseline;
            if let Some(figure) = figure {
                let left = content_x + line.x;
                self.figure_rect(
                    figure,
                    [left, line_top, left + line.width, line_top + line.height],
                );
            }
            let runs = match leaf.inline.as_deref() {
                Some(inline) => {
                    self.inline_line(id, inline, paragraph, (lines, line), (content_x, line_top))
                }
                None => {
                    if let Some(content) = content {
                        self.push_span(self.items.len(), content);
                    }
                    paragraph.emit_glyph_runs(
                        line,
                        content_x,
                        baseline,
                        leaf.fill,
                        &mut self.glyphs,
                        &mut self.items,
                    )
                }
            };
            if let Err(error) = runs {
                self.error
                    .get_or_insert_with(|| error.at(self.tree.path(id)));
                return;
            }
            // Decorations span the line's content without hanging spaces,
            // over the glyphs, as browsers paint them. Like those of inline
            // text, they are layout artifacts.
            if leaf.inline.is_none()
                && let Some(decorations) = leaf.decorations.as_deref()
            {
                self.mark(Mark::Artifact(
                    self.artifact.unwrap_or(ArtifactKind::Layout),
                ));
                for decoration in decorations {
                    self.rect(
                        content_x + line.x,
                        baseline + decoration.offset,
                        line.width,
                        decoration.thickness,
                        decoration.fill,
                    );
                }
            }
        }
    }

    /// A line of inline text, one of `lines`, whose content starts at
    /// `content_x` and whose top is at `top`.
    fn inline_line(
        &mut self,
        id: BoxId,
        inline: &InlineContent,
        paragraph: &ShapedParagraph,
        (lines, line): (&[Line], &Line),
        (content_x, top): (f32, f32),
    ) -> Result<(), Error> {
        let at = InlineLine {
            id,
            inline,
            paragraph,
            lines,
            line,
            x: content_x,
            baseline: top + line.baseline,
        };
        // In visual order.
        let mut pieces = Vec::with_capacity(line.fragments.len());
        for fragment in &line.fragments {
            let run = paragraph.runs.get(fragment.run);
            let (Some(run), Some(part)) = (run, at.part(fragment)) else {
                return Err(Error::new(
                    ErrorCode::Internal,
                    "missing inline paint style",
                ));
            };
            pieces.push(InlinePiece {
                fragment,
                run,
                part,
            });
        }
        self.mark(self.layout_mark());
        let mut link_fragment: Option<(u32, Bounds)> = None;
        // Merge only adjacent areas belonging to the same link on this line.
        for piece in &pieces {
            let InlinePiece { fragment, part, .. } = piece;
            if fragment.width <= 0.0 {
                continue;
            }
            self.span_backgrounds(&at, piece, 0);
            let x = at.left(fragment);
            match (link_fragment.take(), part.link) {
                (Some((owner, mut bounds)), Some(next))
                    if owner == next && x <= bounds.x + bounds.width + 1e-3 =>
                {
                    bounds.width = bounds.width.max(x + fragment.width - bounds.x);
                    link_fragment = Some((owner, bounds));
                }
                (previous, next) => {
                    if let Some((owner, bounds)) = previous {
                        self.inline_link(id, inline, owner, bounds);
                    }
                    link_fragment = next.map(|owner| {
                        (
                            owner,
                            Bounds {
                                x,
                                y: top,
                                width: fragment.width,
                                height: line.height,
                            },
                        )
                    });
                }
            }
        }
        if let Some((owner, bounds)) = link_fragment {
            self.inline_link(id, inline, owner, bounds);
        }
        if self.tree.records_elements {
            self.inline_elements(
                inline,
                pieces
                    .iter()
                    .filter(|piece| piece.fragment.width > 0.0)
                    .map(|piece| {
                        let fragment = piece.fragment;
                        (piece.part.element, at.left(fragment), fragment.width)
                    }),
                (top, line.height),
            );
        }

        // Emit glyphs in source order while keeping their visual positions.
        pieces.sort_by_key(|piece| piece.fragment.clusters.start);
        let visible_end = pieces.last().map_or(0, |piece| piece.fragment.clusters.end);
        self.inline_pieces(&at, &pieces, 0, visible_end)
    }

    /// Records the elements of a line; `parts` are its fragments in visual
    /// order with their element, left edge and width.
    fn inline_elements(
        &mut self,
        inline: &InlineContent,
        parts: impl Iterator<Item = (Option<u32>, f32, f32)>,
        (y, height): (f32, f32),
    ) {
        let mut areas: Vec<(u32, Bounds)> = Vec::new();
        let mut last = None;
        for (element, x, width) in parts {
            if let Some(element) = element {
                match areas.last_mut() {
                    Some((owner, area)) if *owner == element && last == Some(element) => {
                        area.width = area.width.max(x + width - area.x);
                    }
                    _ => areas.push((
                        element,
                        Bounds {
                            x,
                            y,
                            width,
                            height,
                        },
                    )),
                }
            }
            last = element;
        }
        for (owner, area) in areas {
            let element = inline
                .tags
                .get(owner as usize)
                .and_then(|node| node.element.as_ref());
            self.element(element, area);
        }
    }

    fn inline_link(
        &mut self,
        paragraph: BoxId,
        inline: &InlineContent,
        owner: u32,
        bounds: Bounds,
    ) {
        let Some(link) = inline
            .tags
            .get(owner as usize)
            .and_then(|node| node.link.as_ref())
        else {
            return;
        };
        if let Some(bounds) = self.visible_link_area(bounds) {
            self.links.push(LinkArea {
                x: bounds.x,
                y: bounds.y,
                width: bounds.width,
                height: bounds.height,
                target: link.target.clone(),
                key: inline_key(paragraph, owner),
                alt: self.tagged.then(|| link.label.clone()),
            });
        }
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
        let round = !radii.is_zero();
        if round {
            let content = Bounds {
                x: content_x,
                y: content_y,
                width,
                height,
            };
            self.items
                .push(DisplayItem::PushClip(shapes::rounded_path(content, &radii)));
        }
        self.items.push(DisplayItem::Image(Box::new(ImageItem {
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
        })));
        if round {
            self.items.push(DisplayItem::PopClip);
        }
    }

    /// A whole box with its in-flow and positioned descendants; `x` and `y`
    /// are its border-box origin, including its own relative offset.
    fn subtree(&mut self, id: BoxId, x: f32, y: f32) {
        let node = self.tree.node(id);
        if node.is_hidden() {
            return;
        }
        let height = node.layout.size.height;
        self.navigate(id, x, y, height);
        let faded = self.push_opacity(id, self.opacity(id));
        let outlines = self.outlines.len();
        self.decoration(id, x, y, height, true, true);
        let bounds = Bounds {
            x,
            y,
            width: node.layout.size.width,
            height,
        };
        let clipped = self.push_overflow_clip(id, bounds, true, true);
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
            BoxKind::Image(leaf) => self.image(id, leaf, x, y),
            BoxKind::Container => {}
            BoxKind::Table(table) => {
                // Rows first, then cells, so cells spanning rows stay on top.
                // A row with an opacity comes with its cells.
                for row in &table.rows {
                    let row_node = self.tree.node(row.id);
                    if row_node.is_hidden() {
                        continue;
                    }
                    let layout = &row_node.layout;
                    let (row_x, row_y) = (x + layout.location.x, y + layout.location.y);
                    self.navigate(row.id, row_x, row_y, layout.size.height);
                    if !row_node.has_opacity() {
                        self.decoration(row.id, row_x, row_y, layout.size.height, true, true);
                    } else if row.cells.is_empty() {
                        self.push_row_group(row.id, x, y);
                        self.pop_scope();
                    }
                }
            }
        }
        let mut row_group = None;
        painted_children(self.tree, id, x, y, |child, child_x, child_y| {
            let row = self.row_with_opacity(id, child);
            if row != row_group {
                if row_group.is_some() {
                    self.pop_scope();
                }
                if let Some(row) = row {
                    self.push_row_group(row, x, y);
                }
                row_group = row;
            }
            if has_hoisted && self.tree.node(child).is_out_of_flow() {
                self.draw_outlines(outlines);
                self.draw_outline_of_clip(id);
            }
            self.subtree(child, child_x, child_y);
        });
        if row_group.is_some() {
            self.pop_scope();
        }
        if clipped {
            self.pop_scope();
        }
        if faded {
            self.pop_scope();
        }
    }

    /// The row of `cell`, a box painted for box `table`, if that row is a
    /// group with its cells.
    fn row_with_opacity(&self, table: BoxId, cell: BoxId) -> Option<BoxId> {
        let cell = self.tree.node(cell);
        if cell.is_out_of_flow() || self.tree.node(table).table().is_none() {
            return None;
        }
        cell.parent.filter(|&row| self.tree.node(row).has_opacity())
    }

    /// Starts the group of `row` with its background and borders; `x` and
    /// `y` are the origin of its table.
    fn push_row_group(&mut self, row: BoxId, x: f32, y: f32) {
        let node = self.tree.node(row);
        let layout = &node.layout;
        self.push_opacity(row, node.style.opacity);
        self.decoration(
            row,
            x + layout.location.x,
            y + layout.location.y,
            layout.size.height,
            true,
            true,
        );
    }
}
