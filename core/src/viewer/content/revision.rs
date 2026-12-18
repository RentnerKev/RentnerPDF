//! An incremental revision: objects appended to the bytes of a PDF.

use std::collections::BTreeMap;
use std::io::Write as _;

use crate::pdf::syntax::object::{Dict, ObjRef, dictionary_fields};
use crate::viewer::{UPPER_HEX, write_pdf_name};

use super::{Document, Error};

const MAX_REVISION_BYTES: usize = 16 * 1024 * 1024;

/// Changed dictionaries of the document.
pub(super) type Patches = BTreeMap<ObjRef, DictPatch>;

/// What a revision adds and changes.
pub(in crate::viewer) struct Revision {
    pub(super) update: Update,
    pub(super) patches: Patches,
}

impl Document {
    /// The document with what `change` adds to it.
    pub(in crate::viewer) fn revised_pdf(
        &self,
        change: impl FnOnce(&mut Revision) -> Result<(), Error>,
    ) -> Result<Vec<u8>, Error> {
        if self.is_encrypted() {
            return Err(Error::UnsupportedContent);
        }
        let mut revision = Revision {
            update: Update::new(self)?,
            patches: BTreeMap::new(),
        };
        change(&mut revision)?;
        let Revision {
            mut update,
            patches,
        } = revision;
        if patches.is_empty() {
            return Ok(self.indexed.data().as_ref().clone());
        }
        for (reference, patch) in patches {
            update.insert(reference, patch.apply()?)?;
        }
        update.finish(self)
    }
}

/// Changed entries of a dictionary.
pub(super) struct DictPatch {
    original: Dict,
    values: BTreeMap<&'static [u8], Option<Vec<u8>>>,
}

impl DictPatch {
    pub(super) fn new(original: Dict) -> Self {
        Self {
            original,
            values: BTreeMap::new(),
        }
    }

    pub(super) fn set(&mut self, key: &'static [u8], value: Vec<u8>) {
        self.values.insert(key, Some(value));
    }

    pub(super) fn remove(&mut self, key: &'static [u8]) {
        self.values.insert(key, None);
    }

    pub(super) fn apply(self) -> Result<Vec<u8>, Error> {
        let original = self.original.data();
        if original.len() > MAX_REVISION_BYTES {
            return Err(Error::Limit);
        }
        let mut result = Vec::with_capacity(original.len().saturating_add(64));
        result.extend_from_slice(b"<<");
        let mut exceeded = false;
        dictionary_fields(original, |key, span| {
            if exceeded || self.values.contains_key(key.as_ref()) {
                return;
            }
            pair(&mut result, &key, &original[span]);
            if result.len() > MAX_REVISION_BYTES {
                exceeded = true;
            }
        })
        .ok_or(Error::InvalidPdf)?;
        if exceeded {
            return Err(Error::Limit);
        }
        for (key, value) in self.values {
            if let Some(value) = value {
                pair(&mut result, key, &value);
                if result.len() > MAX_REVISION_BYTES {
                    return Err(Error::Limit);
                }
            }
        }
        result.extend_from_slice(b"\n>>");
        Ok(result)
    }
}

fn pair(out: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    out.push(b'\n');
    write_pdf_name(out, key);
    out.push(b' ');
    out.extend_from_slice(value);
}

pub(super) fn name_bytes(value: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(value.len() + 1);
    write_pdf_name(&mut encoded, value);
    encoded
}

pub(super) fn text(value: &str) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(value.len().saturating_mul(4).saturating_add(6));
    encoded.extend_from_slice(b"<FEFF");
    for unit in value.encode_utf16() {
        encoded.extend_from_slice(&[
            UPPER_HEX[usize::from((unit >> 12) & 0xf)],
            UPPER_HEX[usize::from((unit >> 8) & 0xf)],
            UPPER_HEX[usize::from((unit >> 4) & 0xf)],
            UPPER_HEX[usize::from(unit & 0xf)],
        ]);
    }
    encoded.push(b'>');
    encoded
}

/// New and changed objects.
pub(super) struct Update {
    objects: BTreeMap<ObjRef, Vec<u8>>,
    next: u32,
    bytes: usize,
    previous: usize,
    is_xref_stream: bool,
    id: Option<Vec<u8>>,
}

impl Update {
    pub(super) fn new(document: &Document) -> Result<Self, Error> {
        let index = document.indexed.xref();
        let trailer = index.trailer_info().ok_or(Error::UnsupportedContent)?;
        let max_live = index
            .max_obj_number()
            .max(trailer.xref_stream_obj.unwrap_or(0));
        let next = trailer
            .size
            .max(max_live.checked_add(1).ok_or(Error::Limit)?);
        Ok(Self {
            objects: BTreeMap::new(),
            next,
            bytes: 0,
            previous: trailer.xref_offset,
            is_xref_stream: trailer.is_xref_stream,
            id: trailer.id.clone(),
        })
    }

    pub(super) fn reserve(&mut self) -> Result<ObjRef, Error> {
        let reference = ObjRef {
            obj_number: self.next,
            generation: 0,
        };
        self.next = self.next.checked_add(1).ok_or(Error::Limit)?;
        Ok(reference)
    }

    pub(super) fn add(&mut self, body: Vec<u8>) -> Result<ObjRef, Error> {
        let reference = self.reserve()?;
        self.insert(reference, body)?;
        Ok(reference)
    }

    pub(super) fn insert(&mut self, reference: ObjRef, body: Vec<u8>) -> Result<(), Error> {
        self.bytes = self.bytes.saturating_add(body.len() + 96);
        if self.bytes > MAX_REVISION_BYTES || !(0..=65535).contains(&reference.generation) {
            return Err(Error::Limit);
        }
        if self.objects.insert(reference, body).is_some() {
            return Err(Error::InvalidPdf);
        }
        Ok(())
    }

    pub(super) fn finish(self, document: &Document) -> Result<Vec<u8>, Error> {
        let source = document.indexed.data();
        let id_bytes = self.id.as_ref().map_or(0, Vec::len);
        let trailer_headroom = id_bytes
            .saturating_add(self.objects.len().saturating_mul(24))
            .saturating_add(512);
        let mut output = Vec::new();
        output
            .try_reserve_exact(
                source
                    .len()
                    .saturating_add(self.bytes)
                    .saturating_add(trailer_headroom),
            )
            .map_err(|_| Error::Limit)?;
        output.extend_from_slice(source);
        output.push(b'\n');
        let mut locations = Vec::with_capacity(self.objects.len());
        for (reference, body) in self.objects {
            locations.push((reference, output.len()));
            let _ = writeln!(
                output,
                "{} {} obj",
                reference.obj_number, reference.generation
            );
            output.extend_from_slice(&body);
            output.extend_from_slice(b"\nendobj\n");
        }
        let xref = output.len();
        let index = document.indexed.xref();
        let root = index.root();
        if self.is_xref_stream {
            // ISO 32000-1 §7.5.8.2: incremental updates to cross-reference-stream files
            // must also append a cross-reference stream.
            let xref_num = self.next;
            let size = xref_num.checked_add(1).ok_or(Error::Limit)?;
            let mut rows = BTreeMap::<u32, [u8; 9]>::new();
            for (reference, offset) in locations {
                let offset = u32::try_from(offset).map_err(|_| Error::Limit)?;
                let generation =
                    u32::try_from(reference.generation).map_err(|_| Error::InvalidPdf)?;
                rows.insert(reference.obj_number, xref_row(1, offset, generation));
            }
            let xref_offset = u32::try_from(xref).map_err(|_| Error::Limit)?;
            rows.insert(xref_num, xref_row(1, xref_offset, 0));
            let _ = write!(
                output,
                "{xref_num} 0 obj\n<< /Type /XRef /Size {size} /Root {} {} R /Prev {}",
                root.obj_number, root.generation, self.previous,
            );
            if let Some(info) = index.info() {
                let _ = write!(output, " /Info {} {} R", info.obj_number, info.generation);
            }
            if let Some(id) = self.id {
                output.extend_from_slice(b" /ID ");
                output.extend_from_slice(&id);
            }
            output.extend_from_slice(b" /W [1 4 4] /Index [");
            let mut keys = rows.keys().copied().peekable();
            while let Some(first) = keys.next() {
                let mut last = first;
                while keys.peek() == last.checked_add(1).as_ref() && keys.next().is_some() {
                    last += 1;
                }
                let _ = write!(output, "{first} {} ", last - first + 1);
            }
            let _ = write!(output, "] /Length {} >>\nstream\n", rows.len() * 9);
            for entry in rows.values() {
                output.extend_from_slice(entry);
            }
            let _ = write!(output, "\nendstream\nendobj\nstartxref\n{xref}\n%%EOF\n");
            return Ok(output);
        }
        output.extend_from_slice(b"xref\n");
        let mut cursor = 0;
        while cursor < locations.len() {
            let first = locations[cursor].0.obj_number;
            let mut end = cursor + 1;
            while end < locations.len()
                && locations[end].0.obj_number == first.wrapping_add((end - cursor) as u32)
            {
                end += 1;
            }
            let _ = writeln!(output, "{first} {}", end - cursor);
            for &(reference, offset) in &locations[cursor..end] {
                let _ = writeln!(output, "{offset:010} {:05} n ", reference.generation);
            }
            cursor = end;
        }
        let _ = write!(
            output,
            "trailer\n<< /Size {} /Root {} {} R /Prev {}",
            self.next, root.obj_number, root.generation, self.previous,
        );
        if let Some(info) = index.info() {
            let _ = write!(output, " /Info {} {} R", info.obj_number, info.generation);
        }
        if let Some(id) = self.id {
            output.extend_from_slice(b" /ID ");
            output.extend_from_slice(&id);
        }
        let _ = write!(output, " >>\nstartxref\n{xref}\n%%EOF\n");
        Ok(output)
    }
}

fn xref_row(kind: u8, first: u32, second: u32) -> [u8; 9] {
    let mut result = [kind; 9];
    result[1..5].copy_from_slice(&first.to_be_bytes());
    result[5..].copy_from_slice(&second.to_be_bytes());
    result
}
