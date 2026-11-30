//! Theme tokens, typed for utility lookups. The built-in default is Tailwind
//! v4's `theme.css` (embedded unchanged), RentnerPDF's additive tokens and
//! engine-only paper values for the shared `--rentner-*` tokens (D-22).
//! `themeFromCss()` and JS overrides build on the same reader in Phase 3.

pub(crate) mod css;

use std::collections::HashMap;
use std::sync::Arc;

use super::color::{Color, parse_color};
use super::decl::LineHeight;
use super::units::{Length, UnitContext};
use super::values::{Quantity, VarError, eval_quantity, split_top_level, substitute_vars};
use css::read_theme_css;

/// Tailwind CSS v4.3.5 `theme.css` (MIT, see `assets/theme/TAILWIND-LICENSE`).
const TAILWIND_THEME_CSS: &str = include_str!("../../assets/theme/tailwind-theme.css");
/// RentnerPDF's additive `@theme` tokens (`bg-paper`, `text-ink`, `p-page`).
const RENTNERPDF_TOKENS_CSS: &str = include_str!("../../assets/theme/rentnerpdf-tokens.css");
/// Engine-only paper values for the sibling packages' `--rentner-*` tokens.
const PAPER_TOKENS_CSS: &str = include_str!("../../assets/theme/paper-tokens.css");

/// Depth of `var()` reference chains.
pub(crate) const MAX_VAR_DEPTH: usize = 32;

/// A `--text-*` token with its paired properties.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FontSizeToken {
    pub(crate) size: Length,
    pub(crate) line_height: Option<LineHeight>,
    pub(crate) letter_spacing: Option<Length>,
    pub(crate) font_weight: Option<u16>,
}

/// A problem found while building a theme; the embedded files have none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ThemeIssue {
    Css(css::CssIssue),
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
}

impl Theme {
    /// The built-in theme: Tailwind's defaults, RentnerPDF's tokens and the
    /// paper values, in this override order.
    pub(crate) fn rentnerpdf_default(units: UnitContext) -> Self {
        Self::from_sources(units, &[]).0
    }

    /// The built-in theme extended by `extra` stylesheets (later ones win),
    /// with the problems found while reading and typing them.
    pub(crate) fn from_sources(units: UnitContext, extra: &[&str]) -> (Self, Vec<ThemeIssue>) {
        let mut issues = Vec::new();
        let mut theme_vars: Vec<(String, String)> = Vec::new();
        let mut tokens: Vec<(String, String)> = Vec::new();
        let built_in = [TAILWIND_THEME_CSS, RENTNERPDF_TOKENS_CSS, PAPER_TOKENS_CSS];
        for css in built_in.iter().chain(extra) {
            let read = read_theme_css(css);
            theme_vars.extend(read.theme);
            tokens.extend(read.tokens);
            issues.extend(read.issues.into_iter().map(ThemeIssue::Css));
        }
        let (theme, mut build_issues) = Self::build(&theme_vars, &tokens, units);
        issues.append(&mut build_issues);
        (theme, issues)
    }

    fn build(
        theme_vars: &[(String, String)],
        tokens: &[(String, String)],
        units: UnitContext,
    ) -> (Self, Vec<ThemeIssue>) {
        let mut issues = Vec::new();
        // Later declarations win; unlayered `:root` tokens beat `@theme`
        // variables of the same name, as in the browser.
        let mut raw: HashMap<&str, &str> = HashMap::new();
        for (name, value) in theme_vars.iter().chain(tokens) {
            raw.insert(name.as_str(), value.as_str());
        }
        let lookup = |name: &str| raw.get(name).copied();
        let mut vars = HashMap::with_capacity(raw.len());
        for (name, value) in &raw {
            match substitute_vars(value, &lookup, MAX_VAR_DEPTH) {
                Ok(resolved) => {
                    vars.insert(Box::from(*name), resolved.into_boxed_str());
                }
                Err(VarError::Undefined(missing)) => issues.push(ThemeIssue::UndefinedVariable {
                    name: (*name).to_owned(),
                    missing,
                }),
                Err(VarError::TooDeep | VarError::Malformed) => {
                    issues.push(ThemeIssue::CyclicVariable {
                        name: (*name).to_owned(),
                    });
                }
            }
        }
        let mut theme = Self {
            units,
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
        let mut names: Vec<&str> = theme_vars.iter().map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        for name in names {
            let Some(value) = theme.vars.get(name).cloned() else {
                continue;
            };
            if !theme.classify(name, &value) {
                issues.push(ThemeIssue::InvalidToken {
                    name: name.to_owned(),
                    value: value.into_string(),
                });
            }
        }
        theme.attach_text_properties();
        (theme, issues)
    }

    fn length(&self, value: &str) -> Option<Length> {
        match eval_quantity(value, &self.units) {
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
            return match parse_color(value) {
                Ok(parsed) => {
                    self.colors.insert(color.into(), parsed);
                    true
                }
                Err(_) => false,
            };
        }
        if key == "spacing" {
            self.spacing = self.length(value);
            return self.spacing.is_some();
        }
        if key == "radius" {
            self.default_radius = self.length(value);
            return self.default_radius.is_some();
        }
        // Paired properties such as `--text-sm--line-height` are attached later;
        // `--text-shadow-*` is a separate Tailwind namespace.
        if key.contains("--") || key.starts_with("text-shadow-") {
            return true;
        }
        let length = self.length(value);
        let insert_length = |map: &mut HashMap<Box<str>, Length>, token: &str| match length {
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
            return match length {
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
            return match parse_line_height(value, &self.units) {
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
        let units = self.units;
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

    pub(crate) fn units(&self) -> &UnitContext {
        &self.units
    }

    /// Resolved value of any custom property (theme variable or token).
    pub(crate) fn var(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(AsRef::as_ref)
    }

    /// Resolves `var()` references in an arbitrary value against this theme.
    pub(crate) fn substitute(&self, text: &str) -> Option<String> {
        let lookup = |name: &str| self.vars.get(name).map(AsRef::as_ref);
        substitute_vars(text, &lookup, MAX_VAR_DEPTH).ok()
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

    pub(crate) fn container(&self, key: &str) -> Option<Length> {
        self.containers.get(key).copied()
    }

    /// Number of typed color tokens.
    #[cfg(test)]
    pub(crate) fn color_count(&self) -> usize {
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
