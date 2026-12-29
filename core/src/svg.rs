//! RentnerPDF's own SVG converter: SVG markup into a vector [`Drawing`] of
//! the display list (D-20), drawn by the PDF writer as PDF paths, shadings,
//! clip paths, images and real text.
//!
//! - **Parsing:** The XML reader bounds nodes, elements and nesting and
//!   disables DTDs. Path data, transforms, lengths, colors, paints and the CSS subset (`style`
//!   attributes and `<style>` sheets with type, class, id and universal
//!   selectors and the descendant and child combinators) have own parsers.
//! - **Features:** `svg` (also nested) with `viewBox` and
//!   `preserveAspectRatio`, `g`, `a` (a group; its link is not kept),
//!   `switch` (no extension is supported),
//!   `defs`, `use` and `symbol`,
//!   the basic shapes and `path`, fills and strokes with every stroke
//!   property, group opacity, linear and radial gradients, clip paths,
//!   `image` with `data:` URLs (PNG, JPEG, GIF, WebP) and `text`/`tspan`
//!   shaped by the engine's own text pipeline with its registered fonts.
//! - **Unsupported** (skipped with an `UNSUPPORTED_SVG_FEATURE` warning):
//!   filters, masks, markers, patterns, `foreignObject`, animation,
//!   text on a path, per-character positions, external references, the
//!   `font` shorthand and CSS beyond the subset.
//! - **Limits (D-14):** every element instance (`<use>` copies included),
//!   every [`SEGMENTS_PER_ELEMENT`] path segments and every
//!   [`STOPS_PER_ELEMENT`] gradient stops per painted element count
//!   against `max_svg_elements`; the text of one SVG against
//!   `max_text_bytes`. Measuring the content of containers for
//!   `objectBoundingBox` clip paths has separate budgets of the same size.
//!   Instances nest at most [`MAX_DEPTH`] levels and
//!   clip paths [`MAX_CLIP_DEPTH`]; reference cycles are refused. Element
//!   instances and path segments have fixed ceilings as well. The element
//!   and text traversals use explicit stacks, including on WebAssembly.

mod color;
mod convert;
mod css;
mod image;
mod number;
mod paint;
mod path;
mod style;
mod text;
mod transform;
mod tree;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;

use crate::cancel::CancelToken;
use crate::display::{Drawing, VectorOp};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::text::TextContext;
use crate::xml::{self, Document, Node, NodeId};

pub(crate) use transform::AspectRatio;

/// The deepest nesting of element instances: elements, `<use>` copies and
/// nested viewports.
pub(crate) const MAX_DEPTH: u32 = 256;

/// The deepest nesting of clip paths (a clip path clipped by another).
pub(crate) const MAX_CLIP_DEPTH: u32 = 16;

/// Absolute limits also apply when the configurable budget is unlimited.
pub(crate) const MAX_ELEMENTS: usize = 1_000_000;
pub(crate) const MAX_PATH_SEGMENTS: usize = 1_000_000;

/// Path segments that count as one element.
pub(crate) const SEGMENTS_PER_ELEMENT: u64 = 32;

/// Gradient stops that count as one element, per painted element.
pub(crate) const STOPS_PER_ELEMENT: u64 = 32;

const ANIMATION_WARNING: &str = "animation is not supported; the document is drawn without it";
const EXTERNAL_REFERENCE_WARNING: &str = "external references (files and URLs) are not loaded";
const FOREIGN_OBJECT_WARNING: &str = "<foreignObject> is not supported; its content is not drawn";

/// A converted SVG.
#[derive(Debug)]
pub(crate) struct Converted {
    pub(crate) drawing: Drawing,
    /// Natural size in user units (CSS pixels).
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// Whether the root has a width or a height that is not a share.
    pub(crate) is_sized: bool,
    /// The size of the root's `viewBox`, which can keep its ratio.
    pub(crate) view_box: Option<(f32, f32)>,
    /// The root's `preserveAspectRatio`.
    pub(crate) aspect: AspectRatio,
    /// `UNSUPPORTED_SVG_FEATURE` messages, one per feature.
    pub(crate) warnings: Vec<String>,
    /// Font families that text asks for and no registered font has.
    pub(crate) unregistered_families: BTreeSet<String>,
    /// Approximate decoded bytes for the asset cache.
    pub(crate) cost: usize,
    /// Embedded raster pixels counted against the render's budget.
    pub(crate) pixels: u64,
}

#[derive(Clone, Copy)]
pub(super) struct ConversionContext<'a> {
    limits: &'a Limits,
    cancel: &'a CancelToken,
    text: Option<TextContext<'a>>,
}

/// A glyph's selector and initial viewport and color from the font renderer.
pub(crate) struct Glyph {
    pub(crate) id: u32,
    pub(crate) em: (f32, f32),
    pub(crate) color: [f32; 3],
}

/// Work remaining across all the OpenType SVG glyphs of a render.
pub(crate) struct GlyphBudget {
    pub(crate) elements: usize,
    pub(crate) pixels: u64,
}

/// A rectangle in user units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl Rect {
    fn union(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            width: (self.x + self.width).max(other.x + other.width) - x,
            height: (self.y + self.height).max(other.y + other.height) - y,
        }
    }
}

/// The viewport percentages resolve against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Viewport {
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// The extent of the viewport a percentage length resolves against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
    Diagonal,
}

impl Viewport {
    /// The normalized diagonal of SVG 1.1, §7.10.
    fn diagonal(self) -> f64 {
        ((self.width * self.width + self.height * self.height) / 2.0).sqrt()
    }

    /// The base of a percentage along `axis`.
    fn extent(self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.width,
            Axis::Y => self.height,
            Axis::Diagonal => self.diagonal(),
        }
    }
}

fn unsupported(message: impl Into<String>) -> Error {
    Error::new(ErrorCode::UnsupportedImage, message)
}

fn too_complex(limits: &Limits) -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        format!(
            "the SVG has more than {} elements with its <use> references, curve segments and gradient stops expanded",
            limits.max_svg_elements.min(MAX_ELEMENTS)
        ),
    )
}

fn too_deep() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        format!("the SVG nests elements and <use> references deeper than {MAX_DEPTH} levels"),
    )
}

fn too_many_segments() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        format!("the SVG has more than {MAX_PATH_SEGMENTS} path segments"),
    )
}

fn cycle(id: &str) -> Error {
    unsupported(format!(
        "the SVG references #{id} from inside its own content (a reference cycle)"
    ))
}

/// Converts SVG markup (UTF-8, not gzip-compressed).
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for markup that is not an SVG or has no
/// size and for reference cycles, [`ErrorCode::LimitExceeded`] beyond the
/// limits, errors of the text pipeline for text, and
/// [`ErrorCode::Aborted`] once the render is cancelled.
pub(crate) fn convert(
    source: &[u8],
    text: TextContext<'_>,
    remaining_pixels: u64,
) -> Result<Converted, Error> {
    let context = ConversionContext {
        limits: text.limits,
        cancel: text.cancel,
        text: Some(text),
    };
    let budget = element_budget(context.limits, None);
    let (document, symbols) = parse(Cow::Borrowed(source), context.limits, budget)?;
    let (analysis, sheets) = analyze(&document, context.limits, budget, symbols)?;
    let styles = css::MatchedStyles::new(sheets, &document, analysis.elements, analysis.depth)?;
    draw(
        &document,
        &analysis,
        &styles,
        context,
        remaining_pixels,
        None,
    )
}

pub(crate) struct PreparedGlyph {
    document: Document<'static>,
    analysis: Analysis,
    styles: css::MatchedStyles,
}

impl PreparedGlyph {
    /// Validate and match the source once for all glyphs sharing this slice.
    pub(crate) fn prepare(
        source: Vec<u8>,
        limits: &Limits,
        remaining: &GlyphBudget,
    ) -> Result<Self, Error> {
        let budget = element_budget(limits, Some(remaining));
        let (document, symbols) = parse(Cow::Owned(source), limits, budget)?;
        let (analysis, sheets) = analyze(&document, limits, budget, symbols)?;
        let styles = css::MatchedStyles::new(sheets, &document, analysis.elements, analysis.depth)?;
        Ok(Self {
            document,
            analysis,
            styles,
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.document.source_len()
    }

    /// Approximate retained capacity for admission to the bounded render cache.
    pub(crate) fn cost(&self) -> usize {
        self.len()
            .saturating_add(self.analysis.nodes.saturating_mul(256))
            .saturating_add(self.styles.cost())
    }

    pub(crate) fn convert(
        &self,
        glyph: Glyph,
        limits: &Limits,
        cancel: &CancelToken,
        remaining: &mut GlyphBudget,
    ) -> Result<Drawing, Error> {
        let analysis = &self.analysis;
        let budget = element_budget(limits, Some(remaining));
        check_xml_symbols(analysis.symbols, budget)?;
        if analysis.nodes > (budget * 4) as usize || analysis.elements + analysis.rules > budget {
            return Err(too_complex(limits));
        }
        let context = ConversionContext {
            limits,
            cancel,
            text: None,
        };
        Ok(draw(
            &self.document,
            analysis,
            &self.styles,
            context,
            remaining.pixels,
            Some((glyph, remaining)),
        )?
        .drawing)
    }
}

#[cfg(test)]
pub(crate) fn convert_glyph(
    source: &[u8],
    glyph: Glyph,
    limits: &Limits,
    cancel: &CancelToken,
    remaining: &mut GlyphBudget,
) -> Result<Drawing, Error> {
    PreparedGlyph::prepare(source.to_vec(), limits, remaining)?
        .convert(glyph, limits, cancel, remaining)
}

fn element_budget(limits: &Limits, remaining: Option<&GlyphBudget>) -> u64 {
    let limit = limits.max_svg_elements.min(MAX_ELEMENTS);
    remaining.map_or(limit, |remaining| limit.min(remaining.elements)) as u64
}

fn xml_symbol_limit(budget: u64) -> usize {
    (budget as usize * 8).clamp(256, MAX_ELEMENTS)
}

fn check_xml_symbols(symbols: usize, budget: u64) -> Result<(), Error> {
    let limit = xml_symbol_limit(budget);
    if symbols > limit {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!("the SVG XML parser allows at most {limit} node and attribute markers"),
        ));
    }
    Ok(())
}

/// Returns the byte range of a parser-produced subslice in its source.
fn source_range(source: &str, text: &str) -> Option<Range<usize>> {
    if text.is_empty() {
        return Some(0..0);
    }
    let start = text.as_ptr().addr().checked_sub(source.as_ptr().addr())?;
    let range = start..start.checked_add(text.len())?;
    source.get(range.clone())?;
    Some(range)
}

fn parse<'a>(
    source: Cow<'a, [u8]>,
    limits: &Limits,
    budget: u64,
) -> Result<(Document<'a>, usize), Error> {
    if source.starts_with(&[0x1F, 0x8B]) {
        return Err(unsupported(
            "the SVG is gzip-compressed (SVGZ); pass the uncompressed markup",
        ));
    }
    let markup = match source {
        Cow::Borrowed(source) => std::str::from_utf8(source).map(Cow::Borrowed).ok(),
        Cow::Owned(source) => String::from_utf8(source).map(Cow::Owned).ok(),
    }
    .ok_or_else(|| unsupported("the SVG is not UTF-8 text"))?;
    // Keep the markup budget for nodes and attributes, including literal
    // markers in comments and text, before allocating the XML tree.
    let symbols = markup
        .bytes()
        .filter(|&byte| matches!(byte, b'<' | b'='))
        .take(xml_symbol_limit(budget) + 1)
        .count();
    check_xml_symbols(symbols, budget)?;
    let document = xml::parse(
        markup,
        xml::Limits {
            nodes: (budget * 4) as usize,
            elements: budget as usize,
            // The symbol budget above bounds the attributes.
            attributes: usize::MAX,
            depth: MAX_DEPTH as usize,
        },
        xml::Detail::Full,
    )
    .map_err(|error| match error.kind {
        xml::ErrorKind::Limit(xml::Limit::Nodes | xml::Limit::Elements) => too_complex(limits),
        xml::ErrorKind::Limit(xml::Limit::Depth) => too_deep(),
        _ => unsupported(format!("the SVG is not valid XML: {error}")),
    })?;
    let root = svg_root(&document)?;
    if !tree::is_svg(root) || root.tag_name().name() != "svg" {
        return Err(unsupported(format!(
            "the asset is not an SVG: its root element is <{}> instead of <svg> in the SVG namespace",
            root.tag_name().name()
        )));
    }
    Ok((document, symbols))
}

fn svg_root<'a, 'input>(document: &'a Document<'input>) -> Result<Node<'a, 'input>, Error> {
    document
        .root_element()
        .ok_or_else(|| unsupported("the SVG is not valid XML: missing root element"))
}

struct Analysis {
    elements: u64,
    depth: u32,
    rules: u64,
    nodes: usize,
    symbols: usize,
    ids: crate::hash::FxHashMap<Box<str>, NodeId>,
    warnings: Vec<&'static str>,
    glyph_text: bool,
}

#[inline(never)]
fn analyze(
    document: &Document<'_>,
    limits: &Limits,
    budget: u64,
    symbols: usize,
) -> Result<(Analysis, Vec<String>), Error> {
    let nodes = document.descendants().len();
    let elements = document.element_count() as u64;
    let depth = document.max_depth() as u32;
    let mut ids = crate::hash::FxHashMap::default();
    let mut sheet_nodes = Vec::new();
    let mut warnings = Vec::new();
    let mut glyph_text = false;
    for node in document.descendants() {
        if let Some(id) = node.attribute("id")
            && !ids.contains_key(id)
        {
            ids.insert(id.into(), node.id());
        }
        if node.pi().is_some_and(|pi| pi.target == "xml-stylesheet") {
            markup_warning(&mut warnings, EXTERNAL_REFERENCE_WARNING);
        }
        if !tree::is_svg(node) {
            continue;
        }
        let tag = node.tag_name().name();
        match tag {
            "style"
                if node
                    .attribute("type")
                    .is_none_or(|kind| matches!(kind.trim(), "" | "text/css")) =>
            {
                sheet_nodes.push(node);
            }
            "text" => glyph_text = true,
            "animate" | "animateTransform" | "animateMotion" | "animateColor" | "set"
            | "discard" => {
                markup_warning(&mut warnings, ANIMATION_WARNING);
            }
            // One whose conditions fail draws in no viewer, so nothing is
            // lost: Illustrator's editing data in a `<switch>`.
            "foreignObject" if convert::conditions_pass(node) => {
                markup_warning(&mut warnings, FOREIGN_OBJECT_WARNING);
            }
            _ => {}
        }
        // A hyperlink's target is navigated to, not loaded: `<a>` draws its
        // content as a group and never reads its `href`.
        if let Some(target) = tree::href(node)
            && tag != "a"
            && !target.is_empty()
            && tree::local_id(target).is_none()
            && !(tag == "image" && image::is_data_url(target))
        {
            markup_warning(&mut warnings, EXTERNAL_REFERENCE_WARNING);
        }
    }
    // Rules count as elements, an upper bound from the braces before the
    // sheets are parsed.
    let mut sheets = Vec::new();
    let mut stylesheet_bytes = css::MAX_STYLESHEET_BYTES;
    for node in sheet_nodes {
        let mut source = String::new();
        for text in node
            .children()
            .filter(Node::is_text)
            .filter_map(|child| child.text())
        {
            stylesheet_bytes = stylesheet_bytes
                .checked_sub(text.len())
                .ok_or(css::TooComplex)?;
            source.push_str(text);
        }
        sheets.push(css::strip_comments(&source));
    }
    let rules = sheets
        .iter()
        .map(|css| css.bytes().filter(|&byte| byte == b'{').count() as u64)
        .fold(0_u64, u64::saturating_add);
    if elements.saturating_add(rules) > budget {
        return Err(too_complex(limits));
    }
    Ok((
        Analysis {
            elements,
            depth,
            rules,
            nodes,
            symbols,
            ids,
            warnings,
            glyph_text,
        },
        sheets,
    ))
}

fn markup_warning(warnings: &mut Vec<&'static str>, warning: &'static str) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

#[inline(never)]
fn draw(
    document: &Document<'_>,
    analysis: &Analysis,
    styles: &css::MatchedStyles,
    context: ConversionContext<'_>,
    remaining_pixels: u64,
    mut glyph: Option<(Glyph, &mut GlyphBudget)>,
) -> Result<Converted, Error> {
    let budget = element_budget(context.limits, glyph.as_ref().map(|(_, budget)| &**budget));
    if let Some((_, remaining)) = &mut glyph {
        remaining.elements -= (analysis.elements + analysis.rules) as usize;
    }
    let root = svg_root(document)?;
    let color = glyph.as_ref().map_or(color::Color::BLACK, |(glyph, _)| {
        color::Color::Rgba(glyph.color, 1.0)
    });
    let tree = tree::Tree::new(document, &analysis.ids, styles, color);
    let selected = glyph
        .as_ref()
        .map(|(glyph, _)| {
            tree.element(&format!("glyph{}", glyph.id))
                .filter(|node| tree::is_svg(*node))
                .ok_or_else(|| unsupported("the OpenType SVG is missing its glyph element"))
        })
        .transpose()?;
    let em = glyph.as_ref().map(|(glyph, _)| glyph.em);
    let (width, height, view_box, aspect) = root_size(root, em)?;
    let mut converter = convert::Converter::new(
        &tree,
        context,
        budget.saturating_sub(analysis.rules),
        remaining_pixels,
        selected,
    );
    if styles.skipped {
        converter.warn("CSS beyond type, class, id and universal selectors with descendant and child combinators (at-rules, attribute selectors, pseudo-classes)");
    }
    if glyph.is_some() && analysis.glyph_text {
        return Err(unsupported(
            "text elements are not supported inside OpenType SVG glyphs",
        ));
    }
    for warning in &analysis.warnings {
        converter.warn(warning);
    }
    let drawing = converter.root(root, width, height, view_box, aspect);
    let unregistered_families = std::mem::take(&mut converter.unregistered_families);
    let (warnings, cost, pixels_left, instances) = converter.finish();
    let is_glyph = glyph.is_some();
    if let Some((_, remaining)) = glyph {
        // The XML elements and stylesheet rules already counted. Charge any
        // extra work from instantiated references, expanded geometry and
        // measuring, which has a budget of its own and can exceed the rest.
        remaining.elements = remaining
            .elements
            .saturating_sub(instances.saturating_sub(analysis.elements as usize));
        remaining.pixels = pixels_left;
    }
    let drawing = drawing?;
    if is_glyph {
        if warnings
            .iter()
            .any(|message| message == EXTERNAL_REFERENCE_WARNING)
        {
            return Err(unsupported(EXTERNAL_REFERENCE_WARNING));
        }
        if !drawing
            .ops
            .iter()
            .any(|op| matches!(op, VectorOp::Path(_) | VectorOp::Image(_)))
        {
            return Err(unsupported(
                "the OpenType SVG glyph has no supported drawing",
            ));
        }
    }
    Ok(Converted {
        drawing,
        width: width as f32,
        height: height as f32,
        is_sized: has_length(root, "width") || has_length(root, "height"),
        view_box: view_box.map(|view_box| (view_box.width as f32, view_box.height as f32)),
        aspect,
        warnings,
        unregistered_families,
        cost,
        pixels: remaining_pixels - pixels_left,
    })
}

/// Whether attribute `name` of the root `<svg>` is a length, not a share.
fn has_length(root: Node<'_, '_>, name: &str) -> bool {
    let length = root.attribute(name).and_then(number::parse_length);
    length.is_some_and(|length| !matches!(length.unit, number::Unit::Percent))
}

/// The natural size of the root `<svg>`: `width` and `height`, derived from
/// the `viewBox` where missing (100 × 100 without either), as before Phase 7.
fn root_size(
    root: Node<'_, '_>,
    em: Option<(f32, f32)>,
) -> Result<(f64, f64, Option<transform::ViewBox>, AspectRatio), Error> {
    let view_box = transform::parse_view_box(root.attribute("viewBox"));
    let aspect = transform::parse_aspect_ratio(root.attribute("preserveAspectRatio"));
    let dimension = |name: &str, view_box_size: Option<f64>| {
        let length = number::parse_length(root.attribute(name)?)?;
        match length.unit {
            number::Unit::Percent => Some(length.value / 100.0 * view_box_size.unwrap_or(100.0)),
            number::Unit::Em => Some(length.value * style::DEFAULT_FONT_SIZE),
            number::Unit::Ex => Some(length.value * style::DEFAULT_FONT_SIZE / 2.0),
            unit => Some(length.value * number::absolute_factor(unit)?),
        }
    };
    let (width, height) = if let Some((em_width, em_height)) = em {
        let (em_width, em_height) = (f64::from(em_width), f64::from(em_height));
        (
            dimension("width", Some(em_width)).unwrap_or(em_width),
            dimension("height", Some(em_height)).unwrap_or(em_height),
        )
    } else {
        let width = dimension("width", view_box.map(|view_box| view_box.width));
        let height = dimension("height", view_box.map(|view_box| view_box.height));
        match (width, height, view_box) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, Some(view_box)) => {
                (width, width * view_box.height / view_box.width)
            }
            (None, Some(height), Some(view_box)) => {
                (height * view_box.width / view_box.height, height)
            }
            (None, None, Some(view_box)) => (view_box.width, view_box.height),
            (width, height, None) => (width.unwrap_or(100.0), height.unwrap_or(100.0)),
        }
    };
    let valid = |value: f64| value > 0.0 && (value as f32).is_normal();
    if !valid(width) || !valid(height) {
        return Err(unsupported(
            "the SVG has no valid size: it needs a positive width and height or a viewBox",
        ));
    }
    Ok((width, height, view_box, aspect))
}
