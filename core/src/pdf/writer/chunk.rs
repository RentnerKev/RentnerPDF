use std::io::Write;
use std::ops::{Deref, DerefMut, Range};

use super::integer::IntegerBuffer;
use super::syntax::{End, Reference};
use super::writers::{Catalog, DocumentInfo};
use super::{Buf, Limits, Name, Obj, Ref, Settings, Str, Stream};
use crate::data::Data;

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
        Self::with_settings_and_buffer(settings, Vec::with_capacity(capacity))
    }

    /// An empty chunk that writes to `buffer`, which must be empty.
    pub(crate) fn with_settings_and_buffer(settings: Settings, buffer: Vec<u8>) -> Self {
        debug_assert!(buffer.is_empty());
        Self {
            buf: Buf::with_buffer(buffer),
            settings,
        }
    }

    /// The bytes of a chunk without shared streams.
    pub fn as_bytes(&self) -> &[u8] {
        debug_assert!(self.buf.shared.is_empty());
        self.buf.as_slice()
    }

    pub(crate) fn len(&self) -> usize {
        self.buf.len()
    }

    /// The size in the file, with the shared streams.
    pub(crate) fn file_len(&self) -> usize {
        let shared = self.buf.shared.iter();
        self.len() + shared.map(|(_, bytes)| bytes.as_ref().len()).sum::<usize>()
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

    /// A stream of bytes that stay with their owner until the file is
    /// written, because a photo in a PDF can be larger than all the rest.
    /// Only `renumber` puts them in place: until then, `as_bytes` and
    /// `Pdf::finish` would miss them, so this is not public.
    pub(crate) fn shared_stream<'a>(&'a mut self, id: Ref, bytes: &'a Data) -> Stream<'a> {
        self.buf.reference(id, true);
        Stream::shared(&mut self.buf, self.settings, bytes)
    }

    pub fn extend(&mut self, other: &Self) {
        let start = self.len();
        self.buf.raw(&other.buf);
        self.buf
            .references
            .extend(other.buf.references.iter().map(|reference| Reference {
                offset: start + reference.offset,
                end: start + reference.end,
                ..*reference
            }));
        self.buf.shared.extend(
            other
                .buf
                .shared
                .iter()
                .map(|(offset, bytes)| (start + offset, bytes.clone())),
        );
        self.buf.limits.merge(other.limits());
    }

    pub fn renumber(&self, mapping: impl FnMut(Ref) -> Ref) -> Self {
        let mut output = Self::with_settings_and_capacity(self.settings, self.file_len());
        self.renumber_into(&mut output, mapping);
        output
    }

    pub fn renumber_into(&self, output: &mut Self, mut mapping: impl FnMut(Ref) -> Ref) {
        let mut copied = 0;
        let mut shared = self.buf.shared.as_slice();
        // Only reference tokens produced by the serializer are edited. A
        // string or compressed stream can contain the same sequence of bytes.
        for reference in &self.buf.references {
            self.copy_into(output, copied..reference.offset, &mut shared);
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
        self.copy_into(output, copied..self.len(), &mut shared);
        output.buf.limits.merge(self.limits());
    }

    /// Copies `range` and the streams of `shared` that belong into it.
    fn copy_into(&self, output: &mut Self, range: Range<usize>, shared: &mut &[(usize, Data)]) {
        let mut copied = range.start;
        while let Some(((offset, bytes), rest)) = shared.split_first()
            && *offset <= range.end
        {
            output.buf.raw(&self.buf[copied..*offset]);
            output.buf.raw(bytes.as_ref());
            copied = *offset;
            *shared = rest;
        }
        output.buf.raw(&self.buf[copied..range.end]);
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
        Self::with_settings_and_buffer(settings, Vec::with_capacity(capacity))
    }

    /// A file that is written to `buffer`, which must be empty.
    pub(crate) fn with_settings_and_buffer(settings: Settings, buffer: Vec<u8>) -> Self {
        let mut chunk = Chunk::with_settings_and_buffer(settings, buffer);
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
        debug_assert!(self.chunk.buf.shared.is_empty());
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
