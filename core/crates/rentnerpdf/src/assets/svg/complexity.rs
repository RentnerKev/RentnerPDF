//! What usvg will build from an SVG, measured on the parsed XML before usvg
//! converts it (D-14), so hostile SVGs fail early instead of exhausting
//! memory, CPU or the stack inside usvg.
//!
//! usvg instantiates content well beyond the elements of the markup: every
//! `<use>` copies its target, masks, filters and clip paths with
//! `objectBoundingBox` units and patterns and gradients are converted again
//! for every element that references them, markers are copied onto every
//! vertex (inside other markers too), and arcs are split into curve
//! segments. The expansion counts all of it against `max_svg_elements`:
//! one per element copy, the referenced content per reference, the marker
//! content per vertex, one per 32 curve segments and 256 per filtered
//! element (filters are rasterized). Recursion is bounded as well: usvg
//! detects only short reference cycles and recurses once per nesting level,
//! reference and marker, so any reference cycle is refused and the
//! expansion nests at most 256 levels deep. Fixed bounds stay with
//! `Limits::unlimited()`.

use std::collections::HashMap;

use krilla_svg::usvg::roxmltree::{self, Node, NodeId};

use super::geometry::{
    self, LengthBounds, MAX_ARC_SEGMENTS, MAX_EMPTY_RUN, PathProblem, absolute_factor,
};
use super::properties::{self, Styles};
use crate::error::{Error, ErrorCode};
use crate::limits::Limits;

/// The deepest nesting of elements, `<use>` copies, references and
/// markers. Each level is a few stack frames in usvg and krilla-svg;
/// 256 levels fit the 1 MiB stack of WebAssembly with room to spare.
pub(super) const MAX_DEPTH: u32 = 256;

/// Curve segments that count as one element.
const SEGMENTS_PER_ELEMENT: u64 = 32;

/// What a filtered element counts: filters are rasterized (up to 5,000
/// pixels per side each).
const FILTER_ELEMENTS: u64 = 256;

/// Selector steps usvg may take to match the `<style>` rules against the
/// elements (selector matching backtracks per descendant combinator).
const MAX_SELECTOR_STEPS: u64 = 50_000_000;

fn too_complex(limits: &Limits) -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        format!(
            "the SVG has more than {} elements with its <use> references, markers, patterns and curve segments expanded",
            limits.max_svg_elements
        ),
    )
}

fn too_deep() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        format!(
            "the SVG nests elements, <use> references, markers and references deeper than {MAX_DEPTH} levels"
        ),
    )
}

fn cycle(id: &str) -> Error {
    Error::new(
        ErrorCode::UnsupportedImage,
        format!("the SVG references #{id} from inside its own content (a reference cycle)"),
    )
}

fn path_error(problem: PathProblem, limits: &Limits) -> Error {
    match problem {
        PathProblem::HugeArc => Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "an arc in the SVG path data would be split into more than {MAX_ARC_SEGMENTS} curve segments"
            ),
        ),
        PathProblem::EmptyRun => Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "the SVG path data has more than {MAX_EMPTY_RUN} commands in a row that draw nothing"
            ),
        ),
        PathProblem::TooMany => too_complex(limits),
    }
}

/// Checks the expansion of a parsed SVG against the limits.
///
/// # Errors
///
/// [`ErrorCode::LimitExceeded`] beyond `max_svg_elements` or a fixed bound,
/// [`ErrorCode::UnsupportedImage`] for a reference cycle.
pub(super) fn check(document: &roxmltree::Document<'_>, limits: &Limits) -> Result<(), Error> {
    let (elements, depth) = shape(document);
    if depth > MAX_DEPTH {
        return Err(too_deep());
    }
    // simplecss (and usvg after it) allocates about 150 bytes per rule;
    // every rule counts as an element, an upper bound from the braces.
    let rules = document
        .descendants()
        .filter(|node| node.has_tag_name("style"))
        .filter_map(|node| node.text())
        .map(|css| css.bytes().filter(|&byte| byte == b'{').count())
        .fold(0_usize, usize::saturating_add);
    if rules > limits.max_svg_elements {
        return Err(too_complex(limits));
    }
    let styles = Styles::new(document);
    if styles.matching_cost(elements, depth) > MAX_SELECTOR_STEPS {
        return Err(selectors_too_complex());
    }
    let tree = Tree::new(document, styles, limits)?;
    let mut expansion = Expansion::new(&tree, limits);
    let size = expansion.visit(document.root_element(), Context::default(), 0)?;
    // usvg matches the rules again for every copy of an element.
    if tree.styles.matching_cost(size.cost, depth) > MAX_SELECTOR_STEPS {
        return Err(selectors_too_complex());
    }
    Ok(())
}

fn selectors_too_complex() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        "the SVG's <style> selectors would take too long to match against its elements",
    )
}

/// The number of elements and their deepest nesting, without recursion:
/// nodes come in document order, so a parent's depth is known first.
fn shape(document: &roxmltree::Document<'_>) -> (u64, u32) {
    let mut depths = vec![0_u32; document.descendants().count()];
    let (mut elements, mut deepest) = (0_u64, 0_u32);
    for node in document.descendants().filter(Node::is_element) {
        let parent = node
            .parent()
            .and_then(|parent| depths.get(parent.id().get_usize()).copied())
            .unwrap_or(0);
        let depth = parent.saturating_add(1);
        if let Some(slot) = depths.get_mut(node.id().get_usize()) {
            *slot = depth;
        }
        elements += 1;
        deepest = deepest.max(depth);
    }
    (elements, deepest)
}

/// Sorts and deduplicates node ids.
fn normalize(ids: &mut Vec<NodeId>) {
    ids.sort_unstable_by_key(|id| id.get());
    ids.dedup();
}

/// What an element itself references or turns on.
#[derive(Debug, Default)]
struct Own {
    /// Masks, clip paths and filters, converted for this element.
    references: Vec<NodeId>,
    /// The element has a filter (functions or references).
    filtered: bool,
    /// Patterns and gradients in `fill` and `stroke` (inherited).
    paints: Vec<NodeId>,
    /// A `marker` property names a marker (inherited).
    markers: bool,
}

/// The parsed document with what the expansion reads per element.
struct Tree<'a, 'input> {
    document: &'a roxmltree::Document<'input>,
    styles: Styles<'a>,
    /// Elements by `id`; repeated ids keep every element.
    ids: HashMap<&'a str, Vec<Node<'a, 'input>>>,
    /// Every `<marker>`.
    markers: Vec<Node<'a, 'input>>,
    /// Curve segments of every shape, by node.
    segments: HashMap<NodeId, u64>,
}

impl<'a, 'input> Tree<'a, 'input> {
    fn new(
        document: &'a roxmltree::Document<'input>,
        styles: Styles<'a>,
        limits: &Limits,
    ) -> Result<Self, Error> {
        let mut ids: HashMap<&'a str, Vec<Node<'a, 'input>>> = HashMap::new();
        let mut markers = Vec::new();
        for node in document.descendants().filter(Node::is_element) {
            if let Some(id) = node.attribute("id") {
                ids.entry(id).or_default().push(node);
            }
            if node.tag_name().name() == "marker" {
                markers.push(node);
            }
        }
        let bounds = length_bounds(document, &styles);
        let mut budget = u64::try_from(limits.max_svg_elements)
            .unwrap_or(u64::MAX)
            .saturating_mul(SEGMENTS_PER_ELEMENT);
        let mut segments = HashMap::new();
        for node in document.descendants().filter(Node::is_element) {
            let count = shape_segments(node, bounds, budget)
                .map_err(|problem| path_error(problem, limits))?;
            if let Some(count) = count {
                budget = budget.saturating_sub(count);
                segments.insert(node.id(), count);
            }
        }
        Ok(Self {
            document,
            styles,
            ids,
            markers,
            segments,
        })
    }

    /// The elements `id` names whose tag is one of `kinds` (any tag if empty).
    fn targets(&self, id: &str, kinds: &[&str]) -> Vec<Node<'a, 'input>> {
        self.ids
            .get(id)
            .into_iter()
            .flatten()
            .copied()
            .filter(|node| kinds.is_empty() || kinds.contains(&node.tag_name().name()))
            .collect()
    }

    fn own(&self, node: Node<'a, 'a>) -> Own {
        let mut own = Own::default();
        for (name, value) in properties::declarations(node, &self.styles) {
            let kinds: &[&str] = match name {
                "mask" => &["mask"],
                "clip-path" => &["clipPath"],
                "filter" => {
                    let value = value.trim();
                    own.filtered |= !value.is_empty() && value != "none";
                    &["filter"]
                }
                "fill" | "stroke" => &["pattern", "linearGradient", "radialGradient"],
                "marker" | "marker-start" | "marker-mid" | "marker-end" => {
                    own.markers |= properties::urls(value).next().is_some();
                    continue;
                }
                _ => continue,
            };
            let list = if matches!(name, "fill" | "stroke") {
                &mut own.paints
            } else {
                &mut own.references
            };
            for id in properties::urls(value) {
                list.extend(self.targets(id, kinds).iter().map(Node::id));
            }
        }
        normalize(&mut own.references);
        normalize(&mut own.paints);
        own
    }
}

/// The curve segments of a shape element; `None` for other elements.
fn shape_segments(
    node: Node<'_, '_>,
    bounds: LengthBounds,
    budget: u64,
) -> Result<Option<u64>, PathProblem> {
    let radius = |names: &[&str]| {
        names
            .iter()
            .filter_map(|name| node.attribute(*name))
            .filter_map(|value| geometry::length_bound(value, bounds))
            .fold(0.0_f64, f64::max)
    };
    let segments = match node.tag_name().name() {
        "path" => geometry::path_segments(node.attribute("d").unwrap_or_default(), budget)?,
        "polyline" | "polygon" => {
            geometry::points_segments(node.attribute("points").unwrap_or_default()) + 1
        }
        "line" => 2,
        "circle" => geometry::ellipse_segments(radius(&["r"])) + 2,
        "ellipse" | "rect" => geometry::ellipse_segments(radius(&["rx", "ry"])) + 5,
        _ => return Ok(None),
    };
    if segments > budget {
        return Err(PathProblem::TooMany);
    }
    Ok(Some(segments))
}

/// Upper bounds of the font size and viewport that `em`, `ex` and `%`
/// lengths of radii resolve against. Relative font sizes and viewports
/// compound per nesting level; any relative value in a `<style>` sheet may
/// apply at every level.
fn length_bounds(document: &roxmltree::Document<'_>, styles: &Styles<'_>) -> LengthBounds {
    // usvg's default font size is 12 and named sizes stay below 48.
    let mut font = Compound::new(48.0);
    for node in document.descendants().filter(Node::is_element) {
        let style = node
            .attribute("style")
            .into_iter()
            .flat_map(simplecss::DeclarationTokenizer::from)
            .map(|declaration| (declaration.name, declaration.value));
        let attributes = node
            .attributes()
            .filter(|attribute| attribute.namespace().is_none())
            .map(|attribute| (attribute.name(), attribute.value()));
        for (name, value) in attributes.chain(style) {
            font.add_font(name, value, false);
        }
    }
    for (name, value) in styles.all_declarations() {
        font.add_font(name, value, true);
    }
    let font_size = font.bound();
    // usvg's default size is 100 × 100.
    let mut viewport = Compound::new(100.0);
    for node in document.descendants().filter(Node::is_element) {
        for name in ["width", "height"] {
            let Some(value) = node.attribute(name) else {
                continue;
            };
            let Ok(length) = value.trim().parse::<svgtypes::Length>() else {
                continue;
            };
            let number = length.number.abs();
            match length.unit {
                svgtypes::LengthUnit::Percent => viewport.relative(number / 100.0, false),
                svgtypes::LengthUnit::Em => viewport.absolute(number * font_size),
                svgtypes::LengthUnit::Ex => viewport.absolute(number * font_size / 2.0),
                unit => viewport.absolute(number * absolute_factor(unit)),
            }
        }
        if let Some(view_box) = node
            .attribute("viewBox")
            .and_then(|value| value.parse::<svgtypes::ViewBox>().ok())
        {
            viewport.absolute(view_box.w.abs().max(view_box.h.abs()));
        }
    }
    LengthBounds {
        font_size,
        viewport: viewport.bound(),
    }
}

/// The largest absolute value times the largest relative factor once per
/// relative value (or per nesting level).
struct Compound {
    absolute: f64,
    factor: f64,
    times: u32,
    every_level: bool,
}

impl Compound {
    fn new(absolute: f64) -> Self {
        Self {
            absolute,
            factor: 1.0,
            times: 0,
            every_level: false,
        }
    }

    fn absolute(&mut self, value: f64) {
        if value.is_finite() {
            self.absolute = self.absolute.max(value);
        }
    }

    fn relative(&mut self, factor: f64, every_level: bool) {
        if factor > 1.0 {
            self.factor = self.factor.max(factor);
            self.times = self.times.saturating_add(1);
            self.every_level |= every_level;
        }
    }

    /// A `font-size` or `font` value.
    fn add_font(&mut self, name: &str, value: &str, every_level: bool) {
        if !matches!(name, "font-size" | "font") {
            return;
        }
        for token in value.split(|c: char| c.is_whitespace() || c == '/') {
            if token == "larger" {
                self.relative(1.2, every_level);
                continue;
            }
            let Ok(length) = token.parse::<svgtypes::Length>() else {
                continue;
            };
            let number = length.number.abs();
            match length.unit {
                svgtypes::LengthUnit::Em => self.relative(number, every_level),
                svgtypes::LengthUnit::Ex => self.relative(number / 2.0, every_level),
                svgtypes::LengthUnit::Percent => self.relative(number / 100.0, every_level),
                unit => self.absolute(number * absolute_factor(unit)),
            }
        }
    }

    fn bound(&self) -> f64 {
        let times = if self.every_level {
            MAX_DEPTH
        } else {
            self.times
        };
        let times = i32::try_from(times).unwrap_or(i32::MAX);
        let value = self.absolute * self.factor.powi(times);
        if value.is_finite() {
            value.min(f64::from(f32::MAX))
        } else {
            f64::from(f32::MAX)
        }
    }
}

/// What an element inherits from where it is instantiated.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
struct Context {
    markers: bool,
    /// Interned set of inherited paint servers; 0 is the empty set.
    paints: u32,
}

/// An element's expansion: what it counts and how deep it nests.
#[derive(Debug, Clone, Copy, Default)]
struct Size {
    cost: u64,
    height: u32,
}

impl Size {
    fn add(&mut self, other: Self) {
        self.cost = self.cost.saturating_add(other.cost);
        self.height = self.height.max(other.height.saturating_add(1));
    }

    fn add_times(&mut self, other: Self, times: u64) {
        self.cost = self.cost.saturating_add(other.cost.saturating_mul(times));
        self.height = self.height.max(other.height.saturating_add(1));
    }
}

struct Expansion<'t, 'a, 'input> {
    tree: &'t Tree<'a, 'input>,
    limits: &'t Limits,
    limit: u64,
    own: HashMap<NodeId, Own>,
    /// Inherited context of elements at their place in the document.
    placed: HashMap<NodeId, Context>,
    paint_sets: Vec<Vec<NodeId>>,
    paint_ids: HashMap<Vec<NodeId>, u32>,
    sizes: HashMap<(NodeId, Context), Size>,
    /// Elements being expanded.
    active: Vec<bool>,
    /// `<marker>` elements being expanded.
    markers_active: u32,
    /// [`Expansion::marker`] outside any marker's content.
    marker_cache: Option<Size>,
}

impl<'t, 'a, 'input> Expansion<'t, 'a, 'input> {
    fn new(tree: &'t Tree<'a, 'input>, limits: &'t Limits) -> Self {
        let nodes = tree.document.descendants().count();
        Self {
            tree,
            limits,
            limit: u64::try_from(limits.max_svg_elements).unwrap_or(u64::MAX),
            own: HashMap::new(),
            placed: HashMap::new(),
            paint_sets: vec![Vec::new()],
            paint_ids: HashMap::from([(Vec::new(), 0)]),
            sizes: HashMap::new(),
            active: vec![false; nodes],
            markers_active: 0,
            marker_cache: None,
        }
    }

    fn own(&mut self, node: Node<'a, 'input>) -> &Own {
        let tree = self.tree;
        self.own.entry(node.id()).or_insert_with(|| tree.own(node))
    }

    fn is_active(&self, node: Node<'_, '_>) -> bool {
        self.active
            .get(node.id().get_usize())
            .copied()
            .unwrap_or(false)
    }

    fn set_active(&mut self, node: Node<'_, '_>, active: bool) {
        if let Some(slot) = self.active.get_mut(node.id().get_usize()) {
            *slot = active;
        }
    }

    /// `context` with the element's own inherited properties applied.
    fn inherit(&mut self, context: Context, node: Node<'a, 'input>) -> Context {
        let own = self.own(node);
        let markers = context.markers || own.markers;
        if own.paints.is_empty() {
            return Context { markers, ..context };
        }
        let paints = own.paints.clone();
        let mut set = self.paint_set(context.paints);
        set.extend(paints);
        normalize(&mut set);
        let next = u32::try_from(self.paint_sets.len()).unwrap_or(u32::MAX);
        let paints = *self.paint_ids.entry(set.clone()).or_insert_with(|| next);
        if paints == next {
            self.paint_sets.push(set);
        }
        Context { markers, paints }
    }

    fn paint_set(&self, id: u32) -> Vec<NodeId> {
        usize::try_from(id)
            .ok()
            .and_then(|id| self.paint_sets.get(id))
            .cloned()
            .unwrap_or_default()
    }

    /// What an element inherits at its place in the document, where
    /// referenced content is converted.
    fn placed(&mut self, node: Node<'a, 'input>) -> Context {
        if let Some(context) = self.placed.get(&node.id()) {
            return *context;
        }
        let ancestors: Vec<_> = node.ancestors().skip(1).filter(Node::is_element).collect();
        let mut context = Context::default();
        for ancestor in ancestors.into_iter().rev() {
            context = self.inherit(context, ancestor);
        }
        self.placed.insert(node.id(), context);
        context
    }

    /// Expands referenced content, converted where it is defined.
    fn reference(&mut self, target: Node<'a, 'input>, depth: u32) -> Result<Size, Error> {
        if self.is_active(target) {
            return Err(cycle(target.attribute("id").unwrap_or_default()));
        }
        let context = self.placed(target);
        self.visit(target, context, depth)
    }

    /// The largest marker, as usvg draws it on a vertex: markers being
    /// drawn are skipped, as usvg skips recursive markers.
    fn marker(&mut self, depth: u32) -> Result<Size, Error> {
        // Outside every marker's content the answer is always the same.
        let outermost = self.markers_active == 0;
        if outermost && let Some(size) = self.marker_cache {
            if depth.saturating_add(size.height) > MAX_DEPTH {
                return Err(too_deep());
            }
            return Ok(size);
        }
        let mut largest = Size::default();
        for marker in self.tree.markers.clone() {
            if self.is_active(marker) {
                continue;
            }
            let context = self.placed(marker);
            let size = self.visit(marker, context, depth)?;
            largest.cost = largest.cost.max(size.cost);
            largest.height = largest.height.max(size.height);
        }
        if outermost {
            self.marker_cache = Some(largest);
        }
        Ok(largest)
    }

    fn visit(
        &mut self,
        node: Node<'a, 'input>,
        context: Context,
        depth: u32,
    ) -> Result<Size, Error> {
        if depth > MAX_DEPTH {
            return Err(too_deep());
        }
        if let Some(size) = self.sizes.get(&(node.id(), context)) {
            if depth.saturating_add(size.height) > MAX_DEPTH {
                return Err(too_deep());
            }
            return Ok(*size);
        }
        let is_marker = node.tag_name().name() == "marker";
        self.set_active(node, true);
        self.markers_active += u32::from(is_marker);
        let size = self.expand(node, context, depth);
        self.markers_active -= u32::from(is_marker);
        self.set_active(node, false);
        let size = size?;
        self.check(size)?;
        self.sizes.insert((node.id(), context), size);
        Ok(size)
    }

    fn expand(
        &mut self,
        node: Node<'a, 'input>,
        context: Context,
        depth: u32,
    ) -> Result<Size, Error> {
        let tree = self.tree;
        let here = self.inherit(context, node);
        let tag = node.tag_name().name();
        let segments = tree.segments.get(&node.id()).copied();
        let mut size = Size {
            cost: 1 + segments.unwrap_or(0).div_ceil(SEGMENTS_PER_ELEMENT),
            height: 0,
        };
        let next = depth + 1;
        for child in node.children().filter(Node::is_element) {
            size.add(self.visit(child, here, next)?);
            self.check(size)?;
        }
        if let Some(id) = properties::href(node) {
            match tag {
                // A copy of the target, inheriting from the `<use>`.
                "use" => {
                    for target in tree.targets(id, &[]) {
                        if self.is_active(target) {
                            return Err(cycle(id));
                        }
                        size.add(self.visit(target, here, next)?);
                    }
                }
                "pattern" | "linearGradient" | "radialGradient" | "filter" | "textPath"
                | "feImage" => {
                    for target in tree.targets(id, &[]) {
                        size.add(self.reference(target, next)?);
                    }
                }
                _ => {}
            }
            self.check(size)?;
        }
        let (references, filtered) = {
            let own = self.own(node);
            (own.references.clone(), own.filtered)
        };
        for target in references {
            if let Some(target) = tree.document.get_node(target) {
                size.add(self.reference(target, next)?);
                self.check(size)?;
            }
        }
        if filtered {
            size.cost = size.cost.saturating_add(FILTER_ELEMENTS);
        }
        if here.paints != 0 && is_painted(tag) {
            let times = paint_copies(node);
            for target in self.paint_set(here.paints) {
                if let Some(target) = tree.document.get_node(target) {
                    size.add_times(self.reference(target, next)?, times);
                    self.check(size)?;
                }
            }
        }
        if let Some(segments) = segments
            && here.markers
            && !tree.markers.is_empty()
        {
            // At most one marker per vertex and kind, plus the ends.
            let vertices = segments.saturating_add(1);
            size.add_times(self.marker(next)?, vertices);
            self.check(size)?;
        }
        Ok(size)
    }

    fn check(&self, size: Size) -> Result<(), Error> {
        if size.cost > self.limit {
            return Err(too_complex(self.limits));
        }
        Ok(())
    }
}

/// Elements usvg paints with their `fill` and `stroke`.
fn is_painted(tag: &str) -> bool {
    matches!(
        tag,
        "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "text"
            | "tspan"
            | "textPath"
    )
}

/// How often usvg copies an element's paint servers: once per shape, once
/// per character of text (each glyph becomes a path).
fn paint_copies(node: Node<'_, '_>) -> u64 {
    let characters: usize = node
        .children()
        .filter(Node::is_text)
        .filter_map(|text| text.text())
        .map(|text| text.chars().count())
        .sum();
    u64::try_from(characters)
        .unwrap_or(u64::MAX)
        .saturating_add(1)
}
