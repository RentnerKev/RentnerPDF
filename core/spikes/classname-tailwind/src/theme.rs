//! Theme tokens: the Tailwind v4 default theme, extended by app CSS
//! (`themeFromCss()`) and explicit overrides, typed for utility lookups.

use std::collections::HashMap;
use std::sync::Arc;

use crate::color::{Color, GamutMapping, parse_color};
use crate::limits::Limits;
use crate::style::LineHeight;
use crate::theme_css::{CssWarning, ThemeCss, ThemeCssOptions, ThemeOp, read_theme_css};
use crate::units::{Length, UnitContext};
use crate::values::{Quantity, VarError, eval_quantity, split_top_level, substitute_vars};

/// Tailwind CSS v4.3.5 `theme.css` (MIT), embedded unchanged.
const TAILWIND_THEME_CSS: &str = include_str!("../assets/tailwind-theme.css");
/// Prototype of `@rentnerkev/pdf/tailwind.css`: the same file serves editors
/// (IntelliSense), tailwind-merge users and the engine's built-in defaults.
const RENTNERPDF_TAILWIND_CSS: &str =
    include_str!("../../../../web/spikes/classname-tailwind/tailwind.css");
/// Engine-only paper defaults for the sibling packages' `--rentner-*` tokens.
const PAPER_TOKENS_CSS: &str = include_str!("../assets/paper-tokens.css");

/// A `--text-*` token with its paired properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontSizeToken {
    pub size: Length,
    pub line_height: Option<LineHeight>,
    pub letter_spacing: Option<Length>,
    pub font_weight: Option<u16>,
}

/// Diagnostics while building a theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeWarning {
    Css(CssWarning),
    /// A variable references an undefined variable without fallback.
    UndefinedVariable {
        name: String,
        missing: String,
    },
    /// A reference chain is cyclic or too deep.
    CyclicVariable {
        name: String,
    },
    /// A token in a known namespace has a value of the wrong type.
    InvalidToken {
        name: String,
        value: String,
    },
}

/// Raw variables before typing: theme variables and plain custom-property tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeSource {
    theme: HashMap<String, String>,
    tokens: HashMap<String, String>,
}

impl ThemeSource {
    fn apply(&mut self, css: &ThemeCss) {
        for op in &css.theme_ops {
            match op {
                ThemeOp::Set { name, value } => {
                    self.theme.insert(name.clone(), value.clone());
                }
                ThemeOp::Remove { name } => {
                    self.theme.remove(name);
                }
                ThemeOp::ResetNamespace { prefix } => {
                    self.theme
                        .retain(|existing, _| !existing.starts_with(prefix.as_str()));
                }
            }
        }
        // Scope tokens follow `:root` tokens in `css.tokens`, so they win.
        for (name, value) in &css.tokens {
            self.tokens.insert(name.clone(), value.clone());
        }
    }
}

/// Options that affect how theme values are typed.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ThemeOptions {
    pub units: UnitContext,
    pub gamut: GamutMapping,
    pub limits: Limits,
}

/// Typed theme tokens.
#[derive(Debug, Clone)]
pub struct Theme {
    source: ThemeSource,
    options: ThemeOptions,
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
}

/// Result of [`Theme::extend_with_css`].
#[derive(Debug, Clone)]
pub struct ThemeFromCss {
    pub theme: Theme,
    pub warnings: Vec<ThemeWarning>,
    pub imports: Vec<String>,
}

impl Theme {
    /// Tailwind v4 default theme only.
    #[must_use]
    pub fn tailwind_default(options: ThemeOptions) -> Self {
        let mut source = ThemeSource::default();
        let css_options = ThemeCssOptions {
            limits: options.limits,
            ..ThemeCssOptions::default()
        };
        source.apply(&read_theme_css(TAILWIND_THEME_CSS, &css_options));
        Self::build(source, options).0
    }

    /// RentnerPDF defaults: Tailwind's theme, `@rentnerkev/pdf/tailwind.css`
    /// and paper values for `--rentner-*` tokens.
    #[must_use]
    pub fn rentnerpdf_default(options: ThemeOptions) -> Self {
        let mut source = ThemeSource::default();
        let css_options = ThemeCssOptions {
            limits: options.limits,
            ..ThemeCssOptions::default()
        };
        for css in [
            TAILWIND_THEME_CSS,
            RENTNERPDF_TAILWIND_CSS,
            PAPER_TOKENS_CSS,
        ] {
            source.apply(&read_theme_css(css, &css_options));
        }
        Self::build(source, options).0
    }

    /// `themeFromCss()`: applies app CSS on top of this theme.
    #[must_use]
    pub fn extend_with_css(&self, css: &str, css_options: &ThemeCssOptions) -> ThemeFromCss {
        let read = read_theme_css(css, css_options);
        let mut source = self.source.clone();
        source.apply(&read);
        let (theme, mut warnings) = Self::build(source, self.options);
        let mut all: Vec<ThemeWarning> = read.warnings.into_iter().map(ThemeWarning::Css).collect();
        all.append(&mut warnings);
        ThemeFromCss {
            theme,
            warnings: all,
            imports: read.imports,
        }
    }

    /// Explicit JS-side overrides (`createEngine({ theme })`), as `--name` → CSS value.
    #[must_use]
    pub fn with_overrides(&self, overrides: &[(&str, &str)]) -> (Self, Vec<ThemeWarning>) {
        let mut source = self.source.clone();
        for (name, value) in overrides {
            let entries = if name.starts_with("--rentner-") {
                &mut source.tokens
            } else {
                &mut source.theme
            };
            entries.insert((*name).to_owned(), (*value).to_owned());
        }
        Self::build(source, self.options)
    }

    fn build(source: ThemeSource, options: ThemeOptions) -> (Self, Vec<ThemeWarning>) {
        let mut warnings = Vec::new();
        // Unlayered `:root` tokens beat Tailwind's `@layer theme` variables in the browser.
        let mut raw: HashMap<&str, &str> = HashMap::new();
        for (name, value) in source.theme.iter().chain(&source.tokens) {
            raw.insert(name.as_str(), value.as_str());
        }
        let lookup = |name: &str| raw.get(name).copied();
        let mut vars = HashMap::with_capacity(raw.len());
        for name in raw.keys() {
            let Some(value) = raw.get(name) else {
                continue;
            };
            match substitute_vars(value, &lookup, options.limits.max_var_depth) {
                Ok(resolved) => {
                    vars.insert(Box::from(*name), resolved.into_boxed_str());
                }
                Err(VarError::Undefined(missing)) => {
                    warnings.push(ThemeWarning::UndefinedVariable {
                        name: (*name).to_owned(),
                        missing,
                    })
                }
                Err(VarError::TooDeep | VarError::Malformed) => {
                    warnings.push(ThemeWarning::CyclicVariable {
                        name: (*name).to_owned(),
                    });
                }
            }
        }
        let mut theme = Self {
            source: ThemeSource::default(),
            options,
            vars,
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
        };
        let theme_names: Vec<&str> = source.theme.keys().map(String::as_str).collect();
        for name in theme_names {
            let Some(value) = theme.vars.get(name).cloned() else {
                continue;
            };
            if !theme.classify(name, &value) {
                warnings.push(ThemeWarning::InvalidToken {
                    name: name.to_owned(),
                    value: value.into_string(),
                });
            }
        }
        theme.attach_text_properties();
        theme.source = source;
        (theme, warnings)
    }

    /// Types one theme variable. Returns `false` for a bad value in a known namespace.
    fn classify(&mut self, name: &str, value: &str) -> bool {
        let units = self.options.units;
        let length = |value: &str| match eval_quantity(value, &units) {
            Some(Quantity::Length(length)) => Some(length),
            Some(Quantity::Number(0.0)) => Some(Length::ZERO),
            _ => None,
        };
        let Some(key) = name.strip_prefix("--") else {
            return true;
        };
        if let Some(color) = key.strip_prefix("color-") {
            return match parse_color(value, self.options.gamut) {
                Ok(parsed) => {
                    self.colors.insert(color.into(), parsed);
                    true
                }
                Err(_) => false,
            };
        }
        if key == "spacing" {
            self.spacing = length(value);
            return self.spacing.is_some();
        }
        if key == "radius" {
            self.default_radius = length(value);
            return self.default_radius.is_some();
        }
        // Paired properties such as `--text-sm--line-height` are attached later;
        // `--text-shadow-*` is a separate Tailwind namespace.
        if key.contains("--") || key.starts_with("text-shadow-") {
            return true;
        }
        let insert_length = |map: &mut HashMap<Box<str>, Length>, token: &str| match length(value) {
            Some(parsed) => {
                map.insert(token.into(), parsed);
                true
            }
            None => false,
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
        if let Some(token) = key.strip_prefix("text-") {
            return match length(value) {
                Some(size) => {
                    self.text.insert(
                        token.into(),
                        FontSizeToken {
                            size,
                            line_height: None,
                            letter_spacing: None,
                            font_weight: None,
                        },
                    );
                    true
                }
                None => false,
            };
        }
        if let Some(token) = key.strip_prefix("font-weight-") {
            return match parse_font_weight(value) {
                Some(weight) => {
                    self.font_weights.insert(token.into(), weight);
                    true
                }
                None => false,
            };
        }
        if let Some(token) = key.strip_prefix("font-") {
            self.fonts.insert(token.into(), parse_font_family(value));
            return true;
        }
        if let Some(token) = key.strip_prefix("leading-") {
            return match parse_line_height(value, &units) {
                Some(line_height) => {
                    self.leading.insert(token.into(), line_height);
                    true
                }
                None => false,
            };
        }
        true
    }

    fn attach_text_properties(&mut self) {
        let units = self.options.units;
        for (key, token) in &mut self.text {
            let property = |suffix: &str| self.vars.get(format!("--text-{key}--{suffix}").as_str());
            token.line_height =
                property("line-height").and_then(|value| parse_line_height(value, &units));
            token.letter_spacing =
                property("letter-spacing").and_then(|value| match eval_quantity(value, &units) {
                    Some(Quantity::Length(length)) => Some(length),
                    _ => None,
                });
            token.font_weight = property("font-weight").and_then(|value| parse_font_weight(value));
        }
    }

    #[must_use]
    pub fn options(&self) -> &ThemeOptions {
        &self.options
    }

    #[must_use]
    pub fn units(&self) -> &UnitContext {
        &self.options.units
    }

    #[must_use]
    pub fn gamut(&self) -> GamutMapping {
        self.options.gamut
    }

    /// Resolved value of any custom property (theme variable or token).
    #[must_use]
    pub fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(AsRef::as_ref)
    }

    /// Resolves `var()` references in an arbitrary value against this theme.
    pub(crate) fn substitute(&self, text: &str) -> Option<String> {
        let lookup = |name: &str| self.vars.get(name).map(AsRef::as_ref);
        substitute_vars(text, &lookup, self.options.limits.max_var_depth).ok()
    }

    #[must_use]
    pub fn color(&self, key: &str) -> Option<Color> {
        self.colors.get(key).copied()
    }

    pub fn color_keys(&self) -> impl Iterator<Item = &str> {
        self.colors.keys().map(AsRef::as_ref)
    }

    #[must_use]
    pub fn spacing(&self) -> Option<Length> {
        self.spacing
    }

    #[must_use]
    pub fn spacing_named(&self, key: &str) -> Option<Length> {
        self.spacing_named.get(key).copied()
    }

    #[must_use]
    pub fn text(&self, key: &str) -> Option<&FontSizeToken> {
        self.text.get(key)
    }

    pub fn text_keys(&self) -> impl Iterator<Item = &str> {
        self.text.keys().map(AsRef::as_ref)
    }

    #[must_use]
    pub fn font_weight(&self, key: &str) -> Option<u16> {
        self.font_weights.get(key).copied()
    }

    #[must_use]
    pub fn font_family(&self, key: &str) -> Option<&Arc<[Box<str>]>> {
        self.fonts.get(key)
    }

    pub fn font_keys(&self) -> impl Iterator<Item = &str> {
        self.font_weights
            .keys()
            .chain(self.fonts.keys())
            .map(AsRef::as_ref)
    }

    #[must_use]
    pub fn tracking(&self, key: &str) -> Option<Length> {
        self.tracking.get(key).copied()
    }

    #[must_use]
    pub fn leading(&self, key: &str) -> Option<LineHeight> {
        self.leading.get(key).copied()
    }

    #[must_use]
    pub fn radius(&self, key: &str) -> Option<Length> {
        self.radius.get(key).copied()
    }

    #[must_use]
    pub fn default_radius(&self) -> Option<Length> {
        self.default_radius
    }

    pub fn radius_keys(&self) -> impl Iterator<Item = &str> {
        self.radius.keys().map(AsRef::as_ref)
    }

    #[must_use]
    pub fn container(&self, key: &str) -> Option<Length> {
        self.containers.get(key).copied()
    }

    /// Number of typed color tokens (for reports).
    #[must_use]
    pub fn color_count(&self) -> usize {
        self.colors.len()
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
        Quantity::Number(multiplier) if multiplier.is_finite() && multiplier >= 0.0 => {
            Some(LineHeight::Multiplier(multiplier))
        }
        Quantity::Length(length) if length.is_finite() => Some(LineHeight::Length(length)),
        _ => None,
    }
}

pub(crate) fn parse_font_family(value: &str) -> Arc<[Box<str>]> {
    split_top_level(value, ',')
        .into_iter()
        .map(|family| family.trim().trim_matches(['"', '\'']).trim())
        .filter(|family| !family.is_empty())
        .map(Box::from)
        .collect()
}
