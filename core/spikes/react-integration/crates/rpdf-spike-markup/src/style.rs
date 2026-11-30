//! Inline style normalization.
//!
//! React serializes a `style` object on custom elements into CSS text
//! (`font-size:12px;line-height:1.5`). The JSON paths deliver the original
//! object (`{ fontSize: 12, lineHeight: 1.5 }`). Both are normalized to the
//! same ordered list of kebab-case declarations, applying React's rules:
//! camelCase becomes kebab-case (`ms` prefix becomes `-ms-`), numbers get
//! `px` unless the property is unitless or the value is `0`, string values
//! are trimmed, and `null`, booleans and empty strings are dropped. An
//! all-whitespace string becomes an empty value, exactly as in React.

use std::fmt;

use serde::de::{self, MapAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Deserializer, Serialize};

use crate::error::Error;

/// Ordered CSS declarations (`property`, `value`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style(pub Vec<(String, String)>);

impl Style {
    /// Parses a CSS declaration list as emitted by React's server renderer.
    ///
    /// Semicolons inside parentheses or quotes do not split declarations.
    pub fn from_css(css: &str) -> Result<Self, Error> {
        let mut declarations = Vec::new();
        for declaration in split_top_level(css) {
            let declaration = declaration.trim();
            if declaration.is_empty() {
                continue;
            }
            let Some((name, value)) = declaration.split_once(':') else {
                return Err(Error::invalid(format!(
                    "style declaration `{declaration}` has no value"
                )));
            };
            let (name, value) = (name.trim(), value.trim());
            if name.is_empty() {
                return Err(Error::invalid(format!(
                    "style declaration `{declaration}` has no property name"
                )));
            }
            declarations.push((name.to_owned(), value.to_owned()));
        }
        Ok(Self(declarations))
    }

    /// Whether the style has no declarations.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn split_top_level(css: &str) -> impl Iterator<Item = &str> {
    let bytes = css.as_bytes();
    let mut start = 0;
    let mut depth = 0u32;
    let mut quote: Option<u8> = None;
    let mut index = 0;
    std::iter::from_fn(move || {
        while index < bytes.len() {
            let byte = bytes[index];
            index += 1;
            match (quote, byte) {
                (Some(open), _) if byte == open => quote = None,
                (Some(_), _) => {}
                (None, b'"' | b'\'') => quote = Some(byte),
                (None, b'(') => depth += 1,
                (None, b')') => depth = depth.saturating_sub(1),
                (None, b';') if depth == 0 => {
                    let part = &css[start..index - 1];
                    start = index;
                    return Some(part);
                }
                _ => {}
            }
        }
        if start < bytes.len() {
            let part = &css[start..];
            start = bytes.len();
            return Some(part);
        }
        None
    })
}

/// React's `unitlessNumbers` set (react-dom 19.3); numbers stay unitless.
const UNITLESS: &[&str] = &[
    "animationIterationCount",
    "aspectRatio",
    "borderImageOutset",
    "borderImageSlice",
    "borderImageWidth",
    "boxFlex",
    "boxFlexGroup",
    "boxOrdinalGroup",
    "columnCount",
    "columns",
    "flex",
    "flexGrow",
    "flexPositive",
    "flexShrink",
    "flexNegative",
    "flexOrder",
    "gridArea",
    "gridRow",
    "gridRowEnd",
    "gridRowSpan",
    "gridRowStart",
    "gridColumn",
    "gridColumnEnd",
    "gridColumnSpan",
    "gridColumnStart",
    "fontWeight",
    "lineClamp",
    "lineHeight",
    "opacity",
    "order",
    "orphans",
    "scale",
    "tabSize",
    "widows",
    "zIndex",
    "zoom",
    "fillOpacity",
    "floodOpacity",
    "stopOpacity",
    "strokeDasharray",
    "strokeDashoffset",
    "strokeMiterlimit",
    "strokeOpacity",
    "strokeWidth",
    "MozAnimationIterationCount",
    "MozBoxFlex",
    "MozBoxFlexGroup",
    "MozLineClamp",
    "msAnimationIterationCount",
    "msFlex",
    "msZoom",
    "msFlexGrow",
    "msFlexNegative",
    "msFlexOrder",
    "msFlexPositive",
    "msFlexShrink",
    "msGridColumn",
    "msGridColumnSpan",
    "msGridRow",
    "msGridRowSpan",
    "WebkitAnimationIterationCount",
    "WebkitBoxFlex",
    "WebKitBoxFlexGroup",
    "WebkitBoxOrdinalGroup",
    "WebkitColumnCount",
    "WebkitColumns",
    "WebkitFlex",
    "WebkitFlexGrow",
    "WebkitFlexPositive",
    "WebkitFlexShrink",
    "WebkitLineClamp",
];

/// Converts a React style key to its CSS property name.
#[must_use]
pub fn property_name(key: &str) -> String {
    if key.starts_with("--") {
        return key.to_owned();
    }
    let mut name = String::with_capacity(key.len() + 4);
    for character in key.chars() {
        if character.is_ascii_uppercase() {
            name.push('-');
            name.push(character.to_ascii_lowercase());
        } else {
            name.extend(character.to_lowercase());
        }
    }
    if name.starts_with("ms-") {
        name.insert(0, '-');
    }
    name
}

fn number_value(key: &str, number: &serde_json::Number) -> String {
    let text = number.to_string();
    let is_zero = number.as_f64().is_some_and(|value| value == 0.0);
    if is_zero || key.starts_with("--") || UNITLESS.contains(&key) {
        text
    } else {
        text + "px"
    }
}

impl Serialize for Style {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            map.serialize_entry(name, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Style {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(StyleVisitor)
    }
}

struct StyleVisitor;

impl<'de> Visitor<'de> for StyleVisitor {
    type Value = Style;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a style object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Style, A::Error> {
        let mut declarations = Vec::new();
        while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
            let value: serde_json::Value = map.next_value()?;
            let value = match value {
                serde_json::Value::Null | serde_json::Value::Bool(_) => continue,
                serde_json::Value::Number(number) => number_value(&key, &number),
                // React skips only the exact empty string, then trims.
                serde_json::Value::String(text) if text.is_empty() => continue,
                serde_json::Value::String(text) => text.trim().to_owned(),
                other => {
                    return Err(de::Error::custom(format!(
                        "style value for `{key}` must be a string or number, got {other}"
                    )));
                }
            };
            declarations.push((property_name(&key), value));
        }
        Ok(Style(declarations))
    }
}
