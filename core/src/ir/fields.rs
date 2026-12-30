//! Dynamic text (D-10): placeholders inside text nodes that the engine fills
//! after pagination (page numbers, references, counts and running markers).
//! Content nodes set markers like CSS `string-set` and `string()`.

use std::borrow::Cow;

use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};

use super::{NoteNode, Style};

/// The text of a text node: a string, or strings, inline spans and placeholders
/// that the engine fills per page (`["Page ", { t: "pageNumber" }, " of ",
/// { t: "totalPages" }]`).
#[derive(Debug, Clone, PartialEq)]
pub enum TextContent {
    Plain(String),
    Parts(Vec<TextPart>),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(TextContent { Plain, Parts });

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
            Self::Parts(parts) => parts.iter().any(|part| match part {
                TextPart::Text(_) | TextPart::Note(_) => false,
                TextPart::Field(_) => true,
                TextPart::Span(span) => span.text.has_fields(),
            }),
        }
    }

    /// Whether notes are directly in the text, not in a span.
    pub(crate) fn has_notes(&self) -> bool {
        match self {
            Self::Plain(_) => false,
            Self::Parts(parts) => parts.iter().any(|part| matches!(part, TextPart::Note(_))),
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
            Self::Parts(_) => {
                let mut literal = String::new();
                self.append_literal(&mut literal);
                Cow::Owned(literal)
            }
        }
    }

    fn append_literal(&self, output: &mut String) {
        self.append_visible(output, true, &mut std::iter::repeat(true));
    }

    /// [`literal`](Self::literal) without invisible text: `visible` tells
    /// whether this text is visible, `spans` the same for the spans in it, in
    /// document order.
    pub(crate) fn visible_literal(
        &self,
        visible: bool,
        mut spans: impl Iterator<Item = bool>,
    ) -> String {
        let mut literal = String::new();
        self.append_visible(&mut literal, visible, &mut spans);
        literal
    }

    fn append_visible(
        &self,
        output: &mut String,
        visible: bool,
        spans: &mut impl Iterator<Item = bool>,
    ) {
        match self {
            Self::Plain(text) if visible => output.push_str(text),
            Self::Plain(_) => {}
            Self::Parts(parts) => {
                for part in parts {
                    match part {
                        TextPart::Text(text) if visible => output.push_str(text),
                        TextPart::Text(_) | TextPart::Field(_) | TextPart::Note(_) => {}
                        TextPart::Span(span) => {
                            let visible = spans.next().unwrap_or(visible);
                            span.text.append_visible(output, visible, spans);
                        }
                    }
                }
            }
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

/// A piece of a text node's text: literal text, a placeholder, an inline span
/// or a note, whose icon is next to the text before it.
#[derive(Debug, Clone, PartialEq)]
pub enum TextPart {
    Text(String),
    Field(Placeholder),
    Span(InlineRun),
    Note(NoteNode),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(TextPart {
    Text,
    Field,
    Span: "t" = "span",
    Note: "t" = "note"
});

/// Styled or linked text within the same paragraph as its surrounding text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InlineRun {
    pub text: TextContent,
    /// Tailwind CSS v4 utility classes for text and inline backgrounds.
    pub class_name: Option<String>,
    /// Typed inline style properties take precedence over `className`.
    pub style: Option<Box<Style>>,
    /// Structure role for tagged PDF: `span`, `strong`, `em` or `code`.
    pub role: Option<String>,
    /// A link target: `#id`, or an `http`, `https`, `mailto` or `tel` URI.
    pub href: Option<String>,
    /// Language of the span as a BCP 47 tag.
    pub lang: Option<String>,
    /// `data-*` attributes, named without their prefix. The PDF never
    /// contains them; a live preview reports them for clicks.
    pub dataset: Option<super::Dataset>,
}

/// A value the engine writes into text once the pages are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placeholder {
    PageNumber(PageNumberField),
    PageReference(PageReferenceField),
    TotalPages(TotalPagesField),
    Marker(MarkerField),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(Placeholder {
    PageNumber: "t" = "pageNumber",
    PageReference: "t" = "pageReference",
    TotalPages: "t" = "totalPages",
    Marker: "t" = "marker",
});

/// The number of the page the text is on: counted from 1 over the whole
/// document unless a page template restarts it (`numbering`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageNumberField {
    /// How the number is written; default the page template's
    /// `numbering.format`, else decimal.
    pub format: Option<PageNumberFormat>,
}

/// The number of the first page where the node with the `target` id is
/// placed. Without a `format`, it uses that page's numbering format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageReferenceField {
    pub target: String,
    pub format: Option<PageNumberFormat>,
}

/// The number of pages of the document, or of the page template's run of
/// pages (`scope: "section"`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TotalPagesField {
    /// Default `document`.
    pub scope: Option<PageScope>,
    /// How the count is written; default decimal.
    pub format: Option<PageNumberFormat>,
}

/// The value of a running marker on the page, like CSS `string()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerField {
    /// The marker's name, as content nodes set it (`markers`).
    pub name: String,
    /// Which value: default `first`.
    pub select: Option<MarkerSelect>,
}

/// Which pages a page count covers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerSet {
    pub name: String,
    /// The marker's value; a text node defaults to its text, other nodes
    /// need one.
    pub value: Option<String>,
}

impl ReadJson for TextContent {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'"') => reader.read().map(Self::Plain),
            Some(b'[') => reader.read().map(Self::Parts),
            _ => Err(reader
                .expected("a string or a list of strings, placeholders, inline spans and notes")),
        }
    }
}

impl ReadJson for TextPart {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'"') => reader.read().map(Self::Text),
            Some(b'{') => Self::read_object(reader),
            _ => Err(reader.expected(
                r#"a string, an inline span or a placeholder such as {"t":"pageNumber"}"#,
            )),
        }
    }
}

enum TextPartKind {
    PageNumber,
    PageReference,
    TotalPages,
    Marker,
    Span,
    Note,
}

wire_keyword!(TextPartKind {
    "pageNumber" => PageNumber,
    "pageReference" => PageReference,
    "totalPages" => TotalPages,
    "marker" => Marker,
    "span" => Span,
    "note" => Note,
});

impl TextPart {
    fn read_object(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        // A leading span tag lets us read the payload without scanning its entire subtree first.
        let mut probe = reader.open_object()?;
        if probe
            .next_field()
            .is_ok_and(|field| field.as_deref() == Some("t"))
            && probe.string().is_ok_and(|tag| tag == "span")
        {
            return reader.continue_object(probe, |payload| payload.read().map(Self::Span));
        }

        super::tagged::read_buffered(reader, "t", |kind, payload| match kind {
            TextPartKind::PageNumber => {
                payload.read().map(Placeholder::PageNumber).map(Self::Field)
            }
            TextPartKind::PageReference => payload
                .read()
                .map(Placeholder::PageReference)
                .map(Self::Field),
            TextPartKind::TotalPages => {
                payload.read().map(Placeholder::TotalPages).map(Self::Field)
            }
            TextPartKind::Marker => payload.read().map(Placeholder::Marker).map(Self::Field),
            TextPartKind::Span => payload.read().map(Self::Span),
            TextPartKind::Note => payload.read().map(Self::Note),
        })
    }
}

wire_struct!(InlineRun {
    text: "text" => required,
    class_name: "className" => optional,
    style: "style" => optional,
    role: "role" => optional,
    href: "href" => optional,
    lang: "lang" => optional,
    dataset: "dataset" => optional,
});

wire_struct!(PageNumberField {
    format: "format" => optional,
});
wire_struct!(PageReferenceField {
    target: "target" => required,
    format: "format" => optional,
});
wire_struct!(TotalPagesField {
    scope: "scope" => optional,
    format: "format" => optional,
});
wire_struct!(MarkerField {
    name: "name" => required,
    select: "select" => optional,
});
wire_struct!(MarkerSet {
    name: "name" => required,
    value: "value" => optional,
});

wire_keyword!(PageScope {
    "document" => Document,
    "section" => Section,
});
wire_keyword!(MarkerSelect {
    "first" => First,
    "last" => Last,
    "start" => Start,
    "first-except" => FirstExcept,
});
wire_keyword!(PageNumberFormat {
    "decimal" => Decimal,
    "lower-roman" => LowerRoman,
    "upper-roman" => UpperRoman,
    "lower-alpha" => LowerAlpha,
    "upper-alpha" => UpperAlpha,
});
