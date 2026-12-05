//! Dynamic text (D-10): placeholders inside text nodes that the engine fills
//! after pagination (page numbers, references, counts and running markers).
//! Content nodes set markers like CSS `string-set` and `string()`.

use std::borrow::Cow;
use std::fmt;

use serde::de::value::MapAccessDeserializer;
use serde::de::{Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

/// The text of a text node: a string, or strings and placeholders that the
/// engine fills per page (`["Page ", { t: "pageNumber" }, " of ",
/// { t: "totalPages" }]`).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum TextContent {
    Plain(String),
    Parts(Vec<TextPart>),
}

impl Default for TextContent {
    fn default() -> Self {
        Self::Plain(String::new())
    }
}

impl TextContent {
    /// Whether the text has placeholders.
    #[must_use]
    pub fn has_fields(&self) -> bool {
        match self {
            Self::Plain(_) => false,
            Self::Parts(parts) => parts.iter().any(|part| matches!(part, TextPart::Field(_))),
        }
    }

    /// The literal text without placeholders, for example a heading's
    /// outline title or a marker's value.
    #[must_use]
    pub fn literal(&self) -> String {
        self.literal_text().into_owned()
    }

    pub(crate) fn literal_text(&self) -> Cow<'_, str> {
        match self {
            Self::Plain(text) => Cow::Borrowed(text),
            Self::Parts(parts) => Cow::Owned(
                parts
                    .iter()
                    .filter_map(|part| match part {
                        TextPart::Text(text) => Some(text.as_str()),
                        TextPart::Field(_) => None,
                    })
                    .collect(),
            ),
        }
    }
}

impl From<&str> for TextContent {
    fn from(text: &str) -> Self {
        Self::Plain(text.to_owned())
    }
}

impl From<String> for TextContent {
    fn from(text: String) -> Self {
        Self::Plain(text)
    }
}

/// A piece of a text node's text: literal text or a placeholder.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(untagged))]
pub enum TextPart {
    Text(String),
    Field(Placeholder),
}

/// A value the engine writes into text once the pages are known.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Placeholder {
    PageNumber(PageNumberField),
    PageReference(PageReferenceField),
    TotalPages(TotalPagesField),
    Marker(MarkerField),
}

/// The number of the page the text is on: counted from 1 over the whole
/// document unless a page template restarts it (`numbering`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct PageNumberField {
    /// How the number is written; default the page template's
    /// `numbering.format`, else decimal.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub format: Option<PageNumberFormat>,
}

/// The number of the first page where the node with the `target` id is
/// placed. Without a `format`, it uses that page's numbering format.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct PageReferenceField {
    pub target: String,
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub format: Option<PageNumberFormat>,
}

/// The number of pages of the document, or of the page template's run of
/// pages (`scope: "section"`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct TotalPagesField {
    /// Default `document`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub scope: Option<PageScope>,
    /// How the count is written; default decimal.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub format: Option<PageNumberFormat>,
}

/// The value of a running marker on the page, like CSS `string()`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct MarkerField {
    /// The marker's name, as content nodes set it (`markers`).
    pub name: String,
    /// Which value: default `first`.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub select: Option<MarkerSelect>,
}

/// Which pages a page count covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PageScope {
    /// Every page of the document.
    #[default]
    Document,
    /// The pages of the page template (one IR page) the text is on.
    Section,
}

/// Which value of a running marker a page shows, as in CSS `string()`.
/// The value in effect where a page starts is the last one set on earlier
/// pages (empty before the first). Values are spelled like CSS keywords.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum MarkerSelect {
    /// The first value set on the page, else the value in effect where the
    /// page starts.
    #[default]
    First,
    /// The last value set on the page, else the value in effect where the
    /// page starts.
    Last,
    /// The value in effect where the page starts, or the first value set on
    /// the page when it is set before any other content of the page.
    Start,
    /// Like `first`, but empty on a page that sets the marker (a chapter
    /// title in the header of every page but the chapter's first).
    FirstExcept,
}

/// How page numbers are written; the same styles as PDF page labels,
/// spelled like CSS `list-style-type` keywords.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum PageNumberFormat {
    /// `1, 2, 3`.
    #[default]
    Decimal,
    /// `i, ii, iii`.
    LowerRoman,
    /// `I, II, III`.
    UpperRoman,
    /// `a, b, …, z, aa, bb`.
    LowerAlpha,
    /// `A, B, …, Z, AA, BB`.
    UpperAlpha,
}

/// A running marker a content node sets where it starts, like CSS
/// `string-set`: headers and footers show it with a `marker` placeholder.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(optional_fields))]
#[serde(deny_unknown_fields)]
pub struct MarkerSet {
    pub name: String,
    /// The marker's value; a text node defaults to its text, other nodes
    /// need one.
    #[serde(default, with = "crate::ir::present")]
    #[cfg_attr(feature = "typescript", ts(as = "_"))]
    pub value: Option<String>,
}

impl<'de> Deserialize<'de> for TextContent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ContentVisitor;

        impl<'de> Visitor<'de> for ContentVisitor {
            type Value = TextContent;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or a list of strings and placeholders")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Self::Value, E> {
                Ok(TextContent::Plain(text.to_owned()))
            }

            fn visit_string<E: serde::de::Error>(self, text: String) -> Result<Self::Value, E> {
                Ok(TextContent::Plain(text))
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut parts = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(64));
                while let Some(part) = seq.next_element()? {
                    parts.push(part);
                }
                Ok(TextContent::Parts(parts))
            }
        }

        deserializer.deserialize_any(ContentVisitor)
    }
}

impl<'de> Deserialize<'de> for TextPart {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct PartVisitor;

        impl<'de> Visitor<'de> for PartVisitor {
            type Value = TextPart;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string or a placeholder such as {\"t\":\"pageNumber\"}")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Self::Value, E> {
                Ok(TextPart::Text(text.to_owned()))
            }

            fn visit_string<E: serde::de::Error>(self, text: String) -> Result<Self::Value, E> {
                Ok(TextPart::Text(text))
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Self::Value, A::Error> {
                Placeholder::deserialize(MapAccessDeserializer::new(map))
                    .map(TextPart::Field)
                    .map_err(A::Error::custom)
            }
        }

        deserializer.deserialize_any(PartVisitor)
    }
}
