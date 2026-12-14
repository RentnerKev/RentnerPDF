use std::io::Write;
use std::ops::{Deref, DerefMut};

use super::integer::IntegerBuffer;
use super::syntax::{End, Reference};
use super::writers::{Catalog, DocumentInfo};
use super::{Buf, Limits, Name, Obj, Ref, Settings, Str, Stream};

#[derive(Clone)]
pub struct Chunk {
    buf: Buf,
    settings: Settings,
}

impl Chunk {
    pub fn with_settings(settings: Settings) -> Self {
        Self::with_settings_and_capacity(settings, 0)
    }

    pub fn with_settings_and_capacity(settings: Settings, capacity: usize) -> Self {
        Self {
            buf: Buf::with_capacity(capacity),
            settings,
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.buf.as_slice()
    }

    pub fn len(&self) -> usize {
        self.buf.len()
    }

    pub fn is_empty(&self) -> bool {
        self.buf.as_slice().is_empty()
    }

    pub fn limits(&self) -> &Limits {
        self.buf.limits()
    }

    pub fn refs(&self) -> impl Iterator<Item = Ref> + '_ {
        self.buf
            .references
            .iter()
            .filter(|reference| reference.header)
            .map(|reference| reference.id)
    }

    #[cfg(feature = "viewer")]
    pub(crate) fn object_bodies(&self) -> impl Iterator<Item = (Ref, &[u8])> + '_ {
        let mut headers = self
            .buf
            .references
            .iter()
            .filter(|entry| entry.header)
            .peekable();
        std::iter::from_fn(move || {
            let header = headers.next()?;
            let end = headers.peek().map_or(self.len(), |next| next.offset);
            let body_start = header.end + b" 0 obj\n".len();
            let body = self
                .as_bytes()
                .get(body_start..end)?
                .strip_suffix(b"\nendobj\n")?;
            Some((header.id, body))
        })
    }

    pub fn indirect(&mut self, id: Ref) -> Obj<'_> {
        self.buf.reference(id, true);
        Obj::new(&mut self.buf, self.settings, 0, End::Object)
    }

    pub fn stream<'a>(&'a mut self, id: Ref, bytes: &'a [u8]) -> Stream<'a> {
        self.buf.reference(id, true);
        Stream::new(&mut self.buf, self.settings, bytes)
    }

    pub fn extend(&mut self, other: &Self) {
        let start = self.len();
        self.buf.raw(other.as_bytes());
        self.buf
            .references
            .extend(other.buf.references.iter().map(|reference| Reference {
                offset: start + reference.offset,
                end: start + reference.end,
                ..*reference
            }));
        self.buf.limits.merge(other.limits());
    }

    pub fn renumber(&self, mapping: impl FnMut(Ref) -> Ref) -> Self {
        let mut output = Self::with_settings_and_capacity(self.settings, self.len());
        self.renumber_into(&mut output, mapping);
        output
    }

    pub fn renumber_into(&self, output: &mut Self, mut mapping: impl FnMut(Ref) -> Ref) {
        let mut copied = 0;
        // Only reference tokens produced by the serializer are edited. A
        // string or compressed stream can contain the same sequence of bytes.
        for reference in &self.buf.references {
            output.buf.raw(&self.buf[copied..reference.offset]);
            let id = mapping(reference.id);
            let start = output.len();
            output
                .buf
                .raw(IntegerBuffer::default().format_signed(id.get()));
            output.buf.references.push(Reference {
                offset: start,
                end: output.buf.len(),
                id,
                header: reference.header,
            });
            copied = reference.end;
        }
        output.buf.raw(&self.buf[copied..]);
        output.buf.limits.merge(self.limits());
    }
}

pub struct Pdf {
    chunk: Chunk,
    catalog: Option<Ref>,
    info: Option<Ref>,
    file_id: Option<(Vec<u8>, Vec<u8>)>,
}

impl Pdf {
    pub fn with_settings_and_capacity(settings: Settings, capacity: usize) -> Self {
        let mut chunk = Chunk::with_settings_and_capacity(settings, capacity);
        chunk.buf.raw(b"%PDF-1.7\n%\x80\x80\x80\x80\n\n");
        Self {
            chunk,
            catalog: None,
            info: None,
            file_id: None,
        }
    }

    pub fn set_version(&mut self, major: u8, minor: u8) {
        if major <= 9 && minor <= 9 {
            self.chunk.buf.bytes[5] = b'0' + major;
            self.chunk.buf.bytes[7] = b'0' + minor;
        }
    }

    pub fn set_binary_marker(&mut self, marker: &[u8; 4]) {
        self.chunk.buf.bytes[10..14].copy_from_slice(marker);
    }

    pub fn set_file_id(&mut self, id: (Vec<u8>, Vec<u8>)) {
        self.file_id = Some(id);
    }

    pub fn catalog(&mut self, id: Ref) -> Catalog<'_> {
        self.catalog = Some(id);
        self.chunk.indirect(id).start()
    }

    pub fn document_info(&mut self, id: Ref) -> DocumentInfo<'_> {
        self.info = Some(id);
        self.chunk.indirect(id).start()
    }

    pub fn finish(mut self) -> Vec<u8> {
        let mut objects: Vec<_> = self
            .chunk
            .buf
            .references
            .iter()
            .filter(|reference| reference.header)
            .map(|reference| (reference.id.get(), reference.offset))
            .collect();
        if !objects.is_sorted_by_key(|&(id, _)| id) {
            objects.sort_unstable_by_key(|&(id, _)| id);
        }
        assert!(
            objects.windows(2).all(|pair| pair[0].0 != pair[1].0),
            "duplicate PDF object"
        );
        let size = objects.last().map_or(1, |&(id, _)| i64::from(id) + 1);
        let xref = self.chunk.len();
        // A newly written file uses one cross-reference subsection beginning
        // at object zero. Free entries point to the next hole in the table.
        let mut free = objects
            .iter()
            .scan(1_i64, |next, &(id, _)| {
                let id = i64::from(id);
                let missing = *next..id;
                *next = id + 1;
                Some(missing)
            })
            .flatten()
            .peekable();
        let initial_free = free.peek().copied().unwrap_or(0);
        let _ = write!(
            self.chunk.buf.bytes,
            "xref\n0 {size}\n{initial_free:010} 65535 f \n"
        );
        for &(id, offset) in &objects {
            while free.next_if(|next| *next < i64::from(id)).is_some() {
                let next_free = free.peek().copied().unwrap_or(0);
                let _ = writeln!(self.chunk.buf.bytes, "{next_free:010} 00000 f ");
            }
            let _ = writeln!(self.chunk.buf.bytes, "{offset:010} 00000 n ");
        }

        self.chunk.buf.raw(b"trailer\n");
        {
            let mut trailer =
                Obj::new(&mut self.chunk.buf, self.chunk.settings, 0, End::Value).dict();
            trailer.pair(Name(b"Size"), size);
            if let Some(catalog) = self.catalog {
                trailer.pair(Name(b"Root"), catalog);
            }
            if let Some(info) = self.info {
                trailer.pair(Name(b"Info"), info);
            }
            if let Some((id, revision)) = &self.file_id {
                trailer.pair(Name(b"ID"), [Str(id), Str(revision)]);
            }
        }
        let _ = write!(self.chunk.buf.bytes, "\nstartxref\n{xref}\n%%EOF");
        self.chunk.buf.into_vec()
    }
}

impl Deref for Pdf {
    type Target = Chunk;

    fn deref(&self) -> &Self::Target {
        &self.chunk
    }
}

impl DerefMut for Pdf {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.chunk
    }
}
