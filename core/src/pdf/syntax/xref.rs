//! Cross-reference revisions and the byte ranges they select. Free entries
//! hide earlier generations. Members of an object stream share its decoded buffer.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::sync::Arc;

use super::lexer::{Span, is_regular, is_white, starts_object_number};
use super::object::{
    Array, Buffer, Bytes, Context, Dict, FromObject, MaybeRef, ObjRef, Object, Stream, identifier,
    parse,
};

// A dedicated viewer instance runs one synchronous operation at a time.
// The host can retry it with an expanded index if an HTTP range was absent.
// Never return a frame or metadata from a partial file after such a miss.
#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_layout_viewer)
))]
thread_local! {
    static MISSING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_layout_viewer)
))]
pub(crate) fn take_missing() -> u32 {
    MISSING.replace(0)
}

#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_layout_viewer)
))]
pub(crate) fn has_missing() -> bool {
    MISSING.get() != 0
}

#[cfg(not(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm),
    not(rentnerpdf_layout_viewer)
)))]
pub(crate) fn has_missing() -> bool {
    false
}

/// A document the letterhead reader cannot open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadPdfError {
    /// The file lacks a readable catalog or page tree.
    Invalid,
    /// The document has an encryption dictionary.
    Encrypted,
}

#[derive(Clone)]
enum Location {
    File { header: usize, body: usize },
    Packed { header: usize, bytes: Bytes },
}

#[derive(Clone, Copy)]
enum Entry {
    Free,
    File { offset: usize, generation: i32 },
    Member { container: u32, slot: usize },
}

struct Members {
    header: usize,
    items: Vec<Option<(u32, Bytes)>>,
}

#[cfg(feature = "viewer")]
#[derive(Clone, Debug)]
pub(crate) struct TrailerInfo {
    pub(crate) xref_offset: usize,
    pub(crate) is_xref_stream: bool,
    pub(crate) xref_stream_obj: Option<u32>,
    pub(crate) size: u32,
    pub(crate) id: Option<Vec<u8>>,
}

#[derive(Default)]
struct Directory {
    entries: BTreeMap<u32, Entry>,
    root: Option<ObjRef>,
    info: Option<ObjRef>,
    // Object streams discovered while reconstructing a broken cross-reference.
    containers: BTreeSet<ObjRef>,
    #[cfg(feature = "viewer")]
    trailer: Option<TrailerInfo>,
}

/// Resolves file objects and members of compressed object streams by number and generation.
pub struct Index {
    source: Arc<Buffer>,
    objects: BTreeMap<ObjRef, Location>,
    root: ObjRef,
    info: Option<ObjRef>,
    #[cfg(feature = "viewer")]
    trailer: Option<TrailerInfo>,
}

/// The live xref without opening encrypted object-stream members.
#[cfg(feature = "viewer")]
pub(crate) struct EncryptedIndex {
    pub(crate) index: Arc<Index>,
    pub(crate) encryption: Dict,
    pub(crate) encryption_ref: Option<ObjRef>,
    pub(crate) document_id: Option<Vec<u8>>,
    pub(crate) members: BTreeMap<u32, (u32, usize)>,
}

impl fmt::Debug for Index {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Index")
            .field("root", &self.root)
            .field("objects", &self.objects.len())
            .finish()
    }
}

impl Index {
    pub(super) fn read(source: Arc<Vec<u8>>) -> Result<Arc<Self>, LoadPdfError> {
        let source = Buffer::new(source);
        let data = Bytes::new(source.clone());
        let last = data
            .data()
            .windows(9)
            .rposition(|w| w == b"startxref")
            .and_then(|pos| uint(data.data(), pos + 9).map(|(value, _)| value));
        if let Some(offset) = last {
            match sections(&data, offset, check_encryption)
                .and_then(|dir| Self::build(source.clone(), dir))
            {
                Err(LoadPdfError::Invalid) if !has_missing() => {}
                result => return result,
            }
        }
        let dir = repair(&data)?;
        Self::build(source, dir)
    }

    /// Reads an encrypted directory after the caller has budgeted it. Repair
    /// is deliberately unavailable because ciphertext is opaque to that scan.
    #[cfg(feature = "viewer")]
    pub(crate) fn read_encrypted(
        source: Arc<Vec<u8>>,
    ) -> Result<Option<EncryptedIndex>, LoadPdfError> {
        let buffer = Buffer::new(source.clone());
        let file = Bytes::new(buffer.clone());
        let offset = source
            .windows(9)
            .rposition(|window| window == b"startxref")
            .and_then(|at| uint(&source, at + 9).map(|(value, _)| value))
            .ok_or(LoadPdfError::Invalid)?;
        let mut encryption = None;
        let mut document_id = None;
        let directory = sections(&file, offset, |trailer| {
            if encryption.is_none() && trailer.keys().any(|key| key == b"Encrypt") {
                encryption = Some(
                    trailer
                        .get_raw::<Object>(b"Encrypt")
                        .ok_or(LoadPdfError::Invalid)?,
                );
            }
            if document_id.is_none()
                && let Some(Object::String(id)) =
                    trailer.get::<Array>(b"ID").and_then(|id| id.iter().next())
            {
                document_id = Some(id);
            }
            Ok(())
        })?;
        let Some(encryption) = encryption else {
            return Ok(None);
        };
        let mut objects = BTreeMap::new();
        let mut members = BTreeMap::new();
        for (number, entry) in directory.entries {
            match entry {
                Entry::Free => {}
                Entry::File { offset, generation } => {
                    let (id, location) = file_location(&source, number, offset, generation)?;
                    objects.insert(id, location);
                }
                Entry::Member { container, slot } => {
                    members.insert(number, (container, slot));
                }
            }
        }
        let index = Arc::new(Self {
            source: buffer,
            objects,
            root: directory.root.ok_or(LoadPdfError::Invalid)?,
            info: directory.info,
            #[cfg(feature = "viewer")]
            trailer: directory.trailer,
        });
        let (encryption, encryption_ref) = match encryption {
            MaybeRef::Ref(id) => (
                index.get::<Dict>(id).ok_or(LoadPdfError::Invalid)?,
                Some(id),
            ),
            MaybeRef::NotRef(Object::Dict(dict)) => (dict.with_index(Arc::clone(&index)), None),
            _ => return Err(LoadPdfError::Invalid),
        };
        Ok(Some(EncryptedIndex {
            index,
            encryption,
            encryption_ref,
            document_id,
            members,
        }))
    }

    fn build(source: Arc<Buffer>, dir: Directory) -> Result<Arc<Self>, LoadPdfError> {
        let root = dir.root.ok_or(LoadPdfError::Invalid)?;
        let mut objects = BTreeMap::new();
        let mut members = BTreeMap::<u32, Vec<(u32, usize)>>::new();
        for (&number, &entry) in &dir.entries {
            match entry {
                Entry::Free => {}
                Entry::File { offset, generation } => {
                    let (id, location) = file_location(&source.data, number, offset, generation)?;
                    objects.insert(id, location);
                }
                Entry::Member { container, slot } => {
                    members.entry(container).or_default().push((number, slot));
                }
            }
        }
        let mut index = Arc::new(Self {
            source,
            objects,
            root,
            info: dir.info,
            #[cfg(feature = "viewer")]
            trailer: dir.trailer,
        });
        let mut packed = Vec::new();
        for (number, requests) in members {
            let id = ObjRef {
                obj_number: number,
                generation: 0,
            };
            if let Some(Members { header, mut items }) = index.unpack(id) {
                for (number, slot) in requests {
                    if let Some(slot_ref) = items.get_mut(slot)
                        && slot_ref
                            .as_ref()
                            .is_some_and(|(actual, _)| *actual == number)
                        && let Some((_, bytes)) = slot_ref.take()
                    {
                        packed.push((
                            ObjRef {
                                obj_number: number,
                                generation: 0,
                            },
                            Location::Packed { header, bytes },
                        ));
                    }
                }
            }
        }
        for id in dir.containers {
            if let Some(Members { header, items }) = index.unpack(id) {
                for (number, bytes) in items.into_iter().flatten() {
                    if !dir.entries.contains_key(&number) {
                        packed.push((
                            ObjRef {
                                obj_number: number,
                                generation: 0,
                            },
                            Location::Packed { header, bytes },
                        ));
                    }
                }
            }
        }
        Arc::get_mut(&mut index)
            .ok_or(LoadPdfError::Invalid)?
            .objects
            .extend(packed);
        index
            .get::<Dict>(root)
            .and_then(|catalog| catalog.get_ref(b"Pages"))
            .ok_or(LoadPdfError::Invalid)?;
        Ok(index)
    }

    fn unpack(self: &Arc<Self>, id: ObjRef) -> Option<Members> {
        let &Location::File { header, .. } = self.objects.get(&id)? else {
            return None;
        };
        let stream = self.get::<Stream>(id)?;
        let count = stream.dict().get::<usize>(b"N")?;
        let first = stream.dict().get::<usize>(b"First")?;
        let decoded = Bytes::new(Buffer::new(Arc::new(stream.decoded()?)));
        let table = decoded.data().get(..first)?;
        let mut items = Vec::new();
        let mut pos = 0;
        let mut previous = None;
        let lex = Span::new(decoded.data(), 0, u64::MAX);
        for _ in 0..count {
            let (id, after) = uint(table, pos)?;
            let (relative, after) = uint(table, after)?;
            pos = after;
            let offset = first.checked_add(relative)?;
            let member =
                if offset < decoded.data().len() && previous.is_none_or(|last| offset > last) {
                    let start = lex.trivia(offset).ok()?;
                    previous = Some(start);
                    // Object streams hold direct values only. Keep the member's exact
                    // extent so neither reader consumes bytes from the next member.
                    super::object::complete(lex.object(start).ok()?)
                        .and_then(|end| decoded.slice(start..end))
                        .map(|bytes| (id, bytes))
                } else {
                    None
                };
            items.push(match member {
                Some((number, bytes)) => Some((u32::try_from(number).ok()?, bytes)),
                None => None,
            });
        }
        Some(Members { header, items })
    }

    /// Returns the reference to the document catalog.
    pub fn root(&self) -> ObjRef {
        self.root
    }
    /// Returns the optional document information reference.
    pub fn info(&self) -> Option<ObjRef> {
        self.info
    }
    pub(crate) fn source(&self) -> &Arc<Vec<u8>> {
        &self.source.data
    }
    /// Returns the number of indexed objects.
    #[cfg(feature = "viewer")]
    pub(crate) fn len(&self) -> usize {
        self.objects.len()
    }
    /// Returns the highest object number currently indexed, or `0` if empty.
    #[cfg(feature = "viewer")]
    pub(crate) fn max_obj_number(&self) -> u32 {
        self.objects
            .last_key_value()
            .map_or(0, |(id, _)| id.obj_number)
    }
    /// Returns metadata captured from the latest cross-reference trailer, if parsed cleanly.
    #[cfg(feature = "viewer")]
    pub(crate) fn trailer_info(&self) -> Option<&TrailerInfo> {
        self.trailer.as_ref()
    }

    fn location(&self, id: ObjRef) -> Option<&Location> {
        let location = self.objects.get(&id);
        #[cfg(all(
            feature = "viewer",
            target_arch = "wasm32",
            target_os = "unknown",
            not(rentnerpdf_wasm),
            not(rentnerpdf_layout_viewer)
        ))]
        if location.is_none() && MISSING.get() == 0 {
            MISSING.set(id.obj_number);
        }
        location
    }

    /// The bytes that hold an indexed object, and its position in them. For an object of the
    /// file this is the whole file, so the typed reader may honor indirect lengths and the
    /// endstream marker.
    pub fn body(&self, id: ObjRef) -> Option<(&[u8], usize)> {
        match self.location(id)? {
            Location::File { body, .. } => Some((&self.source.data, *body)),
            Location::Packed { bytes, .. } => Some((bytes.data(), 0)),
        }
    }

    /// The bytes of the file if they are what `data` borrows. They remember the stream ends
    /// that were found in them.
    #[cfg(any(
        not(target_arch = "wasm32"),
        feature = "viewer",
        feature = "letterhead-redraw"
    ))]
    pub(crate) fn file(&self, data: &[u8]) -> Option<&Buffer> {
        std::ptr::eq(data, self.source.data.as_slice()).then_some(&*self.source)
    }

    /// Returns live references ordered by their source position.
    pub fn ids_in_file_order(&self) -> Vec<ObjRef> {
        let mut items: Vec<_> = self
            .objects
            .iter()
            .map(|(&id, location)| {
                let pos = match location {
                    Location::File { header, .. } => (*header, 0),
                    Location::Packed { header, bytes } => {
                        (*header, bytes.range.start.saturating_add(1))
                    }
                };
                (pos, id)
            })
            .collect();
        items.sort_unstable();
        items.into_iter().map(|(_, id)| id).collect()
    }

    /// Parses the indirect object `id` and converts it to `T`.
    pub fn get<T: FromObject>(self: &Arc<Self>, id: ObjRef) -> Option<T> {
        match self.get_raw(id)? {
            MaybeRef::NotRef(value) => T::from_object(value),
            MaybeRef::Ref(_) => None,
        }
    }

    pub(crate) fn get_raw(self: &Arc<Self>, id: ObjRef) -> Option<MaybeRef<Object>> {
        let bytes = match self.location(id)? {
            Location::File { body, .. } => Bytes::from_tail(Arc::clone(&self.source), *body)?,
            Location::Packed { bytes, .. } => bytes.clone(),
        };
        parse(
            bytes,
            &Context {
                index: Some(self.clone()),
                owner: Some(id),
            },
            true,
        )
    }

    pub(crate) fn integer(&self, id: ObjRef) -> Option<usize> {
        // A length must be a scalar. Resolving another stream while reading its
        // length would allow a cyclic pair of /Length references to recurse.
        let (data, start) = self.body(id)?;
        let (value, end) = uint(data, start)?;
        if data.get(end).is_some_and(|&b| is_regular(b)) {
            return None;
        }
        Some(value)
    }
}

fn file_location(
    source: &[u8],
    number: u32,
    offset: usize,
    generation: i32,
) -> Result<(ObjRef, Location), LoadPdfError> {
    let lex = Span::new(source, 0, u64::MAX);
    let start = lex.trivia(offset).map_err(|_| LoadPdfError::Invalid)?;
    let (id, body) = identifier(source, start, b"obj").ok_or(LoadPdfError::Invalid)?;
    if id.obj_number != number || id.generation != generation {
        return Err(LoadPdfError::Invalid);
    }
    Ok((
        id,
        Location::File {
            header: offset,
            body,
        },
    ))
}

/// Fast bounded trailer-chain probe to detect `/Encrypt` before scanning ciphertext.
#[cfg(feature = "viewer")]
pub(crate) fn has_encryption_trailer(source: &[u8]) -> bool {
    let Some(mut offset) = source
        .windows(9)
        .rposition(|window| window == b"startxref")
        .and_then(|at| uint(source, at + 9).map(|(value, _)| value))
    else {
        return false;
    };
    let lex = Span::new(source, 0, u64::MAX);
    let mut visited = HashSet::new();
    for _ in 0..64 {
        if !visited.insert(offset) {
            break;
        }
        let Ok(start) = lex.trivia(offset) else {
            break;
        };
        let Some(slice) = source.get(start..) else {
            break;
        };
        let trailer = if slice.starts_with(b"xref") {
            let Some(marker) = slice.windows(7).position(|w| w == b"trailer") else {
                break;
            };
            let Ok(dict_pos) = lex.trivia(start + marker + 7) else {
                break;
            };
            let Some(dict_slice) =
                source.get(dict_pos..dict_pos.saturating_add(64 * 1024).min(source.len()))
            else {
                break;
            };
            Dict::from_bytes(dict_slice)
        } else {
            let Some((_, body)) = identifier(source, start, b"obj") else {
                break;
            };
            let Ok(dict_pos) = lex.trivia(body) else {
                break;
            };
            let Some(dict_slice) =
                source.get(dict_pos..dict_pos.saturating_add(64 * 1024).min(source.len()))
            else {
                break;
            };
            Dict::from_bytes(dict_slice)
        };
        let Some(trailer) = trailer else {
            break;
        };
        if trailer.keys().any(|key| key == b"Encrypt") {
            return true;
        }
        if let Some(hybrid) = trailer.get::<usize>(b"XRefStm")
            && visited.insert(hybrid)
            && let Ok(hstart) = lex.trivia(hybrid)
            && let Some((_, body)) = identifier(source, hstart, b"obj")
            && let Ok(dict_pos) = lex.trivia(body)
            && let Some(dict_slice) =
                source.get(dict_pos..dict_pos.saturating_add(64 * 1024).min(source.len()))
            && let Some(ht) = Dict::from_bytes(dict_slice)
            && ht.keys().any(|key| key == b"Encrypt")
        {
            return true;
        }
        let Some(prev) = trailer.get::<usize>(b"Prev") else {
            break;
        };
        offset = prev;
    }
    false
}

fn uint(data: &[u8], pos: usize) -> Option<(usize, usize)> {
    let lex = Span::new(data, pos, u64::MAX);
    let (value, end) = lex.unsigned(lex.trivia(pos).ok()?).ok()??;
    Some((value.try_into().ok()?, end))
}

fn sections(
    file: &Bytes,
    mut offset: usize,
    mut inspect: impl FnMut(&Dict) -> Result<(), LoadPdfError>,
) -> Result<Directory, LoadPdfError> {
    let mut result = Directory::default();
    let mut visited = HashSet::new();
    let mut first_section = true;
    while visited.insert(offset) {
        let data = file.data();
        let lex = Span::new(data, 0, u64::MAX);
        let start = lex.trivia(offset).map_err(|_| LoadPdfError::Invalid)?;
        let is_classic = data.get(start..).is_some_and(|s| s.starts_with(b"xref"));
        let (mut entries, trailer, xref_stream_obj) = if is_classic {
            let (entries, trailer) = table(file, start).ok_or(LoadPdfError::Invalid)?;
            (entries, trailer, None)
        } else {
            let (entries, trailer, stream_obj) =
                xref_stream(file, start).ok_or(LoadPdfError::Invalid)?;
            (entries, trailer, Some(stream_obj))
        };
        #[cfg(feature = "viewer")]
        if first_section
            && let Some(size) = trailer
                .get::<usize>(b"Size")
                .and_then(|size| u32::try_from(size).ok())
        {
            let mut id = None;
            let _ = super::object::dictionary_fields(trailer.data(), |key, span| {
                if key.as_ref() == b"ID" && span.len() <= 4096 {
                    id = Some(trailer.data()[span].to_vec());
                }
            });
            result.trailer = Some(TrailerInfo {
                xref_offset: offset,
                is_xref_stream: !is_classic,
                xref_stream_obj,
                size,
                id,
            });
        }
        #[cfg(not(feature = "viewer"))]
        let _ = (first_section, xref_stream_obj);
        first_section = false;
        inspect(&trailer)?;
        if let Some(hybrid) = trailer.get::<usize>(b"XRefStm")
            && visited.insert(hybrid)
        {
            let hstart = lex.trivia(hybrid).map_err(|_| LoadPdfError::Invalid)?;
            let (extra, trailer, _) = xref_stream(file, hstart).ok_or(LoadPdfError::Invalid)?;
            inspect(&trailer)?;
            entries.extend(extra);
        }
        if result.entries.is_empty() {
            result.entries = entries;
        } else {
            for (number, entry) in entries {
                result.entries.entry(number).or_insert(entry);
            }
        }
        result.root = result.root.or_else(|| trailer.get_ref(b"Root"));
        result.info = result.info.or_else(|| trailer.get_ref(b"Info"));
        let Some(prev) = trailer.get::<usize>(b"Prev") else {
            break;
        };
        offset = prev;
    }
    Ok(result)
}

fn check_encryption(dict: &Dict) -> Result<(), LoadPdfError> {
    if dict.keys().any(|key| key == b"Encrypt") {
        return Err(LoadPdfError::Encrypted);
    }
    Ok(())
}

type Section = (BTreeMap<u32, Entry>, Dict);

fn table(file: &Bytes, start: usize) -> Option<Section> {
    let data = file.data();
    let lex = Span::new(data, 0, u64::MAX);
    let mut pos = start.checked_add(4)?;
    let mut entries = BTreeMap::new();
    loop {
        pos = lex.whitespace(pos).ok()?;
        if data.get(pos..)?.starts_with(b"trailer") {
            let MaybeRef::NotRef(Object::Dict(dict)) =
                parse(file.tail(pos + 7)?, &Context::default(), false)?
            else {
                return None;
            };
            return Some((entries, dict));
        }
        let (first, next) = lex.unsigned(pos).ok()??;
        let (count, next) = lex.unsigned(lex.whitespace(next).ok()?).ok()??;
        pos = lex.whitespace(next).ok()?;
        for number in first..first.checked_add(count)? {
            let row = data.get(pos..pos.checked_add(20)?)?;
            let entry = match row[17] {
                b'n' => Entry::File {
                    offset: ascii_uint(&row[..10])?,
                    generation: ascii_uint(&row[11..16])?.try_into().ok()?,
                },
                b'f' => Entry::Free,
                _ => return None,
            };
            entries.insert(number.try_into().ok()?, entry);
            pos += 20;
        }
    }
}

fn ascii_uint(bytes: &[u8]) -> Option<usize> {
    let mut value = 0usize;
    let mut saw_digit = false;
    for &byte in bytes {
        match byte {
            b'0'..=b'9' => {
                value = value
                    .checked_mul(10)?
                    .checked_add(usize::from(byte - b'0'))?;
                saw_digit = true;
            }
            b' ' | b'\t' if !saw_digit => {}
            b' ' | b'\t' => {
                return bytes
                    .iter()
                    .skip_while(|&&b| b != byte)
                    .all(|&b| matches!(b, b' ' | b'\t'))
                    .then_some(value);
            }
            _ => return None,
        }
    }
    saw_digit.then_some(value)
}

fn direct_uint(value: MaybeRef<Object>) -> Option<usize> {
    let MaybeRef::NotRef(value) = value else {
        return None;
    };
    usize::from_object(value)
}

fn xref_stream(file: &Bytes, offset: usize) -> Option<(BTreeMap<u32, Entry>, Dict, u32)> {
    let (id, body) = identifier(file.data(), offset, b"obj")?;
    let MaybeRef::NotRef(Object::Stream(stream)) =
        parse(file.tail(body)?, &Context::default(), true)?
    else {
        return None;
    };
    let dict = stream.dict();
    let mut widths = dict.get::<Array>(b"W")?.raw_iter().map(direct_uint);
    let widths = [widths.next()??, widths.next()??, widths.next()??];
    if widths.iter().any(|&w| w > 8) {
        return None;
    }
    let stride: usize = widths.iter().sum();
    if stride == 0 {
        return None;
    }
    let size = u32::try_from(dict.get::<usize>(b"Size")?).ok()? as usize;
    let ranges: Vec<usize> = match dict.get::<Array>(b"Index") {
        Some(array) => array.raw_iter().map(direct_uint).collect::<Option<_>>()?,
        None => vec![0, size],
    };
    let data = stream.decoded()?;
    let mut rows = data.chunks_exact(stride);
    let mut entries = BTreeMap::new();
    for pair in ranges.as_chunks::<2>().0 {
        for number in pair[0]..pair[0].checked_add(pair[1])? {
            let mut row = rows.next()?;
            let mut fields = [1u64, 0, 0];
            for (field, width) in fields.iter_mut().zip(widths) {
                let (bytes, tail) = row.split_at(width);
                row = tail;
                if width != 0 {
                    *field = bytes.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b));
                }
            }
            let entry = match fields {
                [0, _, _] => Entry::Free,
                [1, offset, generation] => Entry::File {
                    offset: offset.try_into().ok()?,
                    generation: generation.try_into().ok()?,
                },
                [2, container, slot] => Entry::Member {
                    container: container.try_into().ok()?,
                    slot: slot.try_into().ok()?,
                },
                _ => continue,
            };
            entries.insert(number.try_into().ok()?, entry);
        }
    }
    Some((entries, dict.clone(), id.obj_number))
}

fn repair(file: &Bytes) -> Result<Directory, LoadPdfError> {
    let data = file.data();
    let lex = Span::new(data, 0, u64::MAX);
    let mut pos = 0;
    let mut catalog = None;
    let mut dir = Directory::default();
    while let Some(&byte) = data.get(pos) {
        if byte == b'%' {
            pos = lex.trivia(pos).map_err(|_| LoadPdfError::Invalid)?;
            continue;
        }
        if data[pos..].starts_with(b"trailer")
            && let Some(MaybeRef::NotRef(Object::Dict(dict))) = file
                .tail(pos + 7)
                .and_then(|b| parse(b, &Context::default(), false))
        {
            check_encryption(&dict)?;
            dir.root = dict.get_ref(b"Root").or(dir.root);
            dir.info = dict.get_ref(b"Info").or(dir.info);
        }
        if starts_object_number(data, pos)
            && let Some((id, after)) = identifier(data, pos, b"obj")
        {
            dir.entries.insert(
                id.obj_number,
                Entry::File {
                    offset: pos,
                    generation: id.generation,
                },
            );
            let body = lex.trivia(after).map_err(|_| LoadPdfError::Invalid)?;
            pos = body;
            if let Some(obj) = file
                .tail(body)
                .and_then(|bytes| parse(bytes, &Context::default(), true))
            {
                match obj {
                    MaybeRef::NotRef(Object::Dict(dict)) => {
                        if dict.get::<Vec<u8>>(b"Type").as_deref() == Some(b"Catalog") {
                            catalog = Some(id);
                        }
                        pos += dict.data().len();
                    }
                    MaybeRef::NotRef(Object::Stream(stream)) => {
                        match stream.dict().get::<Vec<u8>>(b"Type").as_deref() {
                            Some(b"ObjStm") => {
                                dir.containers.insert(id);
                            }
                            Some(b"XRef") => {
                                check_encryption(stream.dict())?;
                                dir.root = stream.dict().get_ref(b"Root").or(dir.root);
                                dir.info = stream.dict().get_ref(b"Info").or(dir.info);
                            }
                            _ => {}
                        }
                        let end = stream.raw_end();
                        pos = end;
                        while data.get(pos).is_some_and(|b| is_white(*b)) {
                            pos += 1;
                        }
                        if data.get(pos..).is_some_and(|s| s.starts_with(b"endstream")) {
                            pos += 9;
                        }
                    }
                    _ => {
                        if let Ok(outcome) = lex.value(body) {
                            pos = outcome.position().max(body);
                        }
                    }
                }
            }
            continue;
        }
        pos += 1;
    }
    dir.root = dir.root.or(catalog);
    Ok(dir)
}
