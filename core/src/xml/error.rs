//! Why the XML reader refused a document, and where.
//!
//! Each error has a byte offset in the source and quotes names from the
//! source where it can. The SVG path prints the short reasons of
//! [`fmt::Display`]; the invoice path prints the sentences of
//! [`Error::message`].

use std::fmt;
use std::ops::Range;

use super::Limits;

/// A limit of [`Limits`] that the document exceeds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Limit {
    Nodes,
    Elements,
    Attributes,
    Depth,
}

/// Markup that XML 1.0 with namespaces does not allow. Ranges are the
/// names, prefixes or references in the source that the message quotes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Syntax {
    NoRoot,
    ExpectedRoot,
    ContentAfterRoot,
    SecondRoot,
    Unclosed(Range<usize>),
    UnclosedStartTag(Range<usize>),
    MismatchedEndTag {
        open: Range<usize>,
        end: Range<usize>,
    },
    ExpectedEndTagClose(Range<usize>),
    ExpectedName,
    MultipleColons,
    ExpectedSpaceBeforeAttribute,
    ExpectedEquals(Range<usize>),
    ExpectedQuotedValue(Range<usize>),
    UnclosedValue(Range<usize>),
    LessThanInValue,
    RepeatedAttribute(Range<usize>),
    RepeatedNamespace(Range<usize>),
    UndeclaredPrefix(Range<usize>),
    EmptyPrefixNamespace(Range<usize>),
    XmlnsElement,
    ReservedXml,
    ReservedXmlns,
    TooManyNamespaces,
    UnknownEntity(Range<usize>),
    InvalidCharacterReference(Range<usize>),
    ExpectedReference,
    CdataEndInText,
    UnclosedCdata,
    DoubleHyphenInComment,
    UnclosedComment,
    UnclosedProcessingInstruction,
    ExpectedSpaceAfterTarget,
    MarkupDeclaration,
    LateDeclaration,
    InvalidDeclaration,
    InvalidCharacter,
    /// A broken invariant of the reader, not of the document.
    Internal,
}

impl Syntax {
    /// The reason that the SVG path has printed since its own reader.
    fn reason(&self) -> &'static str {
        match self {
            Self::NoRoot => "missing XML root element",
            Self::ExpectedRoot | Self::ContentAfterRoot => "text outside the XML root element",
            Self::SecondRoot => "multiple XML root elements",
            Self::Unclosed(_) => "unclosed XML element",
            Self::UnclosedStartTag(_) => "unterminated XML start tag",
            Self::MismatchedEndTag { .. } => "mismatched XML end tag",
            Self::ExpectedEndTagClose(_) => "expected '>' after XML closing tag",
            Self::ExpectedName => "invalid XML name",
            Self::MultipleColons => "multiple colons in XML name",
            Self::ExpectedSpaceBeforeAttribute => "expected whitespace before XML attribute",
            Self::ExpectedEquals(_) => "expected '=' in XML attribute",
            Self::ExpectedQuotedValue(_) => "expected quoted XML value",
            Self::UnclosedValue(_) => "unterminated quoted XML value",
            Self::LessThanInValue => "unexpected '<' in quoted XML value",
            Self::RepeatedAttribute(_) => "duplicate XML attribute",
            Self::RepeatedNamespace(_) => "duplicate XML namespace",
            Self::UndeclaredPrefix(_) => "undeclared XML namespace prefix",
            Self::EmptyPrefixNamespace(_) => "empty XML namespace for a prefix",
            Self::XmlnsElement => "reserved xmlns element prefix",
            Self::ReservedXml | Self::ReservedXmlns => {
                "invalid binding of a reserved XML namespace"
            }
            Self::TooManyNamespaces => "too many distinct XML namespace bindings",
            Self::UnknownEntity(_) => "unknown XML entity",
            Self::InvalidCharacterReference(_) => "invalid XML character reference",
            Self::ExpectedReference => "unterminated XML reference",
            Self::CdataEndInText => "unexpected ']]>' in XML text",
            Self::UnclosedCdata => "unterminated CDATA section",
            Self::DoubleHyphenInComment => "invalid XML comment",
            Self::UnclosedComment => "unterminated XML comment",
            Self::UnclosedProcessingInstruction => "unterminated XML processing instruction",
            Self::ExpectedSpaceAfterTarget => "expected whitespace or '?>' after XML PI target",
            Self::MarkupDeclaration => "DTD and markup declarations are not supported",
            Self::LateDeclaration => "unexpected XML declaration or reserved PI target",
            Self::InvalidDeclaration => "invalid XML declaration",
            Self::InvalidCharacter => "invalid XML character",
            Self::Internal => "invalid XML source range",
        }
    }

    fn message(&self, source: &str, offset: usize) -> String {
        let quote = |range: &Range<usize>| source.get(range.clone()).unwrap_or_default();
        match self {
            Self::NoRoot => "The document has no root element".to_owned(),
            Self::ExpectedRoot => "Expected the root element".to_owned(),
            Self::ContentAfterRoot | Self::SecondRoot => {
                "Unexpected content after the root element".to_owned()
            }
            Self::Unclosed(name) => format!("The element {} is not closed", quote(name)),
            Self::UnclosedStartTag(name) => {
                format!("The start tag of {} is not closed", quote(name))
            }
            Self::MismatchedEndTag { open, end } => {
                format!("Expected </{}> instead of </{}>", quote(open), quote(end))
            }
            Self::ExpectedEndTagClose(name) => format!("Expected > to close </{}", quote(name)),
            Self::ExpectedName => "Expected a name".to_owned(),
            Self::MultipleColons => "A name must not have more than one colon".to_owned(),
            Self::ExpectedSpaceBeforeAttribute => {
                "Expected white space before an attribute".to_owned()
            }
            Self::ExpectedEquals(name) => format!("Expected = after the attribute {}", quote(name)),
            Self::ExpectedQuotedValue(name) => {
                format!("Expected the quoted value of {}", quote(name))
            }
            Self::UnclosedValue(name) => format!("The value of {} is not closed", quote(name)),
            Self::LessThanInValue => "An attribute value must not contain <".to_owned(),
            Self::RepeatedAttribute(name) | Self::RepeatedNamespace(name) => {
                format!("The attribute {} is repeated", quote(name))
            }
            Self::UndeclaredPrefix(prefix) => {
                format!("The prefix {} is not declared", quote(prefix))
            }
            Self::EmptyPrefixNamespace(prefix) => {
                format!("The prefix {} cannot be undeclared", quote(prefix))
            }
            Self::XmlnsElement => "An element cannot have the prefix xmlns".to_owned(),
            Self::ReservedXml => "The prefix xml belongs to the XML namespace only".to_owned(),
            Self::ReservedXmlns => "The xmlns namespace cannot be declared".to_owned(),
            Self::TooManyNamespaces => "The document declares too many namespaces".to_owned(),
            Self::UnknownEntity(name) => format!("The entity {} is not declared", quote(name)),
            Self::InvalidCharacterReference(reference) => {
                format!(
                    "The reference {} is not a character of XML",
                    quote(reference)
                )
            }
            Self::ExpectedReference => "Expected a reference after &".to_owned(),
            Self::CdataEndInText => "Text must not contain ]]>".to_owned(),
            Self::UnclosedCdata => "The CDATA section is not closed".to_owned(),
            Self::DoubleHyphenInComment => "A comment must not contain --".to_owned(),
            Self::UnclosedComment => "The comment is not closed".to_owned(),
            Self::UnclosedProcessingInstruction => {
                "The processing instruction is not closed".to_owned()
            }
            Self::ExpectedSpaceAfterTarget => "Expected white space after the target".to_owned(),
            Self::MarkupDeclaration => "Unexpected markup declaration".to_owned(),
            Self::LateDeclaration => "The XML declaration must start the document".to_owned(),
            Self::InvalidDeclaration => "The XML declaration is not valid".to_owned(),
            Self::InvalidCharacter => {
                let character = source
                    .get(offset..)
                    .and_then(|tail| tail.chars().next())
                    .map_or(0, u32::from);
                format!("The character U+{character:04X} is not allowed in XML")
            }
            Self::Internal => "The XML reader failed".to_owned(),
        }
    }
}

/// What the document breaks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ErrorKind {
    Syntax(Syntax),
    /// A document type declaration, which the reader never processes.
    Doctype,
    Limit(Limit),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Error {
    pub(crate) kind: ErrorKind,
    /// Byte offset of the problem in the source.
    pub(crate) offset: usize,
}

impl Error {
    pub(super) fn syntax(offset: usize, syntax: Syntax) -> Self {
        Self {
            kind: ErrorKind::Syntax(syntax),
            offset,
        }
    }

    pub(super) fn limit(offset: usize, limit: Limit) -> Self {
        Self {
            kind: ErrorKind::Limit(limit),
            offset,
        }
    }

    /// A sentence for people, which quotes names from `source`.
    pub(crate) fn message(&self, source: &str, limits: &Limits) -> String {
        match &self.kind {
            ErrorKind::Syntax(syntax) => syntax.message(source, self.offset),
            ErrorKind::Doctype => "Document type declarations are not allowed".to_owned(),
            ErrorKind::Limit(Limit::Depth) => format!(
                "The elements are nested deeper than {} levels",
                limits.depth
            ),
            ErrorKind::Limit(Limit::Elements) => {
                format!("The document has more than {} elements", limits.elements)
            }
            ErrorKind::Limit(Limit::Attributes) => format!(
                "The document has more than {} attributes",
                limits.attributes
            ),
            ErrorKind::Limit(Limit::Nodes) => {
                format!("The document has more than {} nodes", limits.nodes)
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let offset = self.offset;
        match &self.kind {
            ErrorKind::Syntax(syntax) => write!(formatter, "{} at byte {offset}", syntax.reason()),
            ErrorKind::Doctype => write!(
                formatter,
                "DTD and markup declarations are not supported at byte {offset}"
            ),
            ErrorKind::Limit(Limit::Nodes) => formatter.write_str("XML node limit exceeded"),
            ErrorKind::Limit(Limit::Elements) => formatter.write_str("XML element limit exceeded"),
            ErrorKind::Limit(Limit::Attributes) => {
                formatter.write_str("XML attribute limit exceeded")
            }
            ErrorKind::Limit(Limit::Depth) => formatter.write_str("XML nesting limit exceeded"),
        }
    }
}
