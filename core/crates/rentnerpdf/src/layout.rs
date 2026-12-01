//! Block, flex and grid layout with pagination (D-03).
//!
//! 1. `tree`: the box tree, one node per page and IR node in an index arena
//!    (D-11), with Taffy styles converted from the computed styles
//!    (`taffy_style`), every text node shaped once (`text`) and image nodes
//!    as replaced boxes sized from their headers (`image`).
//! 2. `sizing`: Taffy's block, flexbox and grid algorithms on that tree
//!    through the low-level API; text leaves are measured by the text
//!    pipeline (min-content, max-content, height for a width). Each page
//!    template is laid out once, at its content width.
//! 3. `flow`: how each sized box fragments (children, lines, bands, atomic).
//! 4. `paginate`: the region protocol with continuation state from Spike A:
//!    pages of each template are filled until its content is placed, with
//!    keep and break rules and wrap diagnostics.
//! 5. `paint`: page fragments become the display list; running sums of
//!    tables are shaped for each page in between (`table`).

mod flow;
mod image;
mod paginate;
mod paint;
mod paint_style;
mod sizing;
mod table;
mod taffy_style;
mod text;
mod tree;

pub(crate) use paginate::WrapReason;

use crate::assets::Assets;
use crate::display::DisplayList;
use crate::error::Error;
use crate::ir::Document;
use crate::limits::Limits;
use crate::style::DocumentStyles;
use crate::text::FontRegistry;
use paginate::paginate;
use paint::paint;
use tree::BoxTree;

/// Why content moved to another page or was forced onto one, for one box.
/// `renderDetailed()` exposes these in Phase 2 ("why did this block move?").
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "renderDetailed() exposes wrap diagnostics in Phase 2 (D-03)"
)]
pub(crate) struct WrapDiagnostic {
    /// Index of the page in the output.
    pub(crate) page: usize,
    /// IR path of the box, for example `pages[0].children[3]`.
    pub(crate) path: String,
    pub(crate) reason: WrapReason,
}

pub(crate) struct LayoutOutput {
    pub(crate) display: DisplayList,
    #[allow(
        dead_code,
        reason = "renderDetailed() exposes wrap diagnostics in Phase 2 (D-03)"
    )]
    pub(crate) diagnostics: Vec<WrapDiagnostic>,
}

/// Lays out and paginates `document`.
///
/// # Errors
///
/// Font errors of text nodes (with their IR path) and
/// [`ErrorCode::LimitExceeded`](crate::ErrorCode::LimitExceeded) beyond
/// `limits.max_pages` pages.
pub(crate) fn layout(
    document: &Document,
    styles: &DocumentStyles,
    fonts: &FontRegistry,
    assets: &Assets,
    limits: &Limits,
) -> Result<LayoutOutput, Error> {
    let mut tree = BoxTree::build(document, styles, fonts, assets)?;
    tree.compute_sizes();
    tree.compute_flows();
    let mut pagination = paginate(&tree, limits)?;
    let texts = table::shape_totals(&tree, &mut pagination, fonts)?;
    let display = paint(&tree, &pagination, &texts);
    let diagnostics = pagination
        .diagnostics
        .iter()
        .map(|diagnostic| WrapDiagnostic {
            page: diagnostic.page,
            path: tree.path(diagnostic.node),
            reason: diagnostic.reason,
        })
        .collect();
    Ok(LayoutOutput {
        display,
        diagnostics,
    })
}

#[cfg(test)]
mod tests;
