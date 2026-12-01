//! SVG assets: parsed once by usvg within the limits (D-14) and drawn as
//! vectors by krilla-svg.
//!
//! - Nothing outside the markup is loaded: no files, URLs or system fonts.
//!   Raster images inside the SVG must be `data:` URLs and count against the
//!   pixel limit; SVG documents nested as images are not drawn.
//! - `<use>` references are expanded and counted against
//!   `max_svg_elements` before usvg converts the document, so reference
//!   bombs fail early (usvg itself stops at 1,000,000 elements).
//! - Text uses the engine's fonts: every face a family name can select, with
//!   the default family for `serif`, `sans-serif`, `monospace` and unknown
//!   families. It is embedded as real, selectable text.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use krilla_svg::usvg::{self, fontdb, roxmltree};

use crate::error::{Error, ErrorCode};
use crate::limits::Limits;
use crate::style::{ObjectFit, ObjectPosition};
use crate::text::FontRegistry;

const XLINK: &str = "http://www.w3.org/1999/xlink";

/// usvg's own nesting limit.
const MAX_DEPTH: usize = 1024;

/// A parsed SVG that layout sizes and the PDF writer draws.
pub(crate) struct SvgImage {
    pub(crate) tree: usvg::Tree,
    /// Natural width and height in CSS pixels (SVG user units).
    pub(crate) width: f32,
    pub(crate) height: f32,
    /// How the SVG fits a box of another aspect ratio when no `object-fit`
    /// says otherwise: its `preserveAspectRatio` (default: centered,
    /// contained).
    pub(crate) fit: ObjectFit,
    pub(crate) position: ObjectPosition,
    /// Approximate memory the parsed SVG holds, for the cache budget.
    pub(crate) cost: usize,
}

/// The engine's fonts as usvg sees them.
pub(crate) struct SvgFonts {
    database: Arc<fontdb::Database>,
    default_family: String,
}

impl SvgFonts {
    pub(crate) fn new(fonts: &FontRegistry) -> Self {
        let (faces, default_family) = fonts.selectable_faces();
        let mut database = fontdb::Database::new();
        for data in faces {
            database.load_font_source(fontdb::Source::Binary(data));
        }
        let default_family = default_family.unwrap_or_default().to_owned();
        database.set_serif_family(default_family.clone());
        database.set_sans_serif_family(default_family.clone());
        database.set_monospace_family(default_family.clone());
        database.set_cursive_family(default_family.clone());
        database.set_fantasy_family(default_family.clone());
        Self {
            database: Arc::new(database),
            default_family,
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
            "the SVG has more than {} elements with its <use> references expanded",
            limits.max_svg_elements
        ),
    )
}

/// Parses SVG markup (UTF-8, not gzip-compressed).
///
/// # Errors
///
/// [`ErrorCode::UnsupportedImage`] for markup usvg cannot read,
/// [`ErrorCode::LimitExceeded`] beyond `max_svg_elements` or, for raster
/// images inside the SVG, `max_image_pixels`.
pub(crate) fn read(source: &[u8], fonts: &SvgFonts, limits: &Limits) -> Result<SvgImage, Error> {
    if source.starts_with(&[0x1F, 0x8B]) {
        return Err(unsupported(
            "the SVG is gzip-compressed (SVGZ); pass the uncompressed markup",
        ));
    }
    let text = std::str::from_utf8(source).map_err(|_| unsupported("the SVG is not UTF-8 text"))?;
    // XML nodes include the text and whitespace between elements.
    let nodes_limit = u32::try_from(limits.max_svg_elements.saturating_mul(4)).unwrap_or(u32::MAX);
    let document = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            // Editors write DTDs with entities; roxmltree guards against
            // entity expansion attacks.
            allow_dtd: true,
            nodes_limit,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => too_complex(limits),
        error => unsupported(format!("the SVG is not valid XML: {error}")),
    })?;
    let root = document.root_element();
    if !root.has_tag_name(("http://www.w3.org/2000/svg", "svg")) {
        return Err(unsupported(format!(
            "the asset is not an SVG: its root element is <{}> instead of <svg> in the SVG namespace",
            root.tag_name().name()
        )));
    }
    count_elements(&document, limits)?;

    let oversized = Arc::new(AtomicBool::new(false));
    let options = options(fonts, limits, Arc::clone(&oversized));
    let tree = usvg::Tree::from_xmltree(&document, &options).map_err(|error| match error {
        usvg::Error::ElementsLimitReached => too_complex(limits),
        usvg::Error::InvalidSize => unsupported(
            "the SVG has no valid size: it needs a positive width and height or a viewBox",
        ),
        error => unsupported(format!("the SVG cannot be read: {error}")),
    })?;
    if oversized.load(Ordering::Relaxed) {
        return Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "an image inside the SVG has more than {} pixels",
                limits.max_image_pixels
            ),
        ));
    }
    let size = tree.size();
    let (fit, position) = aspect_ratio(root.attribute("preserveAspectRatio"));
    Ok(SvgImage {
        width: size.width(),
        height: size.height(),
        fit,
        position,
        // The parsed tree is a few times larger than its markup.
        cost: source.len().saturating_mul(4),
        tree,
    })
}

fn options<'a>(fonts: &SvgFonts, limits: &Limits, oversized: Arc<AtomicBool>) -> usvg::Options<'a> {
    let default_data = usvg::ImageHrefResolver::default_data_resolver();
    let max_pixels = limits.max_image_pixels;
    let resolve_data = move |mime: &str, data: Arc<Vec<u8>>, options: &usvg::Options<'_>| {
        // Nested SVG documents would need their own limits; they are skipped,
        // and so is everything that is not a raster image.
        if mime == "image/svg+xml" {
            return None;
        }
        let size = imagesize::blob_size(&data).ok()?;
        let width = u64::try_from(size.width).unwrap_or(u64::MAX);
        let height = u64::try_from(size.height).unwrap_or(u64::MAX);
        if width.saturating_mul(height) > max_pixels {
            oversized.store(true, Ordering::Relaxed);
            return None;
        }
        default_data(mime, data, options)
    };
    usvg::Options {
        resources_dir: None,
        font_family: fonts.default_family.clone(),
        fontdb: Arc::clone(&fonts.database),
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(resolve_data),
            // Files and URLs are never loaded.
            resolve_string: Box::new(|_, _| None),
        },
        ..usvg::Options::default()
    }
}

/// Counts the elements usvg would create, with every `<use>` replaced by a
/// copy of the element it references.
fn count_elements(document: &roxmltree::Document<'_>, limits: &Limits) -> Result<(), Error> {
    let ids = document
        .descendants()
        .filter_map(|node| Some((node.attribute("id")?, node)))
        .collect();
    let mut counter = Counter {
        ids,
        counted: HashMap::new(),
        active: HashSet::new(),
        limit: u64::try_from(limits.max_svg_elements).unwrap_or(u64::MAX),
    };
    counter
        .count(document.root_element(), 0)
        .map(|_| ())
        .ok_or_else(|| too_complex(limits))
}

struct Counter<'a, 'input> {
    ids: HashMap<&'a str, roxmltree::Node<'a, 'input>>,
    /// Expanded size of the subtree at each element counted so far.
    counted: HashMap<roxmltree::NodeId, u64>,
    /// Elements on the current path; a reference back to one is a cycle,
    /// which usvg skips.
    active: HashSet<roxmltree::NodeId>,
    limit: u64,
}

impl Counter<'_, '_> {
    /// The expanded size of the subtree at `node`; `None` beyond the limit.
    fn count(&mut self, node: roxmltree::Node<'_, '_>, depth: usize) -> Option<u64> {
        if let Some(&count) = self.counted.get(&node.id()) {
            return Some(count);
        }
        if depth > MAX_DEPTH || !self.active.insert(node.id()) {
            return Some(0);
        }
        let mut total: u64 = 1;
        for child in node.children().filter(roxmltree::Node::is_element) {
            total = total.saturating_add(self.count(child, depth + 1)?);
            if total > self.limit {
                return None;
            }
        }
        if node.tag_name().name() == "use" {
            let target = node
                .attribute((XLINK, "href"))
                .or_else(|| node.attribute("href"))
                .and_then(|href| href.strip_prefix('#'))
                .and_then(|id| self.ids.get(id).copied());
            if let Some(target) = target {
                total = total.saturating_add(self.count(target, depth + 1)?);
            }
        }
        self.active.remove(&node.id());
        self.counted.insert(node.id(), total);
        (total <= self.limit).then_some(total)
    }
}

/// `preserveAspectRatio` as `object-fit` and `object-position`: `none`
/// stretches, `meet` contains, `slice` covers, aligned by `xMinYMid` and
/// friends. Invalid values fall back to the default `xMidYMid meet`.
fn aspect_ratio(value: Option<&str>) -> (ObjectFit, ObjectPosition) {
    let default = (ObjectFit::Contain, ObjectPosition::CENTER);
    let Some(value) = value else {
        return default;
    };
    let mut tokens = value.split_whitespace().peekable();
    // `defer` only applies to `<image>` elements referencing SVGs.
    if tokens.peek() == Some(&"defer") {
        tokens.next();
    }
    let Some(align) = tokens.next() else {
        return default;
    };
    let fit = match tokens.next() {
        None | Some("meet") => ObjectFit::Contain,
        Some("slice") => ObjectFit::Cover,
        Some(_) => return default,
    };
    if tokens.next().is_some() {
        return default;
    }
    if align == "none" {
        return (ObjectFit::Fill, ObjectPosition::CENTER);
    }
    let axis = |value: &str| match value {
        "Min" => Some(0.0),
        "Mid" => Some(0.5),
        "Max" => Some(1.0),
        _ => None,
    };
    let position = align
        .strip_prefix('x')
        .and_then(|rest| rest.get(..3).zip(rest.get(3..)))
        .and_then(|(x, rest)| Some((axis(x)?, axis(rest.strip_prefix('Y')?)?)));
    match position {
        Some((x, y)) => (fit, ObjectPosition { x, y }),
        None => default,
    }
}
