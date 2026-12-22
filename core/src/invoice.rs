//! Experimental: the business data of electronic invoices from their XML,
//! the CII of Factur-X and ZUGFeRD 2.x from MINIMUM to EXTENDED and of
//! XRechnung, and UBL 2.1 invoices and credit notes.
//!
//! Bytes are decoded by their byte order mark or encoding declaration, in
//! UTF-8 without either. The reader refuses document type declarations and
//! XML beyond the [`Limits`]. [`validate`] checks the invoice against the
//! rules of its profile; every value keeps its original text and its
//! location in the XML for the findings.
//!
//! ```
//! use rentnerpdf::invoice::{Limits, Reading, Source, read};
//!
//! let xml = r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
//!     xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
//!     <cbc:ID>RE-1</cbc:ID></Invoice>"#;
//! let Reading::Ready(invoice) = read(Source::Text(xml), &Limits::default()) else {
//!     unreachable!("a UBL invoice");
//! };
//! assert_eq!(invoice.number.map(|number| number.value).as_deref(), Some("RE-1"));
//! ```

mod cii;
mod json;
mod model;
mod query;
mod ubl;
mod validate;
#[cfg(all(target_arch = "wasm32", target_os = "unknown", rentnerpdf_invoice))]
#[allow(unsafe_code, reason = "The invoice ABI exports unmangled symbols.")]
mod wasm;

#[cfg(test)]
mod tests;

pub use model::*;
pub use validate::{
    Finding, NewerElements, NotValidatable, Report, RuleSet, Severity, Unchecked, Validation,
    validate,
};

use crate::xml::{self, DecodeError, Detail, ErrorKind};
use query::{Paths, Reader};

/// The XML of an invoice.
#[derive(Clone, Copy, Debug)]
pub enum Source<'a> {
    /// Bytes in any encoding that the reader decodes.
    Bytes(&'a [u8]),
    /// Text, with or without a byte order mark.
    Text(&'a str),
}

/// The bytes that the model may take per byte of the XML as
/// [`Limits::input_bytes`] counts it, or per byte of the decoded text where
/// that is less: the paths of its values, and its repeated parts with their
/// size on 64-bit targets. Invoices take two to four, compact ones without
/// white space about eight. Each value repeats the names of its ancestors
/// and each part has room for all of its values, so this bounds documents
/// with long names on many values or with many empty elements.
const MODEL_BYTES_PER_XML_BYTE: usize = 16;
/// The bytes that the model may take in any document, however small.
const MIN_MODEL_BYTES: usize = 64 * 1024;

/// Resource limits of [`read`]. Besides, the model of the invoice takes at
/// most sixteen bytes per byte of the XML as `input_bytes` counts it: the
/// paths of its values, and its repeated parts such as the lines with their
/// size on 64-bit targets.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    /// Bytes of the XML, or UTF-16 code units of text. Default 32 MiB.
    pub input_bytes: usize,
    /// Nesting depth of elements, the root element counted as 1. Default 64.
    pub depth: usize,
    /// Elements in the document. Default 1,000,000.
    pub elements: usize,
    /// Attributes in the document, namespace declarations included.
    /// Default 1,000,000.
    pub attributes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 32 * 1024 * 1024,
            depth: 64,
            elements: 1_000_000,
            attributes: 1_000_000,
        }
    }
}

/// The result of [`read`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Reading {
    Ready(Box<Invoice>),
    /// XML of another kind or version, for example ZUGFeRD 1.0 or Order-X.
    Unsupported,
    /// No well-formed XML that the reader accepts.
    Unreadable(Unreadable),
}

impl Reading {
    /// The JSON that `readXmlInvoice()` parses.
    #[must_use]
    pub fn to_json(&self) -> String {
        json::reading(self)
    }
}

/// Why the reader refused the XML.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Unreadable {
    pub reason: Reason,
    pub message: String,
    /// One-based line and column (in UTF-16 code units) of the problem.
    pub position: Option<(u32, u32)>,
    /// With [`Reason::Encoding`]: the label of an encoding that the reader
    /// does not support, as the XML declares it, such as `Shift_JIS`. None
    /// for bytes that are invalid in a supported encoding.
    pub encoding: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    /// An encoding that the reader does not support, or bytes invalid in it.
    Encoding,
    /// A document type declaration.
    Doctype,
    /// One of the [`Limits`].
    Limit,
    /// The markup.
    Syntax,
}

fn unreadable(reason: Reason, message: String, position: Option<(u32, u32)>) -> Reading {
    Reading::Unreadable(Unreadable {
        reason,
        message,
        position,
        encoding: None,
    })
}

/// Reads the business data of an electronic invoice from its XML.
#[must_use]
pub fn read(source: Source<'_>, limits: &Limits) -> Reading {
    match parse(source, limits, Paths::Full, |parsed| parsed.invoice()) {
        Ok(Ok(invoice)) => Reading::Ready(Box::new(invoice)),
        Ok(Err(reading)) | Err(reading) => reading,
    }
}

/// The parsed XML of an invoice in a supported syntax.
struct Parsed<'a, 'input> {
    root: xml::Node<'a, 'input>,
    syntax: Syntax,
    reader: Reader,
    budget: usize,
}

impl Parsed<'_, '_> {
    /// The locations of the elements, within the budget of the model.
    fn reader(&self) -> &Reader {
        &self.reader
    }

    /// The business data, or the refusal when it took more than the budget.
    fn invoice(&self) -> Result<Invoice, Reading> {
        let invoice = match self.syntax {
            Syntax::Cii => cii::read(&self.reader, self.root),
            Syntax::UblInvoice | Syntax::UblCreditNote => {
                ubl::read(&self.reader, self.root, self.syntax)
            }
        };
        if self.reader.exhausted() {
            let message = format!(
                "The model of the invoice is larger than {} bytes",
                self.budget
            );
            return Err(unreadable(Reason::Limit, message, None));
        }
        Ok(invoice)
    }
}

/// Parses the XML within the limits and hands an invoice of a supported
/// syntax to `use_parsed`, whose model has the `paths`; the reading of
/// other XML.
fn parse<T>(
    source: Source<'_>,
    limits: &Limits,
    paths: Paths,
    use_parsed: impl FnOnce(&Parsed<'_, '_>) -> T,
) -> Result<T, Reading> {
    let size = match source {
        Source::Bytes(bytes) => bytes.len(),
        Source::Text(text) => text.chars().map(char::len_utf16).sum(),
    };
    if size > limits.input_bytes {
        let message = format!("The XML is larger than {} bytes", limits.input_bytes);
        return Err(unreadable(Reason::Limit, message, None));
    }
    let text = match source {
        Source::Bytes(bytes) => match xml::decode(bytes) {
            Ok(text) => text,
            Err(error) => {
                let encoding = match &error {
                    DecodeError::Unsupported(label) => Some(label.clone()),
                    DecodeError::Invalid(_) | DecodeError::Utf16WithoutByteOrderMark(_) => None,
                };
                return Err(Reading::Unreadable(Unreadable {
                    reason: Reason::Encoding,
                    message: error.to_string(),
                    position: None,
                    encoding,
                }));
            }
        },
        Source::Text(text) => text.strip_prefix('\u{FEFF}').unwrap_or(text).into(),
    };
    let xml_limits = xml::Limits {
        nodes: usize::MAX,
        elements: limits.elements,
        attributes: limits.attributes,
        depth: limits.depth,
    };
    let document = xml::check_characters(&text)
        .and_then(|()| xml::parse(text.as_ref(), xml_limits, Detail::Content));
    let document = match document {
        Ok(document) => document,
        Err(error) => {
            let reason = match error.kind {
                ErrorKind::Syntax(_) => Reason::Syntax,
                ErrorKind::Doctype => Reason::Doctype,
                ErrorKind::Limit(_) => Reason::Limit,
            };
            let position = xml::line_column(&text, error.offset);
            return Err(unreadable(
                reason,
                error.message(&text, &xml_limits),
                Some(position),
            ));
        }
    };
    let Some(root) = document.root_element() else {
        return Err(Reading::Unsupported);
    };
    let name = root.tag_name();
    let syntax = match (name.namespace(), name.name()) {
        (Some(query::CII), "CrossIndustryInvoice") => Syntax::Cii,
        (Some(query::UBL_INVOICE), "Invoice") => Syntax::UblInvoice,
        (Some(query::UBL_CREDIT_NOTE), "CreditNote") => Syntax::UblCreditNote,
        _ => return Err(Reading::Unsupported),
    };
    // A byte that decodes to several, such as 0x80 of windows-1252 to the
    // euro sign, adds no budget; UTF-16 of ASCII has as much as UTF-8.
    let budget = size
        .min(text.len())
        .saturating_mul(MODEL_BYTES_PER_XML_BYTE)
        .max(MIN_MODEL_BYTES);
    let parsed = Parsed {
        root,
        syntax,
        reader: Reader::new(&document, budget, paths),
        budget,
    };
    Ok(use_parsed(&parsed))
}
