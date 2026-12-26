//! Block, flex and grid layout with pagination (D-03).
//!
//! 1. `tree`: the box tree, one node per page and IR node in an index arena
//!    (D-11), with sizing properties converted from the computed styles
//!    (`box_style`), every text node shaped once (`text`) and image nodes
//!    as replaced boxes sized from their headers (`image`). Headers and
//!    footers are subtrees of their own (`template`); texts with
//!    placeholders are shaped with estimated values (`fields`).
//! 2. `sizing`: block, flexbox and grid layout on that tree. Text leaves use the text
//!    pipeline (min-content, max-content, height for a width). Headers and
//!    footers are measured first; each page template is laid out once, at
//!    its content width.
//!    Boxes with `columns` are laid out in the width of a column.
//! 3. `flow`: how each sized box fragments (children, lines, bands, columns,
//!    atomic).
//! 4. `paginate`: the region protocol with continuation state from Spike A:
//!    pages of each template are filled until its content is placed, with
//!    keep and break rules and wrap diagnostics, in the content area its
//!    header and footer leave.
//! 5. `fields` and `regions`: the facts of every page (numbers, counts,
//!    markers and anchor pages); headers and footers are filled with them and
//!    painted per page. When a header or footer needs more room than was
//!    reserved, or a text with placeholders in the content changes, the
//!    document is laid out again until stable or the pass limit is reached.
//! 6. `structure`: tagged documents get a structure tree in document
//!    order using the resolved layout and its page fields.
//! 7. `paint`: page fragments become the display list. Running sums of
//!    tables are shaped for each page in between (`table`). Painting marks
//!    every item as the content of a box or as an artifact.

mod box_style;
mod columns;
mod fields;
mod flow;
mod geometry;
mod image;
mod inline;
mod paginate;
mod paint;
mod paint_style;
mod placements;
mod regions;
mod shaping;
mod sizing;
mod structure;
mod table;
mod template;
mod text;
mod transform;
mod tree;

use std::collections::HashSet;
use std::ops::Range;

use crate::assets::Assets;
use crate::diagnostic::WrapDiagnostic;
use crate::display::{Anchor, DisplayPage, OutlineEntry, Structure};
use crate::error::{Error, ErrorCode};
use crate::ir::Document;
use crate::parallel::Parallel;
use crate::style::DocumentStyles;
use crate::text::{TextContext, Typesetter};
use crate::warning::{Warning, WarningCode};
use fields::Facts;
use flow::EPSILON;
use paginate::{Pagination, paginate};
use paint::paint;
use regions::{RegionMeasurements, measure_regions};
use template::{Area, Place};
use tree::BoxTree;

/// The legacy cap for documents with only page numbers, counts or markers.
/// These fields may still be filled when painting the last layout.
const MAX_PASSES: usize = 3;

/// References can move other targets when they wrap, so allow additional
/// passes. A document with references must reach a fixed point before output.
const MAX_REFERENCE_PASSES: usize = 8;

/// What a layout is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    Pdf,
    /// The document viewer's own rasterizer.
    #[cfg_attr(
        not(feature = "viewer"),
        allow(dead_code, reason = "only the viewer has this purpose")
    )]
    Viewer,
    /// A live preview, which also needs to know where elements are.
    #[cfg_attr(
        not(feature = "live-preview"),
        allow(dead_code, reason = "only the preview has this purpose")
    )]
    Preview,
}

/// Final layout. The writer consumes it while painting, releasing the tree,
/// pagination and text before the PDF output serializes the finished document.
pub(crate) struct Prepared {
    tree: BoxTree,
    pagination: Pagination,
    facts: Facts,
    tags: Option<structure::Tagging>,
    totals: Vec<text::TextLeaf>,
    pub(crate) anchors: Vec<Anchor>,
    pub(crate) outline: Vec<OutlineEntry>,
    pub(crate) diagnostics: Vec<WrapDiagnostic>,
    pub(crate) warnings: Vec<Warning>,
}

impl Prepared {
    pub(crate) fn svg_placements(
        &self,
        candidates: &mut [(u32, u8)],
        cancel: &crate::cancel::CancelToken,
    ) -> Result<(), Error> {
        paint::count_images(&self.tree, &self.pagination, candidates, cancel)
    }

    pub(crate) fn page_count(&self) -> usize {
        self.pagination.pages.len()
    }

    pub(crate) fn page_size(&self, index: usize) -> Option<(f32, f32)> {
        let template = self
            .tree
            .templates
            .get(self.pagination.pages.get(index)?.template)?;
        Some((template.width, template.height))
    }

    pub(crate) fn paint(
        self,
        text: TextContext<'_>,
        mut emit: impl FnMut(usize, &DisplayPage),
    ) -> Result<Option<Structure>, Error> {
        self.paint_with(text, |index, page| {
            emit(index, page);
            Ok(())
        })
    }

    pub(crate) fn paint_with(
        self,
        text: TextContext<'_>,
        emit: impl FnMut(usize, &mut DisplayPage) -> Result<(), Error>,
    ) -> Result<Option<Structure>, Error> {
        self.paint_pages(text, &(0..usize::MAX), emit)
    }

    /// [`Self::paint_with`] for the pages in `pages` only.
    pub(crate) fn paint_pages(
        mut self,
        text: TextContext<'_>,
        pages: &Range<usize>,
        mut emit: impl FnMut(usize, &mut DisplayPage) -> Result<(), Error>,
    ) -> Result<Option<Structure>, Error> {
        paint(
            &mut self.tree,
            &self.pagination,
            &self.totals,
            &self.facts,
            text,
            self.tags,
            pages,
            &mut emit,
        )
    }
}

pub(crate) fn prepare(
    document: &Document,
    styles: DocumentStyles,
    text: TextContext<'_>,
    parallel: Parallel<'_>,
    assets: &Assets,
    purpose: Purpose,
) -> Result<Prepared, Error> {
    let Run {
        mut tree,
        mut pagination,
        facts,
        regions,
        final_fields,
    } = run(document, styles, text, parallel, assets)?;
    #[cfg(not(rentnerpdf_layout_viewer))]
    let tags = (purpose == Purpose::Pdf && document.is_tagged())
        .then(|| structure::build(&tree, document.meta.lang.as_deref(), final_fields));
    #[cfg(rentnerpdf_layout_viewer)]
    let tags = {
        let _ = final_fields;
        None
    };
    tree.records_elements = purpose == Purpose::Preview;
    let totals = table::shape_totals(&tree, &mut pagination, text, parallel)?;
    let (anchors, outline) =
        placements::navigation(&tree, &pagination, regions.positions, text.cancel)?;
    let diagnostics = pagination
        .diagnostics
        .iter()
        .map(|diagnostic| {
            WrapDiagnostic::new(
                diagnostic.page,
                tree.path(diagnostic.node),
                diagnostic.reason,
            )
        })
        .collect();
    let warnings = missing_glyphs(&tree);
    Ok(Prepared {
        tree,
        pagination,
        facts,
        tags,
        totals,
        anchors,
        outline,
        diagnostics,
        warnings,
    })
}

#[cfg(test)]
struct LayoutOutput {
    display: crate::display::DisplayList,
}

#[cfg(test)]
fn layout(
    document: &Document,
    styles: DocumentStyles,
    text: TextContext<'_>,
    parallel: Parallel<'_>,
    assets: &Assets,
) -> Result<LayoutOutput, Error> {
    let mut layout = prepare(document, styles, text, parallel, assets, Purpose::Pdf)?;
    let anchors = std::mem::take(&mut layout.anchors);
    let outline = std::mem::take(&mut layout.outline);
    let mut pages = Vec::new();
    layout.paint(text, |_, page| pages.push(page.clone()))?;
    Ok(LayoutOutput {
        display: crate::display::DisplayList {
            pages,
            anchors,
            outline,
        },
    })
}

/// Characters listed in one `MISSING_GLYPH` warning at most.
const MAX_LISTED_CHARACTERS: usize = 16;

/// A `MISSING_GLYPH` warning for every text node with characters no font
/// covers, in document order; each character is reported once, at the
/// first node that has it.
fn missing_glyphs(tree: &BoxTree) -> Vec<Warning> {
    let mut reported: HashSet<char> = HashSet::new();
    let mut warnings = Vec::new();
    for (index, node) in tree.nodes.iter().enumerate() {
        let Some(leaf_index) = node.text_index() else {
            continue;
        };
        let leaf = tree.text_at(leaf_index);
        let new: Vec<char> = leaf
            .missing()
            .iter()
            .copied()
            .filter(|&c| reported.insert(c))
            .collect();
        if new.is_empty() {
            continue;
        }
        let mut listed: Vec<String> = new
            .iter()
            .take(MAX_LISTED_CHARACTERS)
            .map(|c| format!("U+{:04X} “{c}”", u32::from(*c)))
            .collect();
        if new.len() > MAX_LISTED_CHARACTERS {
            listed.push(format!("{} more", new.len() - MAX_LISTED_CHARACTERS));
        }
        let message = format!(
            "no registered font covers {}; register a font that does (they draw as empty boxes)",
            listed.join(", ")
        );
        let id = tree::BoxId::from_index(index);
        warnings.push(Warning::new(WarningCode::MissingGlyph, message).at(tree.path(id)));
    }
    warnings
}

/// A paginated document with the final measurements of its headers and footers.
struct Run {
    tree: BoxTree,
    pagination: Pagination,
    facts: Facts,
    regions: RegionMeasurements,
    /// Values painted on the last layout when the legacy pass limit is reached.
    final_fields: Vec<(tree::BoxId, fields::ResolvedText)>,
}

/// Builds, sizes and paginates `document`, again while headers, footers or
/// placeholders in the content change (bounded by the pass limit). The
/// computed styles are dropped once the box tree holds what layout needs:
/// a large data table has a style per cell.
fn run(
    document: &Document,
    styles: DocumentStyles,
    text: TextContext<'_>,
    parallel: Parallel<'_>,
    assets: &Assets,
) -> Result<Run, Error> {
    let mut tree = BoxTree::build(document, &styles, text, parallel, assets)?;
    drop(styles);
    tree.create_caches();
    let mut typesetter = Typesetter::new(text);
    // The height kept for each header and footer; it only grows, so the
    // passes converge.
    let mut reserved = vec![0.0_f32; tree.regions.len()];
    let has_references = !tree.reference_fields.is_empty();
    let max_passes = if has_references {
        MAX_REFERENCE_PASSES
    } else {
        MAX_PASSES
    };
    let mut pass = 1;
    loop {
        // Sizing has no checks of its own; check around its steps.
        text.cancel.check()?;
        tree.compute_region_sizes();
        for (index, region) in tree.regions.iter().enumerate() {
            if let Some(height) = reserved.get_mut(index) {
                *height = height.max(tree.node(region.root).layout.size.height);
            }
        }
        // A template shorter than a page ends on its first page: its page
        // box is as tall as that page's content area.
        let single = Place {
            first: true,
            last: true,
            odd: true,
        };
        let min_heights: Vec<f32> = tree
            .templates
            .iter()
            .map(|template| {
                let look = template.variants.look(single);
                tree.area(template, look, &reserved)
                    .map_or(0.0, Area::height)
            })
            .collect();
        tree.compute_page_sizes(&min_heights);
        text.cancel.check()?;
        tree.compute_flows();
        let pagination = paginate(&tree, &reserved, text.limits, text.cancel, text.progress)?;
        // Each page holds one set of running values per distinct marker name.
        if tree
            .marker_names
            .len()
            .checked_mul(pagination.pages.len())
            .is_none_or(|slots| slots > text.limits.max_nodes)
        {
            return Err(Error::new(
                crate::ErrorCode::LimitExceeded,
                "page marker entries exceed the document node limit",
            ));
        }
        let facts = fields::collect(&tree, &pagination);
        let pending = tree.pending_body_fields(&facts)?;
        let regions = measure_regions(&mut tree, &pagination, &facts, &mut typesetter)?;
        let mut again = !pending.is_empty();
        for (height, needed) in reserved.iter_mut().zip(&regions.heights) {
            if *needed > *height + EPSILON {
                *height = *needed;
                again = true;
            }
        }
        if !again || pass == max_passes {
            if has_references && again {
                return Err(Error::new(
                    ErrorCode::InvalidDocument,
                    format!(
                        "pagination did not converge after {max_passes} passes while resolving page references"
                    ),
                ));
            }
            facts.validate_references(&tree)?;
            tree.drop_caches();
            return Ok(Run {
                tree,
                pagination,
                facts,
                regions,
                final_fields: pending,
            });
        }
        tree.apply_body_fields(pending, &mut typesetter)?;
        tree.clear_caches();
        pass += 1;
    }
}

#[cfg(test)]
mod tests;
