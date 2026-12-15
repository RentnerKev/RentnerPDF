//! Presentation properties: the cascade of presentation attributes,
//! `<style>` rules and `style` attributes, and inheritance.
//!
//! The cascade order is the one of SVG 2 and CSS: presentation attributes,
//! then sheet rules by specificity and source order, then the `style`
//! attribute, then `!important` sheet rules and `!important` style
//! declarations. Invalid values are ignored, so an earlier valid value
//! stays; `inherit` takes the parent's value. Property names in sheets and
//! `style` attributes and keyword values ignore ASCII case, as in CSS;
//! attribute names are XML and keep it.

use std::borrow::Cow;
use std::sync::{Arc, LazyLock};

use super::color::{Color, parse_color};
use super::css::Declaration;
use super::number::{Length, Unit, absolute_factor, parse_fraction, parse_length, parse_lengths};
use super::transform::{TransformError, TransformList, parse_origin, parse_transform_list};
use crate::display::{FillRule, LineCap, LineJoin};
use crate::style::font_families;
use crate::text::{FontStyle, TextDirection};

/// The font size without any declaration, in user units: the default of
/// usvg, which drew SVGs before Phase 7, so text keeps its size.
pub(super) const DEFAULT_FONT_SIZE: f64 = 12.0;

/// What a `fill` or `stroke` paints with.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum PaintSpec {
    None,
    Color(Color),
    /// A paint server URL with an optional fallback color.
    Url(Arc<str>, Option<Color>),
    /// `context-fill`, `context-stroke` (markers only; not supported).
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextAnchor {
    Start,
    Middle,
    End,
}

/// The computed properties of one element instance.
#[derive(Debug, Clone)]
pub(super) struct Style {
    // Inherited.
    pub(super) fill: PaintSpec,
    pub(super) fill_opacity: f64,
    pub(super) fill_rule: FillRule,
    pub(super) stroke: PaintSpec,
    pub(super) stroke_width: Length,
    pub(super) stroke_opacity: f64,
    pub(super) line_cap: LineCap,
    pub(super) line_join: LineJoin,
    pub(super) miter_limit: f64,
    /// `None` for `none`.
    pub(super) dash_array: Option<Arc<[Length]>>,
    pub(super) dash_offset: Length,
    pub(super) color: Color,
    pub(super) visible: bool,
    pub(super) clip_rule: FillRule,
    pub(super) font_family: Arc<[String]>,
    /// In user units.
    pub(super) font_size: f64,
    pub(super) font_weight: u16,
    pub(super) font_style: FontStyle,
    pub(super) text_anchor: TextAnchor,
    /// The base direction of the text in a `<text>` element.
    pub(super) direction: TextDirection,
    pub(super) vertical_text: bool,
    /// In user units.
    pub(super) letter_spacing: f64,
    pub(super) markers: bool,
    pub(super) preserve_space: bool,
    // Not inherited.
    pub(super) opacity: f64,
    pub(super) displayed: bool,
    /// The element's own `letter-spacing` until the cascade has set its
    /// font size, which `em` and `ex` refer to.
    pub(super) declared_letter_spacing: Option<Length>,
    pub(super) clip_path: Option<Arc<str>>,
    pub(super) mask: bool,
    pub(super) filter: bool,
    pub(super) stop_color: Color,
    pub(super) stop_opacity: f64,
    pub(super) overflow_visible: bool,
    /// `transform`: the attribute is its presentation attribute, so sheet
    /// rules and the `style` attribute replace it.
    pub(super) transform: TransformList,
    /// `transform-origin`: `0 0` for SVG elements, in the nearest viewport
    /// (`transform-box: view-box`).
    pub(super) transform_origin: (Length, Length),
    /// Properties that change drawing but are not supported, by name.
    pub(super) unsupported: Vec<&'static str>,
}

static EMPTY_FONT_FAMILY: LazyLock<Arc<[String]>> = LazyLock::new(|| Arc::from(Vec::new()));

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: PaintSpec::Color(Color::BLACK),
            fill_opacity: 1.0,
            fill_rule: FillRule::NonZero,
            stroke: PaintSpec::None,
            stroke_width: Length::user(1.0),
            stroke_opacity: 1.0,
            line_cap: LineCap::Butt,
            line_join: LineJoin::Miter,
            miter_limit: 4.0,
            dash_array: None,
            dash_offset: Length::ZERO,
            color: Color::BLACK,
            visible: true,
            clip_rule: FillRule::NonZero,
            font_family: Arc::clone(&EMPTY_FONT_FAMILY),
            font_size: DEFAULT_FONT_SIZE,
            font_weight: 400,
            font_style: FontStyle::Normal,
            text_anchor: TextAnchor::Start,
            direction: TextDirection::Ltr,
            vertical_text: false,
            letter_spacing: 0.0,
            markers: false,
            preserve_space: false,
            opacity: 1.0,
            displayed: true,
            declared_letter_spacing: None,
            clip_path: None,
            mask: false,
            filter: false,
            stop_color: Color::BLACK,
            stop_opacity: 1.0,
            overflow_visible: false,
            transform: TransformList::default(),
            transform_origin: (Length::ZERO, Length::ZERO),
            unsupported: Vec::new(),
        }
    }
}

impl Style {
    /// The style a child starts from: inherited properties of `self`, the
    /// others at their initial values.
    pub(super) fn child(&self) -> Self {
        Self {
            fill: self.fill.clone(),
            fill_opacity: self.fill_opacity,
            fill_rule: self.fill_rule,
            stroke: self.stroke.clone(),
            stroke_width: self.stroke_width,
            stroke_opacity: self.stroke_opacity,
            line_cap: self.line_cap,
            line_join: self.line_join,
            miter_limit: self.miter_limit,
            dash_array: self.dash_array.clone(),
            dash_offset: self.dash_offset,
            color: self.color,
            visible: self.visible,
            clip_rule: self.clip_rule,
            font_family: Arc::clone(&self.font_family),
            font_size: self.font_size,
            font_weight: self.font_weight,
            font_style: self.font_style,
            text_anchor: self.text_anchor,
            direction: self.direction,
            vertical_text: self.vertical_text,
            letter_spacing: self.letter_spacing,
            markers: self.markers,
            preserve_space: self.preserve_space,
            opacity: 1.0,
            displayed: true,
            declared_letter_spacing: None,
            clip_path: None,
            mask: false,
            filter: false,
            stop_color: Color::BLACK,
            stop_opacity: 1.0,
            overflow_visible: false,
            transform: TransformList::default(),
            transform_origin: (Length::ZERO, Length::ZERO),
            unsupported: Vec::new(),
        }
    }

    pub(super) fn apply(&mut self, parent: &Self, name: &str, value: &str) {
        // CSS names and keywords ignore ASCII case; URLs and font families
        // keep theirs.
        let name = ascii_lowercase(name);
        let keyword = ascii_lowercase(value);
        let keyword = keyword.as_ref();
        if keyword == "inherit" {
            self.inherit(parent, &name);
            return;
        }
        match name.as_ref() {
            "fill" => set(&mut self.fill, parse_paint(value)),
            "fill-opacity" => set(&mut self.fill_opacity, parse_opacity(value)),
            "fill-rule" => set(&mut self.fill_rule, parse_rule(keyword)),
            "stroke" => set(&mut self.stroke, parse_paint(value)),
            "stroke-width" => set(
                &mut self.stroke_width,
                parse_length(value).filter(|length| length.value >= 0.0),
            ),
            "stroke-opacity" => set(&mut self.stroke_opacity, parse_opacity(value)),
            "stroke-linecap" => set(
                &mut self.line_cap,
                match keyword {
                    "butt" => Some(LineCap::Butt),
                    "round" => Some(LineCap::Round),
                    "square" => Some(LineCap::Square),
                    _ => None,
                },
            ),
            "stroke-linejoin" => set(
                &mut self.line_join,
                match keyword {
                    "miter" | "miter-clip" | "arcs" => Some(LineJoin::Miter),
                    "round" => Some(LineJoin::Round),
                    "bevel" => Some(LineJoin::Bevel),
                    _ => None,
                },
            ),
            "stroke-miterlimit" => set(
                &mut self.miter_limit,
                super::number::parse_number(value).filter(|limit| *limit >= 1.0),
            ),
            "stroke-dasharray" => {
                if keyword == "none" {
                    self.dash_array = None;
                } else if let Some(lengths) = parse_lengths(value)
                    && lengths.iter().all(|length| length.value >= 0.0)
                {
                    self.dash_array = Some(Arc::from(lengths));
                }
            }
            "stroke-dashoffset" => set(&mut self.dash_offset, parse_length(value)),
            "color" => {
                if let Some(color) = parse_color(value) {
                    // `color: currentColor` keeps the inherited color.
                    if color != Color::Current {
                        self.color = color;
                    }
                }
            }
            "visibility" => set(
                &mut self.visible,
                match keyword {
                    "visible" => Some(true),
                    "hidden" | "collapse" => Some(false),
                    _ => None,
                },
            ),
            "clip-rule" => set(&mut self.clip_rule, parse_rule(keyword)),
            "font-family" => {
                let families: Vec<String> =
                    font_families(value.split(',')).map(str::to_owned).collect();
                if !families.is_empty() {
                    self.font_family = Arc::from(families);
                }
            }
            "font-size" => set(&mut self.font_size, font_size(value, parent.font_size)),
            "font-weight" => set(
                &mut self.font_weight,
                font_weight(keyword, parent.font_weight),
            ),
            "font-style" => set(
                &mut self.font_style,
                match keyword {
                    "normal" => Some(FontStyle::Normal),
                    "italic" => Some(FontStyle::Italic),
                    _ if keyword.starts_with("oblique") => Some(FontStyle::Oblique),
                    _ => None,
                },
            ),
            "text-anchor" => set(
                &mut self.text_anchor,
                match keyword {
                    "start" => Some(TextAnchor::Start),
                    "middle" => Some(TextAnchor::Middle),
                    "end" => Some(TextAnchor::End),
                    _ => None,
                },
            ),
            "direction" => set(
                &mut self.direction,
                match keyword {
                    "ltr" => Some(TextDirection::Ltr),
                    "rtl" => Some(TextDirection::Rtl),
                    _ => None,
                },
            ),
            // A later declaration may still set the font size `em` and `ex`
            // refer to, so the length resolves after the cascade.
            "letter-spacing" => {
                if keyword == "normal" {
                    self.declared_letter_spacing = Some(Length::ZERO);
                } else if let Some(length) =
                    parse_length(value).filter(|length| length.unit != Unit::Percent)
                {
                    self.declared_letter_spacing = Some(length);
                }
            }
            "marker" | "marker-start" | "marker-mid" | "marker-end" => {
                self.markers = keyword != "none";
            }
            "white-space" => {
                self.preserve_space = matches!(keyword, "pre" | "pre-wrap" | "break-spaces");
            }
            "opacity" => set(&mut self.opacity, parse_opacity(value)),
            "display" => self.displayed = keyword != "none",
            "clip-path" => {
                if keyword == "none" {
                    self.clip_path = None;
                } else if let Some((target, _)) = url(value) {
                    self.clip_path = Some(Arc::from(target));
                }
            }
            "mask" | "filter" => {
                if name == "mask" {
                    self.mask = keyword != "none";
                } else {
                    self.filter = keyword != "none";
                }
                if url(value).is_some_and(|(target, _)| super::tree::local_id(target).is_none()) {
                    self.unsupported.push("external references");
                }
            }
            "animation" | "animation-name" if keyword != "none" => {
                self.unsupported.push("animation");
            }
            "stop-color" => set(&mut self.stop_color, parse_color(value)),
            "stop-opacity" => set(&mut self.stop_opacity, parse_opacity(value)),
            "overflow" => self.overflow_visible = matches!(keyword, "visible" | "auto"),
            "transform" => match parse_transform_list(value) {
                Ok(transform) => self.transform = transform,
                Err(TransformError::ThreeD) => self.unsupported.push("3D transforms"),
                Err(TransformError::Invalid) => {}
            },
            "transform-origin" => set(&mut self.transform_origin, parse_origin(value)),
            "transform-box" => {
                if keyword != "view-box" {
                    self.unsupported.push("transform-box");
                }
            }
            "dominant-baseline" | "alignment-baseline" | "baseline-shift" => {
                if !matches!(keyword, "auto" | "baseline" | "alphabetic") {
                    self.unsupported.push("baseline alignment");
                }
            }
            "mix-blend-mode" => {
                if keyword != "normal" {
                    self.unsupported.push("blend modes");
                }
            }
            "vector-effect" => {
                if keyword != "none" {
                    self.unsupported.push("vector-effect");
                }
            }
            "paint-order" => {
                if keyword != "normal" && !keyword.starts_with("fill") {
                    self.unsupported.push("paint-order");
                }
            }
            // `tb-rl` and `tb` are the SVG 1.1 values of `vertical-rl`.
            "writing-mode" => match keyword {
                "vertical-rl" | "tb-rl" | "tb" => self.vertical_text = true,
                "horizontal-tb" | "lr" | "lr-tb" | "rl" | "rl-tb" => self.vertical_text = false,
                _ => self.unsupported.push("vertical text"),
            },
            "text-decoration" if keyword != "none" => self.unsupported.push("text-decoration"),
            // Beyond the presentation properties: the text keeps the
            // inherited font, so the shorthand must not be dropped silently.
            "font" => self.unsupported.push("the font shorthand"),
            _ => {}
        }
    }

    fn inherit(&mut self, parent: &Self, name: &str) {
        match name {
            "fill" => self.fill = parent.fill.clone(),
            "fill-opacity" => self.fill_opacity = parent.fill_opacity,
            "fill-rule" => self.fill_rule = parent.fill_rule,
            "stroke" => self.stroke = parent.stroke.clone(),
            "stroke-width" => self.stroke_width = parent.stroke_width,
            "stroke-opacity" => self.stroke_opacity = parent.stroke_opacity,
            "stroke-linecap" => self.line_cap = parent.line_cap,
            "stroke-linejoin" => self.line_join = parent.line_join,
            "stroke-miterlimit" => self.miter_limit = parent.miter_limit,
            "stroke-dasharray" => self.dash_array.clone_from(&parent.dash_array),
            "stroke-dashoffset" => self.dash_offset = parent.dash_offset,
            "color" => self.color = parent.color,
            "visibility" => self.visible = parent.visible,
            "clip-rule" => self.clip_rule = parent.clip_rule,
            "font-family" => self.font_family = Arc::clone(&parent.font_family),
            "font-size" => self.font_size = parent.font_size,
            "font-weight" => self.font_weight = parent.font_weight,
            "font-style" => self.font_style = parent.font_style,
            "text-anchor" => self.text_anchor = parent.text_anchor,
            "direction" => self.direction = parent.direction,
            "letter-spacing" => {
                self.letter_spacing = parent.letter_spacing;
                self.declared_letter_spacing = None;
            }
            "marker" | "marker-start" | "marker-mid" | "marker-end" => {
                self.markers = parent.markers;
            }
            "white-space" => self.preserve_space = parent.preserve_space,
            "writing-mode" => self.vertical_text = parent.vertical_text,
            "opacity" => self.opacity = parent.opacity,
            "display" => self.displayed = parent.displayed,
            "clip-path" => self.clip_path.clone_from(&parent.clip_path),
            "mask" => self.mask = parent.mask,
            "filter" => self.filter = parent.filter,
            "stop-color" => self.stop_color = parent.stop_color,
            "stop-opacity" => self.stop_opacity = parent.stop_opacity,
            "overflow" => self.overflow_visible = parent.overflow_visible,
            "transform" => self.transform = parent.transform.clone(),
            "transform-origin" => self.transform_origin = parent.transform_origin,
            _ => {}
        }
    }

    /// Resolves the element's own `letter-spacing` once the cascade is
    /// applied: `em` and `ex` refer to the element's computed font size,
    /// whatever the declaration order. Children inherit the absolute value.
    pub(super) fn resolve_letter_spacing(&mut self) {
        let Some(length) = self.declared_letter_spacing.take() else {
            return;
        };
        let factor = match length.unit {
            Unit::Em => Some(self.font_size),
            Unit::Ex => Some(self.font_size / 2.0),
            unit => absolute_factor(unit),
        };
        if let Some(factor) = factor {
            self.letter_spacing = length.value * factor;
        }
    }

    /// `color` with `currentColor` resolved.
    pub(super) fn resolve_color(&self, color: Color) -> ([f32; 3], f32) {
        match color {
            Color::Rgba(rgb, alpha) => (rgb, alpha),
            Color::Current => match self.color {
                Color::Rgba(rgb, alpha) => (rgb, alpha),
                Color::Current => ([0.0; 3], 1.0),
            },
        }
    }
}

/// `text` in ASCII lowercase, as CSS compares property names and keywords.
pub(super) fn ascii_lowercase(text: &str) -> Cow<'_, str> {
    if text.bytes().any(|byte| byte.is_ascii_uppercase()) {
        Cow::Owned(text.to_ascii_lowercase())
    } else {
        Cow::Borrowed(text)
    }
}

fn set<T>(field: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *field = value;
    }
}

fn parse_opacity(value: &str) -> Option<f64> {
    parse_fraction(value).map(|opacity| opacity.clamp(0.0, 1.0))
}

fn parse_rule(value: &str) -> Option<FillRule> {
    match value {
        "nonzero" => Some(FillRule::NonZero),
        "evenodd" => Some(FillRule::EvenOdd),
        _ => None,
    }
}

/// The target of `url(...)` and anything after it. The caller decides
/// which kinds of references are allowed.
fn url(value: &str) -> Option<(&str, &str)> {
    let inner = value.trim().strip_prefix("url(")?;
    let close = inner.find(')')?;
    let target = inner.get(..close)?.trim().trim_matches(['"', '\'']).trim();
    let remaining = inner.get(close + 1..)?.trim();
    (!target.is_empty()).then_some((target, remaining))
}

/// `fill` and `stroke`: `none`, a color, `url(#id) fallback`.
pub(super) fn parse_paint(value: &str) -> Option<PaintSpec> {
    let value = value.trim();
    match ascii_lowercase(value).as_ref() {
        "none" => return Some(PaintSpec::None),
        "context-fill" | "context-stroke" => return Some(PaintSpec::Context),
        _ => {}
    }
    if value.starts_with("url(") {
        let (target, fallback) = url(value)?;
        let fallback = match fallback {
            "" => None,
            other if other.eq_ignore_ascii_case("none") => None,
            other => Some(parse_color(other)?),
        };
        return Some(PaintSpec::Url(Arc::from(target), fallback));
    }
    parse_color(value).map(PaintSpec::Color)
}

/// A computed font size in user units.
fn font_size(value: &str, parent: f64) -> Option<f64> {
    let lowercase = ascii_lowercase(value);
    // CSS absolute size keywords, from `medium` = 12 user units.
    let keyword = match lowercase.as_ref() {
        "xx-small" => Some(3.0 / 5.0),
        "x-small" => Some(3.0 / 4.0),
        "small" => Some(8.0 / 9.0),
        "medium" => Some(1.0),
        "large" => Some(6.0 / 5.0),
        "x-large" => Some(3.0 / 2.0),
        "xx-large" => Some(2.0),
        _ => None,
    };
    if let Some(factor) = keyword {
        return Some(DEFAULT_FONT_SIZE * factor);
    }
    match lowercase.as_ref() {
        "larger" => return Some(parent * 1.2),
        "smaller" => return Some(parent / 1.2),
        _ => {}
    }
    let length = parse_length(value).filter(|length| length.value >= 0.0)?;
    let size = match length.unit {
        Unit::Em => length.value * parent,
        Unit::Ex => length.value * parent / 2.0,
        Unit::Percent => length.value * parent / 100.0,
        unit => length.value * absolute_factor(unit)?,
    };
    size.is_finite().then_some(size)
}

fn font_weight(value: &str, parent: u16) -> Option<u16> {
    match value {
        "normal" => Some(400),
        "bold" => Some(700),
        // CSS Fonts 4, §2.2 (relative weights).
        "bolder" => Some(match parent {
            0..350 => 400,
            350..550 => 700,
            _ => 900,
        }),
        "lighter" => Some(match parent {
            0..550 => 100,
            550..750 => 400,
            _ => 700,
        }),
        _ => {
            let weight = super::number::parse_number(value)?;
            (1.0..=1000.0)
                .contains(&weight)
                .then(|| weight.round() as u16)
        }
    }
}

/// The declarations of an element in cascade order: presentation
/// attributes, sheet rules, `style`, then the important ones.
pub(super) fn ordered<'a>(
    attributes: impl Iterator<Item = (&'a str, &'a str)>,
    sheet: impl Iterator<Item = Declaration<'a>> + Clone,
    inline: &[Declaration<'a>],
) -> Vec<(&'a str, &'a str)> {
    let mut list: Vec<(&str, &str)> = attributes.collect();
    let normal = |declaration: &Declaration<'a>| !declaration.important;
    let important = |declaration: &Declaration<'a>| declaration.important;
    let pair = |declaration: Declaration<'a>| (declaration.name, declaration.value);
    list.extend(sheet.clone().filter(normal).map(pair));
    list.extend(inline.iter().copied().filter(normal).map(pair));
    list.extend(sheet.filter(important).map(pair));
    list.extend(inline.iter().copied().filter(important).map(pair));
    list
}

/// The properties sheets and `style` attributes may set: the presentation
/// attributes and the `font` shorthand, which has no attribute and is
/// reported as unsupported.
pub(super) fn is_style_property(name: &str) -> bool {
    name == "font" || is_presentation_attribute(name)
}

/// Presentation attributes: the properties SVG lets attributes set.
pub(super) fn is_presentation_attribute(name: &str) -> bool {
    matches!(
        name,
        "fill"
            | "fill-opacity"
            | "fill-rule"
            | "stroke"
            | "stroke-width"
            | "stroke-opacity"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "stroke-miterlimit"
            | "stroke-dasharray"
            | "stroke-dashoffset"
            | "color"
            | "visibility"
            | "clip-rule"
            | "font-family"
            | "font-size"
            | "font-weight"
            | "font-style"
            | "text-anchor"
            | "direction"
            | "letter-spacing"
            | "marker"
            | "marker-start"
            | "marker-mid"
            | "marker-end"
            | "opacity"
            | "display"
            | "clip-path"
            | "mask"
            | "filter"
            | "animation"
            | "animation-name"
            | "stop-color"
            | "stop-opacity"
            | "overflow"
            | "dominant-baseline"
            | "alignment-baseline"
            | "baseline-shift"
            | "mix-blend-mode"
            | "vector-effect"
            | "paint-order"
            | "writing-mode"
            | "text-decoration"
            | "white-space"
            | "transform"
            | "transform-origin"
            | "transform-box"
    )
}
