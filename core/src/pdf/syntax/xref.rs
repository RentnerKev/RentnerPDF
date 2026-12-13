//! Cross-reference revisions and the byte ranges they select. Free entries
//! hide earlier generations. Members of an object stream share its decoded buffer.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::sync::Arc;

use super::lexer::{Span, is_regular, is_white, starts_object_number};
use super::object::{
    Array, Bytes, Context, Dict, FromObject, MaybeRef, ObjRef, Object, Stream, identifier, parse,
};

// A dedicated viewer instance runs one synchronous operation at a time.
// The host can retry it with an expanded index if an HTTP range was absent.
// Never return a frame or metadata from a partial file after such a miss.
#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm)
))]
thread_local! {
    static MISSING: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(all(
    feature = "viewer",
    target_arch = "wasm32",
    target_os = "unknown",
    not(rentnerpdf_wasm)
))]
pub(crate) fn take_missing() -> u32 {
    MISSING.replace(0)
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

#[derive(Default)]
struct Directory {
    entries: BTreeMap<u32, Entry>,
    root: Option<ObjRef>,
    info: Option<ObjRef>,
    // Object streams discovered while reconstructing a broken cross-reference.
    containers: BTreeSet<ObjRef>,
}

/// Resolves file objects and members of compressed object streams by number and generation.
pub struct Index {
    source: Arc<Vec<u8>>,
    objects: BTreeMap<ObjRef, Location>,
    root: ObjRef,
    info: Option<ObjRef>,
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
                Err(LoadPdfError::Invalid) => {}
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
        let file = Bytes::new(source.clone());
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
            source,
            objects,
            root: directory.root.ok_or(LoadPdfError::Invalid)?,
            info: directory.info,
        });
        let (encryption, encryption_ref) = match encryption {
            MaybeRef::Ref(id) => (
                index.get::<Dict>(id).ok_or(LoadPdfError::Invalid)?,
                Some(id),
            ),
            MaybeRef::NotRef(Object::Dict(dict)) => (dict, None),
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

    fn build(source: Arc<Vec<u8>>, dir: Directory) -> Result<Arc<Self>, LoadPdfError> {
        let root = dir.root.ok_or(LoadPdfError::Invalid)?;
        let mut objects = BTreeMap::new();
        let mut members = BTreeMap::<u32, Vec<(u32, usize)>>::new();
        for (&number, &entry) in &dir.entries {
            match entry {
                Entry::Free => {}
                Entry::File { offset, generation } => {
                    let (id, location) = file_location(&source, number, offset, generation)?;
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
        });
        let mut packed = Vec::new();
        for (number, requests) in members {
            let id = ObjRef {
                obj_number: number,
                generation: 0,
            };
            if let Some(Members { header, items }) = index.unpack(id) {
                for (number, slot) in requests {
                    if let Some(Some((actual, bytes))) = items.get(slot)
                        && *actual == number
                    {
                        packed.push((
                            ObjRef {
                                obj_number: number,
                                generation: 0,
                            },
                            Location::Packed {
                                header,
                                bytes: bytes.clone(),
                            },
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
        let decoded = Bytes::new(Arc::new(stream.decoded()?));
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
    pub(super) fn source(&self) -> &Arc<Vec<u8>> {
        &self.source
    }
    /// Returns the number of indexed objects.
    pub fn len(&self) -> usize {
        self.objects.len()
    }
    /// Returns whether the document index contains any objects.
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }

    fn location(&self, id: ObjRef) -> Option<&Location> {
        let location = self.objects.get(&id);
        #[cfg(all(
            feature = "viewer",
            target_arch = "wasm32",
            target_os = "unknown",
            not(rentnerpdf_wasm)
        ))]
        if location.is_none() && MISSING.get() == 0 {
            MISSING.set(id.obj_number);
        }
        location
    }

    /// The indexed object starts here. File objects include the following bytes
    /// so the typed reader may honor indirect lengths and the endstream marker.
    pub fn body(&self, id: ObjRef) -> Option<&[u8]> {
        match self.location(id)? {
            Location::File { body, .. } => self.source.get(*body..),
            Location::Packed { bytes, .. } => Some(bytes.data()),
        }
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
            Location::File { body, .. } => Bytes::new(self.source.clone()).tail(*body)?,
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
        let data = self.body(id)?;
        let (value, end) = uint(data, 0)?;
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
    let (id, body) = identifier(source, offset, b"obj").ok_or(LoadPdfError::Invalid)?;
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
    while visited.insert(offset) {
        let data = file.data();
        let (mut entries, trailer) = if data.get(offset..).is_some_and(|s| s.starts_with(b"xref")) {
            table(file, offset).ok_or(LoadPdfError::Invalid)?
        } else {
            xref_stream(file, offset).ok_or(LoadPdfError::Invalid)?
        };
        inspect(&trailer)?;
        if let Some(hybrid) = trailer.get::<usize>(b"XRefStm")
            && visited.insert(hybrid)
        {
            let (extra, trailer) = xref_stream(file, hybrid).ok_or(LoadPdfError::Invalid)?;
            inspect(&trailer)?;
            entries.extend(extra);
        }
        for (number, entry) in entries {
            result.entries.entry(number).or_insert(entry);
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
            let integer = |bytes: &[u8]| {
                std::str::from_utf8(bytes)
                    .ok()?
                    .trim()
                    .parse::<usize>()
                    .ok()
            };
            let entry = match row[17] {
                b'n' => Entry::File {
                    offset: integer(&row[..10])?,
                    generation: integer(&row[11..16])?.try_into().ok()?,
                },
                b'f' => Entry::Free,
                _ => return None,
            };
            entries.insert(number.try_into().ok()?, entry);
            pos += 20;
        }
    }
}

fn direct_uint(value: MaybeRef<Object>) -> Option<usize> {
    let MaybeRef::NotRef(value) = value else {
        return None;
    };
    usize::from_object(value)
}

fn xref_stream(file: &Bytes, offset: usize) -> Option<Section> {
    let (_, body) = identifier(file.data(), offset, b"obj")?;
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
    Some((entries, dict.clone()))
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
