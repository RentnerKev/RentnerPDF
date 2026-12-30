//! Copies a PDF and encrypts its strings and streams on the way.
//!
//! The source is what `crate::pdf::writer` writes: a header, objects one
//! after the other, one cross-reference table and a trailer. Everything
//! outside of strings and streams keeps its bytes. A file with another
//! structure is refused, so nothing can stay unencrypted unnoticed.

use std::ops::Range;

use crate::cancel::CancelToken;
use crate::error::{Error, ErrorCode};
use crate::pdf::syntax::object::{hex, literal};
use crate::pdf::syntax::{IMPORT_MAX_NESTING, Outcome, Span};
use crate::pdf::writer::push_escaped_byte;

use super::handler::Handler;
use super::unsupported;

type Result<T> = std::result::Result<T, Error>;

/// Readers of PDF 1.7 learn from this entry that the file has AES-256
/// (Adobe Supplement to ISO 32000, ExtensionLevel 8). PDF 2.0 includes it.
const EXTENSION: &[u8] = b"/ADBE << /BaseVersion /1.7 /ExtensionLevel 8 >>";
/// The property that names the part of PDF/A in the metadata, as the writer
/// starts it. In a text, such as a title, `<` is escaped.
const PDF_A_CLAIM: &[u8] = b"<pdfaid:part>";

pub(super) fn encrypt(
    source: &[u8],
    trailer: &Trailer<'_>,
    handler: Handler,
    cancel: &CancelToken,
) -> Result<Vec<u8>> {
    let mut file = File {
        source: Span::new(source, 0, u64::MAX),
        at: 0,
        output: Vec::with_capacity(source.len() + source.len() / 32 + 4096),
        handler,
        catalog: trailer.root,
        extend: trailer.major < 2,
        metadata: None,
        claims: Vec::new(),
    };
    file.gap()?;
    if file.extend {
        // Exported pages keep the version of their source, such as 1.4.
        file.output[5..8].copy_from_slice(b"1.7");
    }
    let mut offsets = vec![None; trailer.size as usize];
    while file.at < trailer.xref {
        cancel.check()?;
        file.object(&mut offsets)?;
    }
    if file.at != trailer.xref {
        return Err(damaged());
    }
    if file.metadata.is_some_and(|id| file.claims.contains(&id)) {
        return Err(Error::new(
            ErrorCode::StandardViolation,
            "the PDF claims to be PDF/A, which forbids encryption",
        ));
    }
    Ok(file.finish(trailer, offsets))
}

fn damaged() -> Error {
    unsupported("the file has another structure")
}

/// What the start and the end of the source say about it.
pub(super) struct Trailer<'a> {
    /// The major version of PDF.
    major: u8,
    /// Where the cross-reference table starts, right after the objects.
    xref: usize,
    size: u32,
    root: u32,
    /// The entries that stay as they are.
    entries: Vec<&'a [u8]>,
}

impl<'a> Trailer<'a> {
    pub(super) fn read(source: &'a [u8]) -> Result<Self> {
        let Some([major, b'.', minor, b'\n', ..]) = source.strip_prefix(b"%PDF-") else {
            return Err(unsupported("the file is not a PDF"));
        };
        if !major.is_ascii_digit() || !minor.is_ascii_digit() {
            return Err(damaged());
        }
        let span = Span::new(source, 0, u64::MAX);
        let tail = source.len().saturating_sub(64);
        let start = source[tail..]
            .windows(9)
            .rposition(|bytes| bytes == b"startxref")
            .ok_or_else(damaged)?;
        let xref = number(span, trivia(span, tail + start + 9)?)?.0 as usize;
        if !span.starts_with(xref, b"xref\n0 ") {
            return Err(damaged());
        }
        let (size, after) = number(span, xref + 7)?;
        // The table has 20 bytes for each object.
        let table = (size as usize).checked_mul(20).ok_or_else(damaged)?;
        let mut at = trivia(span, after)?.saturating_add(table);
        if !span.starts_with(at, b"trailer") {
            return Err(damaged());
        }
        at = trivia(span, at + 7)?;
        if !span.starts_with(at, b"<<") {
            return Err(damaged());
        }
        at = trivia(span, at + 2)?;
        let mut root = None;
        let mut entries = Vec::new();
        while !span.starts_with(at, b">>") {
            let key_start = at;
            let (key, after) = key(span, at)?;
            let value = trivia(span, after)?;
            at = value_end(span, value)?;
            match key {
                b"Size" | b"ID" => {}
                b"Root" => {
                    root = Some(number(span, value)?.0);
                    entries.push(&source[key_start..at]);
                }
                b"Info" => entries.push(&source[key_start..at]),
                b"Encrypt" => return Err(unsupported("the file is already encrypted")),
                _ => return Err(damaged()),
            }
            at = trivia(span, at)?;
        }
        Ok(Self {
            major: major - b'0',
            xref,
            size,
            root: root.ok_or_else(damaged)?,
            entries,
        })
    }
}

/// The position after white space and comments.
fn trivia(span: Span<'_>, at: usize) -> Result<usize> {
    // The spans of this module have no budget that could be exceeded.
    span.trivia(at).map_err(|_| damaged())
}

/// A name as it is written. No key that matters here has escapes.
fn key(span: Span<'_>, at: usize) -> Result<(&[u8], usize)> {
    if !span.starts_with(at, b"/") {
        return Err(damaged());
    }
    let end = span.regular(at + 1).map_err(|_| damaged())?;
    Ok((&span.data[at + 1..end], end))
}

fn number(span: Span<'_>, at: usize) -> Result<(u32, usize)> {
    let Ok(Some((value, end))) = span.unsigned(at) else {
        return Err(damaged());
    };
    Ok((u32::try_from(value).map_err(|_| damaged())?, end))
}

fn value_end(span: Span<'_>, at: usize) -> Result<usize> {
    match span.value(at) {
        Ok(Outcome::Done(end)) => Ok(end),
        _ => Err(damaged()),
    }
}

/// What the dictionary at the start of an object means to this module.
#[derive(Default)]
struct Entries {
    /// Where the output has the length of a stream, and the length. `None`
    /// for a length in an object of its own, which cannot be changed here.
    length: Option<(Range<usize>, usize)>,
    is_metadata: bool,
}

struct File<'a> {
    source: Span<'a>,
    at: usize,
    output: Vec<u8>,
    handler: Handler,
    catalog: u32,
    /// Whether the catalog needs the [`EXTENSION`], which belongs to PDF 1.7.
    extend: bool,
    /// The metadata of the document, as opposed to that of an image.
    metadata: Option<u32>,
    /// The metadata streams that claim PDF/A.
    claims: Vec<u32>,
}

impl File<'_> {
    fn peek(&self) -> Option<u8> {
        self.source.data.get(self.at).copied()
    }

    fn starts_with(&self, tag: &[u8]) -> bool {
        self.source.starts_with(self.at, tag)
    }

    fn copy_to(&mut self, end: usize) {
        self.output
            .extend_from_slice(&self.source.data[self.at..end]);
        self.at = end;
    }

    fn expect(&mut self, tag: &[u8]) -> Result<()> {
        if !self.starts_with(tag) {
            return Err(damaged());
        }
        self.copy_to(self.at + tag.len());
        Ok(())
    }

    /// Copies white space and comments.
    fn gap(&mut self) -> Result<()> {
        self.copy_to(trivia(self.source, self.at)?);
        Ok(())
    }

    fn object(&mut self, offsets: &mut [Option<usize>]) -> Result<()> {
        let (id, end) = number(self.source, self.at)?;
        let offset = offsets.get_mut(id as usize).ok_or_else(damaged)?;
        if id == 0 || offset.replace(self.output.len()).is_some() {
            return Err(damaged());
        }
        self.copy_to(end);
        self.expect(b" 0 obj")?;
        self.gap()?;
        if self.starts_with(b"<<") {
            let entries = self.root_dict(id)?;
            self.gap()?;
            if let Some(start) = self.source.stream_start(self.at) {
                self.copy_to(start);
                self.stream(id, entries)?;
                self.gap()?;
            }
        } else {
            self.value(0)?;
            self.gap()?;
        }
        self.expect(b"endobj")?;
        self.gap()
    }

    /// The dictionary that an object or its stream starts with.
    fn root_dict(&mut self, id: u32) -> Result<Entries> {
        let mut entries = Entries::default();
        let mut extended = false;
        self.expect(b"<<")?;
        self.gap()?;
        while !self.starts_with(b">>") {
            let (key, end) = key(self.source, self.at)?;
            let is_catalog = id == self.catalog;
            self.copy_to(end);
            self.gap()?;
            let source = self.at;
            let start = self.output.len();
            if is_catalog && self.extend && key == b"Extensions" {
                self.extensions()?;
                extended = true;
            } else {
                self.value(1)?;
            }
            let value = &self.source.data[source..self.at];
            match key {
                // Only a stream needs it. A font may name a glyph like this.
                b"Length" => {
                    entries.length = number(self.source, source)
                        .ok()
                        .filter(|(_, end)| *end == self.at)
                        .map(|(length, _)| (start..self.output.len(), length as usize));
                }
                b"Type" if value == b"/XRef" => return Err(damaged()),
                b"Type" => entries.is_metadata = value == b"/Metadata",
                // Such a stream chooses its own encryption, or none.
                b"Filter" if value.windows(6).any(|name| name == b"/Crypt") => {
                    return Err(unsupported("a stream has its own encryption"));
                }
                b"Metadata" if is_catalog => {
                    self.metadata = Some(number(self.source, source)?.0);
                }
                _ => {}
            }
            self.gap()?;
        }
        if id == self.catalog && self.extend && !extended {
            self.output.extend_from_slice(b"/Extensions << ");
            self.output.extend_from_slice(EXTENSION);
            self.output.extend_from_slice(b" >>\n");
        }
        self.expect(b">>")?;
        Ok(entries)
    }

    /// Copies the extensions that exported pages brought along, with the one
    /// that this file needs.
    fn extensions(&mut self) -> Result<()> {
        self.expect(b"<<")?;
        self.output.push(b' ');
        self.output.extend_from_slice(EXTENSION);
        self.gap()?;
        while !self.starts_with(b">>") {
            let start = self.output.len();
            let (key, end) = key(self.source, self.at)?;
            self.copy_to(end);
            self.gap()?;
            self.value(2)?;
            self.gap()?;
            if key == b"ADBE" {
                self.output.truncate(start);
            }
        }
        self.expect(b">>")
    }

    /// Copies a value with encrypted strings.
    fn value(&mut self, depth: usize) -> Result<()> {
        if depth > IMPORT_MAX_NESTING {
            return Err(damaged());
        }
        match self.peek() {
            Some(b'<') if self.starts_with(b"<<") => {
                self.copy_to(self.at + 2);
                self.gap()?;
                while !self.starts_with(b">>") {
                    let (_, end) = key(self.source, self.at)?;
                    self.copy_to(end);
                    self.gap()?;
                    self.value(depth + 1)?;
                    self.gap()?;
                }
                self.copy_to(self.at + 2);
            }
            Some(b'[') => {
                self.copy_to(self.at + 1);
                self.gap()?;
                while !self.starts_with(b"]") {
                    self.value(depth + 1)?;
                    self.gap()?;
                }
                self.copy_to(self.at + 1);
            }
            Some(b'(' | b'<') => self.string()?,
            // A name, a number, a keyword or a reference.
            _ => {
                let end = value_end(self.source, self.at)?;
                if end == self.at {
                    return Err(damaged());
                }
                self.copy_to(end);
            }
        }
        Ok(())
    }

    fn string(&mut self) -> Result<()> {
        let end = value_end(self.source, self.at)?;
        let token = &self.source.data[self.at..end];
        let plain = if token.starts_with(b"(") {
            literal(token)
        } else {
            hex(&token[1..token.len() - 1])
        }
        .ok_or_else(damaged)?;
        self.at = end;
        let mut sealed = Vec::new();
        self.handler.seal(&plain, &mut sealed);
        // Half the size of hexadecimal digits.
        self.output.push(b'(');
        for byte in sealed {
            push_escaped_byte(&mut self.output, byte);
        }
        self.output.push(b')');
        Ok(())
    }

    /// Encrypts the data of a stream, at whose start the source is.
    fn stream(&mut self, id: u32, entries: Entries) -> Result<()> {
        let (range, length) = entries.length.ok_or_else(damaged)?;
        let end = self.at.checked_add(length).ok_or_else(damaged)?;
        let plain = self.source.data.get(self.at..end).ok_or_else(damaged)?;
        if entries.is_metadata
            && plain
                .windows(PDF_A_CLAIM.len())
                .any(|bytes| bytes == PDF_A_CLAIM)
        {
            self.claims.push(id);
        }
        let sealed = Handler::sealed_len(length).to_string();
        self.output.splice(range, sealed.into_bytes());
        self.handler.seal(plain, &mut self.output);
        self.at = end;
        self.expect(b"\nendstream")
    }

    fn finish(mut self, trailer: &Trailer<'_>, mut offsets: Vec<Option<usize>>) -> Vec<u8> {
        let id = trailer.size;
        offsets.push(Some(self.output.len()));
        self.output
            .extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        self.handler.write_dictionary(&mut self.output);
        self.output.extend_from_slice(b"\nendobj\n\n");

        let xref = self.output.len();
        let size = id + 1;
        self.output
            .extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
        // Free entries form a list that ends at object zero.
        let mut next_free = 0;
        let mut rows = vec![[0; 20]; offsets.len()];
        for (id, (row, offset)) in rows.iter_mut().zip(&offsets).enumerate().rev() {
            let text = if let Some(offset) = offset {
                format!("{offset:010} 00000 n \n")
            } else {
                let generation = if id == 0 { 65535 } else { 0 };
                let text = format!("{next_free:010} {generation:05} f \n");
                next_free = id;
                text
            };
            row.copy_from_slice(&text.as_bytes()[..20]);
        }
        self.output.extend_from_slice(rows.as_flattened());
        self.output
            .extend_from_slice(format!("trailer\n<<\n/Size {size}\n").as_bytes());
        for entry in &trailer.entries {
            self.output.extend_from_slice(entry);
            self.output.push(b'\n');
        }
        self.output
            .extend_from_slice(format!("/Encrypt {id} 0 R\n/ID ").as_bytes());
        self.handler.write_file_id(&mut self.output);
        self.output
            .extend_from_slice(format!("\n>>\nstartxref\n{xref}\n%%EOF").as_bytes());
        self.output
    }
}
