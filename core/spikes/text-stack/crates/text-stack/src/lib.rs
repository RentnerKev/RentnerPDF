//! Spike B (D-04): text layout stack for RentnerPDF.
//!
//! Two front ends produce the same [`model::ShapedParagraph`]:
//!
//! - option C, [`parley_variant`]: `parley_engine` analysis, bidi, itemization
//!   and shaping with our font selection callback;
//! - option B, [`own_variant`]: own pipeline on harfrust, read-fonts/skrifa,
//!   ICU4X segmentation and unicode-bidi.
//!
//! Line breaking ([`breaking`]), hyphenation, page fragmentation
//! ([`fragment`]) and the krilla adapter ([`pdf`]) are shared and ours in
//! both options. Prototype quality: see `docs/planning/spikes/b-text-stack.md`.

pub mod breaking;
pub mod corpus;
pub mod fonts;
pub mod fragment;
pub mod model;
#[cfg(feature = "own")]
pub mod own_variant;
#[cfg(feature = "parley")]
pub mod parley_variant;
#[cfg(feature = "pdf")]
pub mod pdf;

use breaking::{
    HyphenationStats, Hyphenator, HypherHyphenator, LineLayout, OptimalParams, break_greedy,
    break_optimal, breakpoints, layout_lines,
};
use model::{ParagraphShaper, ParagraphStyle, ShapedParagraph};

/// Line breaking strategy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Breaker {
    Greedy,
    Optimal,
}

/// A fully laid-out paragraph.
pub struct LaidOut {
    pub paragraph: ShapedParagraph,
    pub lines: Vec<LineLayout>,
    pub hyphenation: HyphenationStats,
}

/// Shapes, breaks and lays out one paragraph with the given variant.
pub fn lay_out(
    shaper: &mut dyn ParagraphShaper,
    text: &str,
    style: &ParagraphStyle<'_>,
    width: f32,
    breaker: Breaker,
) -> LaidOut {
    let paragraph = shaper.shape(text, style);
    let hyphenator = HypherHyphenator::for_language(style.language);
    let (points, hyphenation) = breakpoints(
        &paragraph,
        hyphenator.as_ref().map(|h| h as &dyn Hyphenator),
    );
    let hyphens = shaper.hyphen_glyphs(&paragraph);
    let breaks = match breaker {
        Breaker::Greedy => break_greedy(&paragraph, &points, &hyphens, width),
        Breaker::Optimal => break_optimal(
            &paragraph,
            &points,
            &hyphens,
            width,
            &OptimalParams::default(),
        ),
    };
    let lines = layout_lines(&paragraph, &breaks, &hyphens);
    LaidOut {
        paragraph,
        lines,
        hyphenation,
    }
}
