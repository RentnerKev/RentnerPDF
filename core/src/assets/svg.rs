//! SVG assets: converted once by the engine's own SVG converter
//! ([`crate::svg`]) within the limits (D-14) into a vector drawing that the
//! PDF writer draws wherever the SVG's box is.
//!
//! - Nothing outside the markup is loaded: no files, URLs or system fonts.
//!   Raster images inside the SVG must be `data:` URLs. Their headers count
//!   toward both raster pixel budgets. SVG documents nested as images are not drawn.
//! - Text uses the engine's fonts through its own text pipeline (`serif`,
//!   `sans-serif`, `monospace` and unknown families select the default
//!   family). It is embedded as real, selectable text. Families without a
//!   registered font are `UNREGISTERED_FONT` warnings.
//! - Features the converter does not draw are `UNSUPPORTED_SVG_FEATURE`
//!   warnings, kept with the asset so every render reports them.

use std::collections::BTreeSet;

use crate::display::Drawing;
use crate::error::Error;
use crate::style::{ObjectFit, ObjectPosition};
use crate::svg::{self, AspectRatio};
use crate::text::TextContext;

/// A converted SVG that layout sizes and the PDF writer draws.
#[derive(Debug)]
pub(crate) struct SvgImage {
    pub(crate) drawing: Drawing,
    /// Natural width and height in CSS pixels (SVG user units).
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Whether that size is its own and not the one of its `viewBox`.
    pub(crate) is_sized: bool,
    /// The size of its `viewBox`. A drawing without one has no ratio to keep
    /// behind a box.
    pub(crate) view_box: Option<(f32, f32)>,
    /// How the SVG fits a box of another aspect ratio when no `object-fit`
    /// says otherwise: its `preserveAspectRatio` (default: centered,
    /// contained).
    pub(crate) fit: ObjectFit,
    pub(crate) position: ObjectPosition,
    /// Messages of the `UNSUPPORTED_SVG_FEATURE` warnings.
    pub(crate) warnings: Vec<String>,
    /// Font families that text asks for and no registered font has.
    pub(crate) unregistered_families: BTreeSet<String>,
    /// Approximate memory the converted SVG holds, for the cache budget.
    pub(crate) cost: usize,
    /// Pixels charged during conversion, also counted on cache hits.
    pub(crate) pixels: u64,
}

/// Converts SVG markup (UTF-8, not gzip-compressed).
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`](crate::ErrorCode::UnsupportedImage) for
/// markup the converter cannot read,
/// [`ErrorCode::LimitExceeded`](crate::ErrorCode::LimitExceeded) beyond
/// `max_svg_elements`, `max_text_bytes` or, for raster images inside the
/// SVG, `max_image_pixels` or the remaining render pixel budget.
pub(crate) fn read(
    source: &[u8],
    text: TextContext<'_>,
    remaining_pixels: u64,
) -> Result<SvgImage, Error> {
    let converted = svg::convert(source, text, remaining_pixels)?;
    let (fit, position) = fit(converted.aspect);
    let families = &converted.unregistered_families;
    let cost = families
        .iter()
        .map(|family| size_of::<String>() + family.len())
        .fold(converted.cost, usize::saturating_add)
        .saturating_add(source.len());
    Ok(SvgImage {
        drawing: converted.drawing,
        width: converted.width,
        height: converted.height,
        is_sized: converted.is_sized || converted.view_box.is_none(),
        view_box: converted.view_box,
        fit,
        position,
        warnings: converted.warnings,
        unregistered_families: converted.unregistered_families,
        cost,
        pixels: converted.pixels,
    })
}

/// `preserveAspectRatio` as `object-fit` and `object-position`: `none`
/// stretches, `meet` contains, `slice` covers, aligned by `xMinYMid` and
/// friends.
fn fit(aspect: AspectRatio) -> (ObjectFit, ObjectPosition) {
    match aspect.align {
        None => (ObjectFit::Fill, ObjectPosition::CENTER),
        Some((x, y)) => (
            if aspect.slice {
                ObjectFit::Cover
            } else {
                ObjectFit::Contain
            },
            ObjectPosition {
                x: x as f32,
                y: y as f32,
            },
        ),
    }
}
