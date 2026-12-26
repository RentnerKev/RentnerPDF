//! Theme tokens, typed for utility lookups. The built-in default is Tailwind
//! v4's `theme.css` (embedded unchanged), `@rentnerkev/pdf/tailwind.css` and
//! engine-only paper values for the shared `--rentner-*` tokens; app
//! stylesheets (`themeFromCss()`) and JS overrides layer on top (D-22).

pub(crate) mod css;
mod issue;
mod options;
mod source;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, OnceLock};

use super::color::{Color, parse_color};
use super::decl::{AspectRatio, LineHeight};
use super::shadow::ShadowSide;
use super::units::{Length, UnitContext};
use super::values::{
    CssValueSyntax, MAX_VALUE_BYTES, Quantity, VarCache, VarError, eval_quantity, font_families,
    split_top_level, split_top_level_with, substitute_vars,
};
use crate::text::MAX_FONT_SIZE;
use css::read_theme_css;
pub(crate) use issue::ThemeIssue;
pub use options::{DEFAULT_THEME_SCOPE, ThemeOptions, ThemeStylesheet};
use source::{Origin, ThemeSource};

/// Tailwind CSS v4.3.5 `theme.css` (MIT, see `assets/theme/TAILWIND-LICENSE`).
const TAILWIND_THEME_CSS: &str = include_str!("../../assets/theme/tailwind-theme.css");
/// `@rentnerkev/pdf/tailwind.css`: the same file serves editors
/// (IntelliSense), tailwind-merge users and the engine's built-in tokens.
pub(crate) const RENTNERPDF_TAILWIND_CSS: &str = include_str!("../../assets/theme/tailwind.css");
/// Engine-only paper values for the sibling packages' `--rentner-*` tokens.
const PAPER_TOKENS_CSS: &str = include_str!("../../assets/theme/paper-tokens.css");

/// Depth of `var()` reference chains.
pub(crate) const MAX_VAR_DEPTH: usize = 32;
/// App stylesheets per theme; later ones are ignored with a warning.
pub(crate) const MAX_STYLESHEETS: usize = 256;
/// JS override variables per theme; later ones are ignored with a warning.
pub(crate) const MAX_VARIABLES: usize = 10_000;
/// Scope selectors per stylesheet.
pub(crate) const MAX_SCOPES: usize = 32;
/// Bytes of one scope selector.
pub(crate) const MAX_SCOPE_BYTES: usize = 256;
/// Accepted root font sizes in CSS pixels.
const ROOT_FONT_SIZE_PX: std::ops::RangeInclusive<f32> = 1.0..=1_000.0;

/// The built-in layers, read once per process.
static BUILT_IN: LazyLock<(ThemeSource, Vec<ThemeIssue>)> = LazyLock::new(|| {
    let mut source = ThemeSource::default();
    let mut issues = Vec::new();
    for css in [
        TAILWIND_THEME_CSS,
        RENTNERPDF_TAILWIND_CSS,
        PAPER_TOKENS_CSS,
    ] {
        let read = read_theme_css(css, &[]);
        issues.extend(read.issues.iter().map(|issue| ThemeIssue::Css {
            origin: Origin::BuiltIn,
            issue: issue.clone(),
        }));
        source.apply_css(read, Origin::BuiltIn);
    }
    (source, issues)
});

struct BuiltInColor {
    value: &'static str,
    parsed: OnceLock<Option<Color>>,
}

/// A custom theme can reuse a built-in color when its final resolved value
/// exactly matches the built-in literal. Resets and variable resolution still
/// run before this lookup, and the cache contains only built-in tokens.
static BUILT_IN_COLORS: LazyLock<Vec<(&str, BuiltInColor)>> = LazyLock::new(|| {
    let source = &BUILT_IN.0;
    // Theme names are already sorted. Stripping their common prefix preserves
    // that order for the lookups during classification.
    source
        .theme_names()
        .into_iter()
        .filter_map(|name| {
            let key = name.strip_prefix("--color-")?;
            let entry = source.lookup(name)?;
            Some((
                key,
                BuiltInColor {
                    value: &entry.value,
                    parsed: OnceLock::new(),
                },
            ))
        })
        .collect()
});

fn built_in_color(name: &str) -> Option<&'static BuiltInColor> {
    let index = BUILT_IN_COLORS
        .binary_search_by(|(token, _)| token.cmp(&name))
        .ok()?;
    Some(&BUILT_IN_COLORS[index].1)
}

/// A `--text-*` token with its paired properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FontSizeToken {
    pub(crate) size: Length,
    pub(crate) line_height: Option<LineHeight>,
    pub(crate) letter_spacing: Option<Length>,
    pub(crate) font_weight: Option<u16>,
}

/// Typed theme tokens plus every resolved custom property.
#[derive(Debug, Clone)]
pub(crate) struct Theme {
    units: UnitContext,
    vars: HashMap<Box<str>, Box<str>>,
    colors: HashMap<Box<str>, Color>,
    spacing: Option<Length>,
    spacing_named: HashMap<Box<str>, Length>,
    text: HashMap<Box<str>, FontSizeToken>,
    font_weights: HashMap<Box<str>, u16>,
    fonts: HashMap<Box<str>, Arc<[Box<str>]>>,
    tracking: HashMap<Box<str>, Length>,
    leading: HashMap<Box<str>, LineHeight>,
    radius: HashMap<Box<str>, Length>,
    default_radius: Option<Length>,
    containers: HashMap<Box<str>, Length>,
    aspects: HashMap<Box<str>, AspectRatio>,
}

impl Theme {
    /// The built-in theme: Tailwind's defaults, RentnerPDF's tokens and the
    /// paper values, in this override order.
    pub(crate) fn rentnerpdf_default(units: UnitContext) -> Self {
        Self::build(&BUILT_IN.0, units).0
    }

    /// Problems in the embedded files; tests require none.
    #[cfg(test)]
    pub(crate) fn built_in_issues() -> Vec<ThemeIssue> {
        let mut issues = BUILT_IN.1.clone();
        issues.extend(Self::build(&BUILT_IN.0, UnitContext::default()).1);
        issues
    }

    /// The built-in theme with an app theme on top, and the problems found
    /// in it. Bad input never fails: a problem skips only the affected part.
    pub(crate) fn from_options(options: &ThemeOptions) -> (Self, Vec<ThemeIssue>) {
        let mut issues = Vec::new();
        let units = match options.root_font_size {
            None => UnitContext::default(),
            Some(px) if ROOT_FONT_SIZE_PX.contains(&px) => UnitContext::from_root_font_size_px(px),
            Some(_) => {
                issues.push(ThemeIssue::InvalidRootFontSize);
                UnitContext::default()
            }
        };
        let source = Self::source(options, &mut issues);
        let (theme, mut build_issues) = Self::build(&source, units);
        issues.append(&mut build_issues);
        (theme, issues)
    }

    /// The built-in layers plus the app's stylesheets and variables.
    fn source(options: &ThemeOptions, issues: &mut Vec<ThemeIssue>) -> ThemeSource {
        let mut source = BUILT_IN.0.clone();
        if options.stylesheets.len() > MAX_STYLESHEETS {
            issues.push(ThemeIssue::TooManyStylesheets);
        }
        for (index, stylesheet) in options.stylesheets.iter().enumerate().take(MAX_STYLESHEETS) {
            let origin = Origin::Stylesheet(index);
            let scopes = valid_scopes(&stylesheet.scopes, origin, issues);
            let read = read_theme_css(&stylesheet.css, &scopes);
            issues.extend(read.issues.iter().map(|issue| ThemeIssue::Css {
                origin,
                issue: issue.clone(),
            }));
            source.apply_css(read, origin);
        }
        if options.variables.len() > MAX_VARIABLES {
            issues.push(ThemeIssue::TooManyVariables);
        }
        for (name, value) in options.variables.iter().take(MAX_VARIABLES) {
            if value.len() > MAX_VALUE_BYTES || name.len() > MAX_VALUE_BYTES {
                issues.push(ThemeIssue::VariableBudget {
                    name: name.chars().take(64).collect(),
                    origin: Origin::Variables,
                });
                continue;
            }
            let reset = name == "--*" || name.ends_with("-*");
            if reset && !value.trim().eq_ignore_ascii_case("initial") {
                issues.push(ThemeIssue::Css {
                    origin: Origin::Variables,
                    issue: css::CssIssue::InvalidReset { name: name.clone() },
                });
            } else if css::is_custom_property(name) {
                source.apply_variable(name, value);
            } else {
                issues.push(ThemeIssue::InvalidVariable {
                    name: name.chars().take(64).collect(),
                });
            }
        }
        source
    }

    /// The built-in theme extended by `extra` stylesheets (later ones win,
    /// default scope), with the problems found while reading and typing them.
    #[cfg(test)]
    pub(crate) fn from_sources(units: UnitContext, extra: &[&str]) -> (Self, Vec<ThemeIssue>) {
        let options = ThemeOptions {
            stylesheets: extra.iter().map(|css| ThemeStylesheet::new(*css)).collect(),
            ..ThemeOptions::default()
        };
        let mut issues = Vec::new();
        let source = Self::source(&options, &mut issues);
        let (theme, mut build_issues) = Self::build(&source, units);
        issues.append(&mut build_issues);
        (theme, issues)
    }

    fn build(source: &ThemeSource, units: UnitContext) -> (Self, Vec<ThemeIssue>) {
        let mut issues = Vec::new();
        let lookup = |name: &str| source.lookup(name).map(|entry| entry.value.as_str());
        let names = source.names();
        let mut cache = VarCache::default();
        for name in names {
            let Some(entry) = source.lookup(name) else {
                continue;
            };
            match cache.resolve(name, &entry.value, &lookup, MAX_VAR_DEPTH) {
                Ok(()) => {}
                Err(VarError::Undefined(missing)) => issues.push(ThemeIssue::UndefinedVariable {
                    name: name.to_owned(),
                    missing,
                    origin: entry.origin,
                }),
                Err(VarError::Budget) => issues.push(ThemeIssue::VariableBudget {
                    name: name.to_owned(),
                    origin: entry.origin,
                }),
                Err(VarError::TooDeep | VarError::Malformed) => {
                    issues.push(ThemeIssue::CyclicVariable {
                        name: name.to_owned(),
                        origin: entry.origin,
                    });
                }
            }
        }
        let vars = cache.into_values();
        let mut theme = Self {
            units,
            vars: HashMap::new(),
            colors: HashMap::new(),
            spacing: None,
            spacing_named: HashMap::new(),
            text: HashMap::new(),
            font_weights: HashMap::new(),
            fonts: HashMap::new(),
            tracking: HashMap::new(),
            leading: HashMap::new(),
            radius: HashMap::new(),
            default_radius: None,
            containers: HashMap::new(),
            aspects: HashMap::new(),
        };
        for name in source.theme_names() {
            let Some(value) = vars.get(name) else {
                continue;
            };
            if !theme.classify(name, value) {
                issues.push(ThemeIssue::InvalidToken {
                    name: name.to_owned(),
                    value: value.chars().take(64).collect(),
                    origin: source
                        .lookup(name)
                        .map_or(Origin::BuiltIn, |entry| entry.origin),
                });
            }
        }
        theme.vars = vars;
        theme.attach_text_properties();
        (theme, issues)
    }

    fn length(value: &str, units: &UnitContext) -> Option<Length> {
        match eval_quantity(value, units) {
            Some(Quantity::Length(length)) => Some(length),
            Some(Quantity::Number(0.0)) => Some(Length::ZERO),
            _ => None,
        }
    }

    /// Types one theme variable. Returns `false` for a bad value in a known namespace.
    fn classify(&mut self, name: &str, value: &str) -> bool {
        let Some(key) = name.strip_prefix("--") else {
            return true;
        };
        if let Some(color) = key.strip_prefix("color-") {
            let parsed = match built_in_color(color) {
                Some(built_in) if value == built_in.value => {
                    *built_in.parsed.get_or_init(|| parse_color(value).ok())
                }
                _ => parse_color(value).ok(),
            };
            return insert_token(&mut self.colors, color, parsed);
        }
        if key == "spacing" {
            self.spacing = Self::length(value, &self.units);
            return self.spacing.is_some();
        }
        if key == "radius" {
            self.default_radius = Self::length(value, &self.units);
            return self.default_radius.is_some();
        }
        // Paired properties such as `--text-sm--line-height` are attached later;
        // `--text-shadow-*` is a separate Tailwind namespace.
        if key.contains("--") || key.starts_with("text-shadow-") {
            return true;
        }
        let units = self.units;
        let insert_length = |map: &mut HashMap<Box<str>, Length>, token: &str| {
            insert_token(map, token, Self::length(value, &units))
        };
        if let Some(token) = key.strip_prefix("spacing-") {
            return insert_length(&mut self.spacing_named, token);
        }
        if let Some(token) = key.strip_prefix("tracking-") {
            return insert_length(&mut self.tracking, token);
        }
        if let Some(token) = key.strip_prefix("radius-") {
            return insert_length(&mut self.radius, token);
        }
        if let Some(token) = key.strip_prefix("container-") {
            return insert_length(&mut self.containers, token);
        }
        if let Some(token) = key.strip_prefix("aspect-") {
            let ratio = parse_aspect_ratio(value, &units);
            return insert_token(&mut self.aspects, token, ratio);
        }
        if let Some(token) = key.strip_prefix("text-") {
            // CSS rejects a negative font size, as for `--leading-*`.
            let size = Self::length(value, &units)
                .filter(|size| !size.is_negative())
                .map(|size| FontSizeToken {
                    size,
                    line_height: None,
                    letter_spacing: None,
                    font_weight: None,
                });
            return insert_token(&mut self.text, token, size);
        }
        if let Some(token) = key.strip_prefix("font-weight-") {
            return insert_token(&mut self.font_weights, token, parse_font_weight(value));
        }
        if let Some(token) = key.strip_prefix("font-") {
            self.fonts.insert(token.into(), parse_font_family(value));
            return true;
        }
        if let Some(token) = key.strip_prefix("leading-") {
            let line_height = parse_line_height(value, &self.units);
            return insert_token(&mut self.leading, token, line_height);
        }
        true
    }

    fn attach_text_properties(&mut self) {
        let units = self.units;
        for (key, token) in &mut self.text {
            let property = |suffix: &str| self.vars.get(format!("--text-{key}--{suffix}").as_str());
            token.line_height =
                property("line-height").and_then(|value| parse_line_height(value, &units));
            // Like `--tracking-*`: a unitless zero is a length.
            token.letter_spacing =
                property("letter-spacing").and_then(|value| Self::length(value, &units));
            token.font_weight = property("font-weight").and_then(|value| parse_font_weight(value));
        }
    }

    pub(crate) fn units(&self) -> &UnitContext {
        &self.units
    }

    /// Resolved value of any custom property (theme variable or token).
    pub(crate) fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(AsRef::as_ref)
    }

    /// Resolves `var()` references in an arbitrary value against this theme.
    pub(crate) fn substitute<'a>(&self, text: &'a str) -> Option<Cow<'a, str>> {
        let lookup = |name: &str| self.vars.get(name).map(AsRef::as_ref);
        substitute_vars(text, &lookup, MAX_VAR_DEPTH, None).ok()
    }

    pub(crate) fn color(&self, key: &str) -> Option<Color> {
        self.colors.get(key).copied()
    }

    pub(crate) fn color_keys(&self) -> impl Iterator<Item = &str> {
        self.colors.keys().map(AsRef::as_ref)
    }

    pub(crate) fn spacing(&self) -> Option<Length> {
        self.spacing
    }

    pub(crate) fn spacing_named(&self, key: &str) -> Option<Length> {
        self.spacing_named.get(key).copied()
    }

    pub(crate) fn text(&self, key: &str) -> Option<&FontSizeToken> {
        self.text.get(key)
    }

    pub(crate) fn text_keys(&self) -> impl Iterator<Item = &str> {
        self.text.keys().map(AsRef::as_ref)
    }

    pub(crate) fn font_weight(&self, key: &str) -> Option<u16> {
        self.font_weights.get(key).copied()
    }

    pub(crate) fn font_family(&self, key: &str) -> Option<&Arc<[Box<str>]>> {
        self.fonts.get(key)
    }

    pub(crate) fn font_keys(&self) -> impl Iterator<Item = &str> {
        self.font_weights
            .keys()
            .chain(self.fonts.keys())
            .map(AsRef::as_ref)
    }

    pub(crate) fn tracking(&self, key: &str) -> Option<Length> {
        self.tracking.get(key).copied()
    }

    pub(crate) fn leading(&self, key: &str) -> Option<LineHeight> {
        self.leading.get(key).copied()
    }

    pub(crate) fn radius(&self, key: &str) -> Option<Length> {
        self.radius.get(key).copied()
    }

    pub(crate) fn default_radius(&self) -> Option<Length> {
        self.default_radius
    }

    pub(crate) fn radius_keys(&self) -> impl Iterator<Item = &str> {
        self.radius.keys().map(AsRef::as_ref)
    }

    /// The names of the theme's shadows on one side of a box.
    pub(crate) fn shadow_keys(&self, side: ShadowSide) -> impl Iterator<Item = &str> {
        let prefix = match side {
            ShadowSide::Outer => "--shadow-",
            ShadowSide::Inset => "--inset-shadow-",
        };
        self.vars
            .keys()
            .filter_map(move |name| name.strip_prefix(prefix))
    }

    pub(crate) fn container(&self, key: &str) -> Option<Length> {
        self.containers.get(key).copied()
    }

    pub(crate) fn aspect(&self, key: &str) -> Option<AspectRatio> {
        self.aspects.get(key).copied()
    }

    /// Number of typed color tokens.
    #[cfg(test)]
    pub(crate) fn color_count(&self) -> usize {
        self.colors.len()
    }
}

/// Stores a typed theme token; `false` when its value did not parse.
fn insert_token<T>(map: &mut HashMap<Box<str>, T>, token: &str, value: Option<T>) -> bool {
    match value {
        Some(value) => {
            map.insert(token.into(), value);
            true
        }
        None => false,
    }
}

pub(crate) fn parse_font_weight(value: &str) -> Option<u16> {
    let weight: f32 = value.trim().parse().ok()?;
    (1.0..=1000.0)
        .contains(&weight)
        .then_some(weight.round() as u16)
}

pub(crate) fn parse_line_height(value: &str, units: &UnitContext) -> Option<LineHeight> {
    if value.trim().eq_ignore_ascii_case("normal") {
        return Some(LineHeight::Normal);
    }
    match eval_quantity(value, units)? {
        Quantity::Number(multiplier) if is_line_height_multiplier(multiplier) => {
            Some(LineHeight::Multiplier(multiplier))
        }
        // CSS rejects a negative line height. A `calc()` that only resolves
        // below zero at some font sizes stays, and the cascade clamps it.
        Quantity::Length(length) if length.is_finite() && !length.is_negative() => {
            Some(LineHeight::Length(length))
        }
        _ => None,
    }
}

/// A CSS `aspect-ratio`: `auto`, a ratio such as `16 / 9` or `1.5`, or both
/// in either order. Numbers can be `calc()`.
pub(crate) fn parse_aspect_ratio(value: &str, units: &UnitContext) -> Option<AspectRatio> {
    let value = value.trim();
    let is_auto = |word: &str| word.eq_ignore_ascii_case("auto");
    if is_auto(value) {
        return Some(AspectRatio::Auto);
    }
    let leading = value.split_once(char::is_whitespace);
    let trailing = value.rsplit_once(char::is_whitespace);
    let (ratio, or_auto) = match (leading, trailing) {
        (Some((word, rest)), _) if is_auto(word) => (rest, true),
        (_, Some((rest, word))) if is_auto(word) => (rest, true),
        _ => (value, false),
    };
    let mut sides = split_top_level(ratio, '/').into_iter().map(|side| {
        match eval_quantity(side.trim(), units)? {
            Quantity::Number(number) if number >= 0.0 => Some(number),
            _ => None,
        }
    });
    let width = sides.next()??;
    let height = sides.next().unwrap_or(Some(1.0))?;
    if sides.next().is_some() {
        return None;
    }
    let ratio = width / height;
    Some(if ratio <= 0.0 || !ratio.is_finite() {
        // CSS treats a ratio with a zero side as `auto`.
        AspectRatio::Auto
    } else if or_auto {
        AspectRatio::AutoOr(ratio)
    } else {
        AspectRatio::Ratio(ratio)
    })
}

/// Whether `multiplier` is a unitless `line-height`: not negative, and
/// finite in points at every font size text accepts, so an inherited
/// multiplier never overflows below a larger font.
pub(crate) fn is_line_height_multiplier(multiplier: f32) -> bool {
    multiplier >= 0.0 && (multiplier * MAX_FONT_SIZE).is_finite()
}

pub(crate) fn parse_font_family(value: &str) -> Arc<[Box<str>]> {
    font_families(split_top_level_with(value, ',', CssValueSyntax::Tailwind))
        .map(Box::from)
        .collect()
}

/// The usable scope selectors of a stylesheet; the others become issues.
fn valid_scopes<'a>(
    scopes: &'a [String],
    origin: Origin,
    issues: &mut Vec<ThemeIssue>,
) -> Vec<&'a str> {
    let mut valid = Vec::new();
    for scope in scopes {
        let trimmed = scope.trim();
        let usable = !trimmed.is_empty()
            && trimmed.len() <= MAX_SCOPE_BYTES
            && !trimmed.contains(['{', '}', ';', ',', '\0']);
        if usable && valid.len() < MAX_SCOPES {
            valid.push(trimmed);
        } else {
            issues.push(ThemeIssue::InvalidScope {
                origin,
                scope: scope.chars().take(64).collect(),
            });
        }
    }
    valid
}
