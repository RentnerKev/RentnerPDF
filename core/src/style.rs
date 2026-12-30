//! `className` and typed `style` (D-08) with the built-in Tailwind theme (D-22).
//!
//! Class strings are parsed with Tailwind CSS v4 semantics by const tables
//! (`utilities/table.rs`) plus one value resolver per utility kind. A class
//! string becomes a [`ClassList`]: typed declarations sorted into the
//! documented cascade, cached per engine by the whole string and memoized per
//! sibling context. [`document::style_document`] applies class lists and typed
//! `style` objects to an IR document, with inheritance, and collects warnings.
//!
//! Lengths follow the browser: `px` = 0.75 pt, `rem` = root font size
//! (16 px = 12 pt by default); print units are valid everywhere.

mod align;
mod background;
mod between;
mod candidate;
mod class_list;
mod color;
mod computed;
mod decl;
mod document;
mod gradient;
mod inline;
mod list;
mod position;
mod shadow;
mod suggest;
mod text_decoration;
mod theme;
mod transform;
mod units;
mod utilities;
mod values;
mod variant;

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

pub(crate) use align::{Align, Alignment, Distribute};
pub(crate) use background::{BackgroundRepeat, BackgroundSize, BackgroundStyle};
pub(crate) use color::{Color, ColorKeyword, Rgba, lerp, parse_color, parse_hex, parse_keyword};
pub(crate) use computed::{ComputedStyle, Edges};
pub(crate) use decl::{
    AspectRatio, BorderStyle, BreakBetween, BreakInside, Direction, Display, FlexDirection,
    FlexWrap, GridLine, GridTemplate, LengthOrAuto, ObjectFit, ObjectPosition, Overflow, Position,
    Size, TextDecorationLine, TextDecorationStyle, TextTransform, Track, TrackBreadth,
    VerticalAlign,
};
pub(crate) use document::{
    ColorId, ColumnRole, ColumnWidth, ComputedId, DocumentStyles, LineHeight, ListMarkerId,
    NodeStyle, PageStyle, StylePools, StyledInline, TableStyle, TextStyle, TextStyleId,
    style_document,
};
pub(crate) use gradient::{Gradient, GradientShape, LinearDirection, RadialExtent, RadialSize};
pub(crate) use list::{ListStylePosition, ListStyleType, MarkerContent, Numbering, Symbol};
pub(crate) use shadow::BoxShadow;
pub(crate) use suggest::closest;
pub(crate) use text_decoration::{TextDecoration, TextDecorations};
pub use theme::{DEFAULT_THEME_SCOPE, ThemeOptions, ThemeStylesheet};
pub(crate) use transform::Transform;
pub(crate) use units::{Length, PT_PER_PX, absolute_points};
pub(crate) use values::{CssValueSyntax, font_families, split_top_level_with};
pub(crate) use variant::NodeContext;

use class_list::{ClassList, parse_class_list};
use theme::Theme;
use units::UnitContext;
use utilities::Registry;

/// Distinct class strings an engine keeps parsed. Real documents use a few
/// hundred; each shard replaces its oldest entry when it fills up.
const MAX_CACHED_CLASS_NAMES: usize = 8_192;
const CLASS_CACHE_SHARDS: usize = 32;

#[derive(Default)]
struct ClassCache {
    lists: HashMap<Arc<str>, Arc<ClassList>>,
    order: VecDeque<Arc<str>>,
}

#[repr(align(64))]
#[derive(Default)]
struct PaddedClassShard(RwLock<ClassCache>);

/// The utility tables, indexed once per process.
static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::default);

/// The built-in theme for the default root font size, built once per process.
static DEFAULT_THEME: LazyLock<Arc<Theme>> =
    LazyLock::new(|| Arc::new(Theme::rentnerpdf_default(UnitContext::default())));

/// Per-engine styling state: the theme and the class string cache.
pub(crate) struct StyleSystem {
    theme: Arc<Theme>,
    shards: [PaddedClassShard; CLASS_CACHE_SHARDS],
    hashes: RandomState,
}

impl StyleSystem {
    pub(crate) fn new() -> Self {
        Self::with_theme(Arc::clone(&DEFAULT_THEME))
    }

    /// The built-in theme with an app theme on top, and the warnings for
    /// the parts of it that could not be read. The default options share
    /// the process-wide built-in theme.
    pub(crate) fn from_options(options: &ThemeOptions) -> (Self, Vec<crate::Warning>) {
        if options.is_default() {
            return (Self::new(), Vec::new());
        }
        let (theme, issues) = Theme::from_options(options);
        let warnings = issues.iter().map(|issue| issue.warning(options)).collect();
        (Self::with_theme(Arc::new(theme)), warnings)
    }

    fn with_theme(theme: Arc<Theme>) -> Self {
        Self {
            theme,
            shards: std::array::from_fn(|_| PaddedClassShard::default()),
            hashes: RandomState::new(),
        }
    }

    pub(crate) fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The parsed class list for a class string, shared while cached.
    pub(crate) fn class_list(&self, class_name: &str) -> Arc<ClassList> {
        let shard =
            &self.shards[self.hashes.hash_one(class_name) as usize & (CLASS_CACHE_SHARDS - 1)].0;
        if let Some(cached) = shard
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .lists
            .get(class_name)
        {
            return Arc::clone(cached);
        }
        let parsed = Arc::new(parse_class_list(class_name, &REGISTRY, &self.theme));
        let mut cache = shard.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = cache.lists.get(class_name) {
            return Arc::clone(cached);
        }
        if cache.lists.len() >= MAX_CACHED_CLASS_NAMES / CLASS_CACHE_SHARDS
            && let Some(oldest) = cache.order.pop_front()
        {
            cache.lists.remove(&oldest);
        }
        let name: Arc<str> = Arc::from(class_name);
        cache.order.push_back(Arc::clone(&name));
        cache.lists.insert(name, Arc::clone(&parsed));
        parsed
    }
}

#[cfg(test)]
mod tests;
