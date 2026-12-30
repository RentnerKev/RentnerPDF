//! Pagination internals (colocated, see 08 – Testing): scenarios that read
//! page fragments and wrap diagnostics, and the property tests with random
//! documents (Spike A follow-up). What reaches the PDF is tested through the
//! public API in `tests/layout.rs`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "test code asserts invariants"
)]

mod alignment;
mod aspect_ratio;
mod background_images;
mod baselines;
mod blank_pages;
mod collapsed_borders;
mod columns;
mod content_limits;
mod data_tables;
mod decorations;
mod direction;
mod frames;
mod gradients;
mod indent;
mod inline_boxes;
mod invariants;
mod lists;
mod long_tables;
mod nesting;
mod notes;
mod opacity;
mod outline;
mod paint;
mod pictures;
mod properties;
mod references;
mod scenarios;
mod shadows;
mod snapshots;
mod svg;
mod tables;
mod templates;
mod transforms;
mod truncation;
mod visibility;

use std::sync::LazyLock;

use serde_json::{Value, json};

use super::flow::EPSILON;
use super::paginate::{Fragment, FragmentKind, Pagination, WrapReason};
use super::tree::{BoxId, BoxTree};
use crate::assets::{self, AssetCache, Assets};
use crate::cancel::CancelToken;
use crate::decode::decode;
use crate::engine::FontSet;
use crate::limits::Limits;
use crate::parallel::Parallel;
use crate::style::{StyleSystem, style_document};
use crate::test_support::{NOTO_SANS_REGULAR_BOLD, font_registry};
use crate::text::{DEFAULT_MAX_RUNS, FontRegistry, RunCache, TextContext};

/// Noto Sans regular and bold from the npm package's bundled fonts.
static FONTS: LazyLock<FontSet> =
    LazyLock::new(|| FontSet::new(0, 0, font_registry(NOTO_SANS_REGULAR_BOLD)));

static STYLES: LazyLock<StyleSystem> = LazyLock::new(StyleSystem::new);

/// One shaped-run cache for all tests, which run on many threads.
static RUNS: LazyLock<RunCache> = LazyLock::new(|| RunCache::new(DEFAULT_MAX_RUNS));

static NOT_CANCELLED: LazyLock<CancelToken> = LazyLock::new(CancelToken::new);

/// The text context of a test render with `fonts`.
fn text_context<'a>(fonts: &'a FontRegistry, limits: &'a Limits) -> TextContext<'a> {
    TextContext {
        fonts,
        runs: &RUNS,
        limits,
        cancel: &NOT_CANCELLED,
        progress: &crate::progress::NO_PROGRESS,
        hyphenation: None,
    }
}

/// Reads the assets of `document` without a cache, as a non-strict render.
fn load_assets(
    document: &crate::ir::Document,
    buffers: Vec<Vec<u8>>,
    fonts: &FontSet,
    limits: &Limits,
) -> Result<Assets<'static>, crate::Error> {
    let cache = AssetCache::new(0);
    let context = assets::LoadContext {
        buffers: &crate::buffers::Buffers::default(),
        cache: &cache,
        fonts,
        runs: &RUNS,
        limits,
        parallel: Default::default(),
        cancel: &NOT_CANCELLED,
        strict: false,
    };
    let buffers = buffers.into_iter().map(std::borrow::Cow::Owned).collect();
    assets::load(document, buffers, &context).map(|(assets, _)| assets)
}

/// A laid-out and paginated document.
struct Laid {
    tree: BoxTree,
    pagination: Pagination,
    /// What placeholders show on each page.
    facts: super::fields::Facts,
    /// Headers and footers, painted per page.
    regions: Option<super::regions::RegionMeasurements>,
}

/// One line or atomic box on a page: the units pagination places.
#[derive(Debug, Clone, Copy)]
struct Unit<'a> {
    page: usize,
    /// Position among the page's units.
    order: usize,
    fragment: &'a Fragment,
}

fn lay_out(json: &str) -> Laid {
    try_lay_out(json, &Limits::default()).unwrap_or_else(|error| panic!("layout failed: {error}"))
}

fn try_lay_out(json: &str, limits: &Limits) -> Result<Laid, crate::Error> {
    try_lay_out_with_assets(json, Vec::new(), limits)
}

fn try_lay_out_with_assets(
    json: &str,
    assets: Vec<Vec<u8>>,
    limits: &Limits,
) -> Result<Laid, crate::Error> {
    let document = decode(json.as_bytes(), &assets, limits)?;
    let assets = load_assets(&document, assets, &FONTS, limits)?;
    let (styles, _) = style_document(&document, &STYLES, false)?;
    let text = text_context(FONTS.registry(), limits);
    let run = super::run(&document, styles, text, Parallel::default(), &assets)?;
    Ok(Laid {
        tree: run.tree,
        pagination: run.pagination,
        facts: run.facts,
        regions: Some(run.regions),
    })
}

impl Laid {
    /// The display list, with headers and footers (once per `Laid`).
    fn display(&mut self) -> crate::display::DisplayList {
        self.display_pages(&(0..usize::MAX))
    }

    /// The pages in `range` only, as for the live preview.
    fn display_pages(&mut self, range: &std::ops::Range<usize>) -> crate::display::DisplayList {
        let regions = self.regions.take().expect("painted once");
        let text_limits = Limits::default();
        let text = text_context(FONTS.registry(), &text_limits);
        let (anchors, outline) = super::placements::navigation(
            &self.tree,
            &self.pagination,
            regions.positions,
            text.cancel,
        )
        .expect("navigation");
        let mut pages = Vec::new();
        super::paint::paint(
            &mut self.tree,
            &self.pagination,
            &[],
            &self.facts,
            text,
            None,
            range,
            &mut |_, page| {
                pages.push(std::mem::take(page));
                Ok(())
            },
        )
        .expect("paint");
        crate::display::DisplayList {
            pages,
            anchors,
            outline,
        }
    }

    fn page_count(&self) -> usize {
        self.pagination.pages.len()
    }

    /// The node at an IR path such as `pages[0].children[1]`.
    fn node(&self, path: &str) -> BoxId {
        (0..self.tree.nodes.len())
            .map(BoxId::from_index)
            .find(|id| self.tree.path(*id) == path)
            .unwrap_or_else(|| panic!("no node at {path}"))
    }

    fn units(&self) -> Vec<Unit<'_>> {
        let mut units = Vec::new();
        for (page, fragments) in self.pagination.pages.iter().enumerate() {
            let mut order = 0;
            for fragment in &fragments.fragments {
                if matches!(
                    fragment.kind,
                    FragmentKind::Lines { .. } | FragmentKind::Atomic { .. }
                ) {
                    units.push(Unit {
                        page,
                        order,
                        fragment,
                    });
                    order += 1;
                }
            }
        }
        units
    }

    /// Whether `ancestor` is `node` or one of its ancestors.
    fn contains(&self, ancestor: BoxId, node: BoxId) -> bool {
        let mut current = Some(node);
        while let Some(id) = current {
            if id == ancestor {
                return true;
            }
            current = self.tree.node(id).parent;
        }
        false
    }

    /// Units that belong to `node`: its own and its descendants'.
    fn units_of(&self, node: BoxId) -> Vec<Unit<'_>> {
        self.units()
            .into_iter()
            .filter(|unit| self.contains(node, unit.fragment.node))
            .collect()
    }

    /// Pages that hold units of `node`, in order and without repeats.
    fn pages_of(&self, node: BoxId) -> Vec<usize> {
        let mut pages: Vec<usize> = self.units_of(node).iter().map(|unit| unit.page).collect();
        pages.dedup();
        pages
    }

    /// Line ranges of a text node, per fragment.
    fn line_fragments(&self, node: BoxId) -> Vec<(usize, std::ops::Range<usize>)> {
        self.units()
            .iter()
            .filter(|unit| unit.fragment.node == node)
            .filter_map(|unit| match &unit.fragment.kind {
                FragmentKind::Lines { lines, .. } => Some((unit.page, lines.clone())),
                _ => None,
            })
            .collect()
    }

    fn has_diagnostic(&self, node: BoxId, reason: WrapReason) -> bool {
        self.pagination
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.node == node && diagnostic.reason == reason)
    }
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= EPSILON,
        "expected {expected}, got {actual}"
    );
}

fn text_node(text: &str) -> Value {
    json!({ "t": "text", "text": text })
}

fn row(cells: Vec<Value>) -> Value {
    json!({ "t": "row", "children": cells })
}

fn view(class: &str, children: &[String]) -> String {
    format!(
        r#"{{"t":"view","className":"{class}","children":[{}]}}"#,
        children.join(",")
    )
}

/// A document with one page of `width` × `height` points without padding
/// and 10 pt text on 12 pt lines.
fn document(width: f32, height: f32, children: Vec<Value>) -> String {
    json!({
        "v": 1,
        "pages": [{
            "size": { "width": width, "height": height },
            "className": "text-[10pt] leading-[12pt]",
            "children": children,
        }],
    })
    .to_string()
}
