//! RentnerPDF's own SVG converter: SVG markup into a vector [`Drawing`] of
//! the display list (D-20), drawn by the PDF writer as PDF paths, shadings,
//! clip paths, images and real text.
//!
//! - **Parsing:** roxmltree reads the XML with DTDs disabled. Path data,
//!   transforms, lengths, colors, paints and the CSS subset (`style`
//!   attributes and `<style>` sheets with type, class, id and universal
//!   selectors and the descendant and child combinators) have own parsers.
//! - **Features:** `svg` (also nested) with `viewBox` and
//!   `preserveAspectRatio`, `g`, `a`, `switch`, `defs`, `use` and `symbol`,
//!   the basic shapes and `path`, fills and strokes with every stroke
//!   property, group opacity, linear and radial gradients, clip paths,
//!   `image` with `data:` URLs (PNG, JPEG, GIF, WebP) and `text`/`tspan`
//!   shaped by the engine's own text pipeline with its registered fonts.
//! - **Unsupported** (skipped with an `UNSUPPORTED_SVG_FEATURE` warning):
//!   filters, masks, markers, patterns, `foreignObject`, animation,
//!   text on a path, per-character positions, external references and CSS
//!   beyond the subset.
//! - **Limits (D-14):** every element instance (`<use>` copies included),
//!   every [`SEGMENTS_PER_ELEMENT`] path segments and every
//!   [`STOPS_PER_ELEMENT`] gradient stops per painted element count
//!   against `max_svg_elements`; the text of one SVG against
//!   `max_text_bytes`. Instances nest at most [`MAX_DEPTH`] levels and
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

use roxmltree::{Document, Node, ParsingOptions};

use crate::cancel::CancelToken;
use crate::display::{Drawing, VectorOp};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::text::TextContext;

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
    /// The root's `preserveAspectRatio`.
    pub(crate) aspect: AspectRatio,
    /// `UNSUPPORTED_SVG_FEATURE` messages, one per feature.
    pub(crate) warnings: Vec<String>,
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

impl Viewport {
    /// The normalized diagonal of SVG 1.1, §7.10.
    fn diagonal(self) -> f64 {
        ((self.width * self.width + self.height * self.height) / 2.0).sqrt()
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
    let (document, symbols) = parse(source, context.limits, budget)?;
    let analysis = analyze(&document, context.limits, budget, symbols)?;
    let (matches, skipped) = match_styles(&document, &analysis)?;
    draw(
        &document,
        &analysis,
        &matches,
        skipped,
        context,
        remaining_pixels,
        None,
    )
}

type Matches<'a> = std::collections::HashMap<roxmltree::NodeId, Vec<css::Declaration<'a>>>;

self_cell::self_cell! {
    struct GlyphXml {
        owner: Vec<u8>,

        #[covariant]
        dependent: Document,
    }
}

struct GlyphSource {
    xml: GlyphXml,
    analysis: Analysis,
}

self_cell::self_cell! {
    pub(crate) struct PreparedGlyph {
        owner: GlyphSource,

        #[covariant]
        dependent: GlyphStyles,
    }
}

struct GlyphStyles<'a> {
    matches: Matches<'a>,
    skipped: bool,
}

impl PreparedGlyph {
    /// Validate and match the source once for all glyphs sharing this slice.
    pub(crate) fn prepare(
        source: Vec<u8>,
        limits: &Limits,
        remaining: &GlyphBudget,
    ) -> Result<Self, Error> {
        let budget = element_budget(limits, Some(remaining));
        let mut symbols = 0;
        let xml = GlyphXml::try_new(source, |source| {
            let (document, count) = parse(source, limits, budget)?;
            symbols = count;
            Ok::<_, Error>(document)
        })?;
        let analysis = analyze(xml.borrow_dependent(), limits, budget, symbols)?;
        Self::try_new(GlyphSource { xml, analysis }, |source| {
            let (matches, skipped) = match_styles(source.xml.borrow_dependent(), &source.analysis)?;
            Ok(GlyphStyles { matches, skipped })
        })
    }

    pub(crate) fn len(&self) -> usize {
        self.borrow_owner().xml.borrow_owner().len()
    }

    /// Approximate retained capacity for admission to the bounded render cache.
    pub(crate) fn cost(&self) -> usize {
        let analysis = &self.borrow_owner().analysis;
        let sheets = analysis.sheets.iter().map(String::capacity).sum::<usize>();
        let styles = self.borrow_dependent();
        let matches = styles.matches.values().fold(0_usize, |bytes, decls| {
            bytes.saturating_add(
                decls
                    .capacity()
                    .saturating_mul(std::mem::size_of::<css::Declaration>()),
            )
        });
        self.len()
            .saturating_add(sheets)
            .saturating_add(analysis.nodes.saturating_mul(256))
            .saturating_add(matches)
    }

    pub(crate) fn convert(
        &self,
        glyph: Glyph,
        limits: &Limits,
        cancel: &CancelToken,
        remaining: &mut GlyphBudget,
    ) -> Result<Drawing, Error> {
        let source = self.borrow_owner();
        let analysis = &source.analysis;
        let budget = element_budget(limits, Some(remaining));
        check_reserve(analysis.symbols, budget)?;
        if analysis.nodes > (budget * 4) as usize || analysis.elements + analysis.rules > budget {
            return Err(too_complex(limits));
        }
        let styles = self.borrow_dependent();
        let context = ConversionContext {
            limits,
            cancel,
            text: None,
        };
        Ok(draw(
            source.xml.borrow_dependent(),
            analysis,
            &styles.matches,
            styles.skipped,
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

fn check_reserve(symbols: usize, budget: u64) -> Result<(), Error> {
    let reserve_limit = (budget as usize * 8).clamp(256, MAX_ELEMENTS);
    if symbols > reserve_limit {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the SVG XML parser would reserve more than {reserve_limit} node and attribute entries"
            ),
        ));
    }
    Ok(())
}

fn parse<'a>(
    source: &'a [u8],
    limits: &Limits,
    budget: u64,
) -> Result<(Document<'a>, usize), Error> {
    if source.starts_with(&[0x1F, 0x8B]) {
        return Err(unsupported(
            "the SVG is gzip-compressed (SVGZ); pass the uncompressed markup",
        ));
    }
    let markup =
        std::str::from_utf8(source).map_err(|_| unsupported("the SVG is not UTF-8 text"))?;
    // roxmltree reserves from literal '<' and '=' counts, even inside text or
    // comments. Allow ordinary SVG attributes and punctuation, but bound both
    // reservations before the XML parser allocates its document.
    let reserve_limit = (budget as usize * 8).clamp(256, MAX_ELEMENTS);
    let symbols = source
        .iter()
        .filter(|&&byte| matches!(byte, b'<' | b'='))
        .take(reserve_limit + 1)
        .count();
    check_reserve(symbols, budget)?;
    let document = Document::parse_with_options(
        markup,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: (budget * 4) as u32,
            ..ParsingOptions::default()
        },
    )
    .map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => too_complex(limits),
        error => unsupported(format!("the SVG is not valid XML: {error}")),
    })?;
    let root = document.root_element();
    if !root.has_tag_name((tree::SVG_NS, "svg")) {
        return Err(unsupported(format!(
            "the asset is not an SVG: its root element is <{}> instead of <svg> in the SVG namespace",
            root.tag_name().name()
        )));
    }
    Ok((document, symbols))
}

struct Analysis {
    elements: u64,
    depth: u32,
    rules: u64,
    nodes: usize,
    symbols: usize,
    sheets: Vec<String>,
    ids: std::collections::HashMap<Box<str>, roxmltree::NodeId>,
    warnings: Vec<&'static str>,
    glyph_text: bool,
}

#[inline(never)]
fn analyze(
    document: &Document<'_>,
    limits: &Limits,
    budget: u64,
    symbols: usize,
) -> Result<Analysis, Error> {
    let nodes = document.descendants().count();
    let mut depths = vec![0_u32; nodes];
    let (mut elements, mut depth) = (0_u64, 0_u32);
    let mut ids = std::collections::HashMap::new();
    let mut sheet_nodes = Vec::new();
    let mut warnings = Vec::new();
    let mut glyph_text = false;
    for node in document.descendants() {
        if node.is_element() {
            let parent = node
                .parent()
                .and_then(|parent| depths.get(parent.id().get_usize()))
                .copied()
                .unwrap_or(0);
            let own = parent.saturating_add(1);
            if let Some(slot) = depths.get_mut(node.id().get_usize()) {
                *slot = own;
            }
            elements += 1;
            depth = depth.max(own);
            if let Some(id) = node.attribute("id")
                && !ids.contains_key(id)
            {
                ids.insert(id.into(), node.id());
            }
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
            "foreignObject" => markup_warning(&mut warnings, FOREIGN_OBJECT_WARNING),
            _ => {}
        }
        if let Some(target) = tree::href(node)
            && !target.is_empty()
            && tree::local_id(target).is_none()
            && !(tag == "image" && image::is_data_url(target))
        {
            markup_warning(&mut warnings, EXTERNAL_REFERENCE_WARNING);
        }
    }
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    if elements > budget {
        return Err(too_complex(limits));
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
    Ok(Analysis {
        elements,
        depth,
        rules,
        nodes,
        symbols,
        sheets,
        ids,
        warnings,
        glyph_text,
    })
}

fn markup_warning(warnings: &mut Vec<&'static str>, warning: &'static str) {
    if !warnings.contains(&warning) {
        warnings.push(warning);
    }
}

#[inline(never)]
fn match_styles<'a>(
    document: &Document<'_>,
    analysis: &'a Analysis,
) -> Result<(Matches<'a>, bool), Error> {
    let mut sheet = css::StyleSheet::default();
    for css in &analysis.sheets {
        sheet.add(css, analysis.elements)?;
    }
    Ok((sheet.match_all(document, analysis.depth)?, sheet.skipped))
}

#[inline(never)]
fn draw(
    document: &Document<'_>,
    analysis: &Analysis,
    matches: &Matches<'_>,
    skipped: bool,
    context: ConversionContext<'_>,
    remaining_pixels: u64,
    mut glyph: Option<(Glyph, &mut GlyphBudget)>,
) -> Result<Converted, Error> {
    let budget = element_budget(context.limits, glyph.as_ref().map(|(_, budget)| &**budget));
    if let Some((_, remaining)) = &mut glyph {
        remaining.elements -= (analysis.elements + analysis.rules) as usize;
    }
    let root = document.root_element();
    let color = glyph.as_ref().map_or(color::Color::BLACK, |(glyph, _)| {
        color::Color::Rgba(glyph.color, 1.0)
    });
    let tree = tree::Tree::new(document, &analysis.ids, matches, color);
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
    if skipped {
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
    let (warnings, cost, pixels_left, instances) = converter.finish();
    let is_glyph = glyph.is_some();
    if let Some((_, remaining)) = glyph {
        // The XML elements and stylesheet rules already counted. Charge any
        // extra work from instantiated references and expanded geometry.
        remaining.elements -= instances.saturating_sub(analysis.elements as usize);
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
        aspect,
        warnings,
        cost,
        pixels: remaining_pixels - pixels_left,
    })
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
