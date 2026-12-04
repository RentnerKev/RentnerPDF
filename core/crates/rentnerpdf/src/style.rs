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

mod candidate;
mod class_list;
mod color;
mod computed;
mod decl;
mod document;
mod inline;
mod suggest;
mod theme;
mod units;
mod utilities;
mod values;
mod variant;

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

pub(crate) use color::{Color, ColorKeyword, Rgba, parse_hex, parse_keyword};
pub(crate) use computed::{ComputedStyle, Edges};
pub(crate) use decl::{
    Align, BorderStyle, BreakBetween, BreakInside, Direction, Display, Distribute, FlexDirection,
    FlexWrap, GridLine, GridTemplate, LengthOrAuto, ObjectFit, ObjectPosition, Overflow, Position,
    Size, TextTransform, Track, TrackBreadth, VerticalAlign,
};
pub(crate) use document::{
    ColumnWidth, DocumentStyles, LineHeight, NodeStyle, PageStyle, TextDecorations, TextStyle,
    style_document,
};
pub use theme::{DEFAULT_THEME_SCOPE, ThemeOptions, ThemeStylesheet};
pub(crate) use units::Length;
pub(crate) use values::{CssValueSyntax, font_families, split_top_level_with};

use class_list::{ClassList, parse_class_list};
use theme::Theme;
use units::UnitContext;
use utilities::Registry;

/// Distinct class strings an engine keeps parsed. Real documents use a few
/// hundred; untrusted input cannot grow the cache beyond this bound, later
/// strings are parsed on every use instead.
const MAX_CACHED_CLASS_NAMES: usize = 8_192;

/// The utility tables, indexed once per process.
static REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::default);

/// The built-in theme for the default root font size, built once per process.
static DEFAULT_THEME: LazyLock<Arc<Theme>> =
    LazyLock::new(|| Arc::new(Theme::rentnerpdf_default(UnitContext::default())));

/// Per-engine styling state: the theme and the class string cache.
pub(crate) struct StyleSystem {
    theme: Arc<Theme>,
    cache: RwLock<HashMap<Box<str>, Arc<ClassList>>>,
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
            cache: RwLock::default(),
        }
    }

    pub(crate) fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The parsed class list for a `className` string; repeated strings are
    /// parsed once per engine.
    pub(crate) fn class_list(&self, class_name: &str) -> Arc<ClassList> {
        // A panic while holding the lock cannot leave a half-written entry
        // (inserts are single calls), so a poisoned cache is still consistent.
        if let Some(cached) = self
            .cache
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(class_name)
        {
            return Arc::clone(cached);
        }
        let parsed = Arc::new(parse_class_list(class_name, &REGISTRY, &self.theme));
        let mut cache = self.cache.write().unwrap_or_else(PoisonError::into_inner);
        if cache.len() < MAX_CACHED_CLASS_NAMES {
            cache.insert(class_name.into(), Arc::clone(&parsed));
        }
        parsed
    }
}

#[cfg(test)]
mod tests;
