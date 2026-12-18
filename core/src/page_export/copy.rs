//! Copies the objects a page reaches. Streams keep their encoded bytes, so
//! fonts, images and drawing operators stay what they are.
//!
//! A reference never leads out of the exported pages: other pages, their
//! annotations and fields, the bookmarks and the tag tree are no targets, and
//! entries that refer to them are left out.

use std::cell::{Cell, RefCell};

use crate::cancel::CancelToken;
use crate::error::Error;
use crate::hash::{FxHashMap, FxHashSet};
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use crate::pdf::syntax::{
    Exceeded, Meter, Page, ParseWork, Pdf, Refusal, charge_filters, decode_content,
};
use crate::pdf::writer::{Buf, Chunk, Dict as WriteDict, Name, Null, Obj, Primitive, Ref, Str};

use super::annotations::Annotation;
use super::destinations::Names;
use super::form_share::FormShare;

/// Why an export stopped.
pub(super) enum Stop {
    /// The file costs more than allowed or cannot be read safely.
    Refused(Refusal),
    Failed(Error),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

impl From<Exceeded> for Stop {
    fn from(_: Exceeded) -> Self {
        Self::Refused(Refusal::Budget)
    }
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Failed(error)
    }
}

pub(super) type Result<T> = std::result::Result<T, Stop>;

/// What all source documents of one new file have in common: its object
/// numbers and the work that may still be spent.
pub(super) struct Shared<'a> {
    next: Cell<Ref>,
    meter: RefCell<Meter>,
    cancel: &'a CancelToken,
}

impl<'a> Shared<'a> {
    pub(super) fn new(budget: u64, cancel: &'a CancelToken) -> Self {
        Self {
            next: Cell::new(Ref::new(1)),
            meter: RefCell::new(Meter::new(budget)),
            cancel,
        }
    }

    pub(super) fn allocate(&self) -> Ref {
        let id = self.next.get();
        self.next.set(id.next());
        id
    }

    /// The work that is left, in bytes.
    pub(super) fn left(&self) -> u64 {
        self.meter.borrow().left()
    }

    pub(super) fn charge(&self, work: u64) -> Result<()> {
        Ok(self.meter.borrow_mut().charge(work)?)
    }

    pub(super) fn charge_bytes(&self, bytes: usize) -> Result<()> {
        Ok(self.meter.borrow_mut().charge_bytes(bytes, 1)?)
    }
}

/// An object that has its number in the new file and is written later.
pub(super) enum Pending {
    Object(Object),
    Annotation(Annotation),
    /// A field without a widget of its own: the parent of others.
    Field(Dict),
}

/// Copies from one source document.
pub(super) struct Copier<'a> {
    pub(super) pdf: &'a Pdf,
    parse: &'a ParseWork,
    pub(super) shared: &'a Shared<'a>,
    /// The new number of every source object met so far; `None` for those
    /// that stay behind.
    targets: FxHashMap<ObjRef, Option<Ref>>,
    pending: Vec<(Ref, Pending)>,
    /// Encoded stream bytes copied so far.
    stream_bytes: usize,
    /// The index and new number of the exported pages.
    pub(super) pages: FxHashMap<ObjRef, Ref>,
    pub(super) names: Option<Names>,
    /// Retained fields and widgets.
    pub(super) fields: FxHashSet<ObjRef>,
    /// The top of the field tree of every retained widget, in page order.
    pub(super) roots: Vec<Root>,
    /// The place of these fields in the form of several documents.
    pub(super) form: Option<FormShare>,
}

/// A field without a parent.
pub(super) struct Root {
    pub(super) target: Ref,
    /// Its name, the first part of the names of all fields below it.
    pub(super) name: Option<Vec<u8>>,
}

impl<'a> Copier<'a> {
    pub(super) fn new(pdf: &'a Pdf, parse: &'a ParseWork, shared: &'a Shared<'a>) -> Self {
        // Every page is decided before something refers to one.
        let pages = pdf.pages().iter().filter_map(|page| page.raw().owner());
        Self {
            pdf,
            parse,
            shared,
            targets: pages.map(|id| (id, None)).collect(),
            pending: Vec::new(),
            stream_bytes: 0,
            pages: FxHashMap::default(),
            names: None,
            fields: FxHashSet::default(),
            roots: Vec::new(),
            form: None,
        }
    }

    pub(super) fn allocate(&self) -> Ref {
        self.shared.allocate()
    }

    /// Gives an exported page its new number.
    pub(super) fn place(&mut self, page: &Page) -> Ref {
        let target = self.allocate();
        if let Some(id) = page.raw().owner() {
            self.decide(id, Some(target));
            self.pages.insert(id, target);
        }
        target
    }

    /// The document catalog.
    pub(super) fn catalog(&mut self) -> Result<Dict> {
        let root = self.pdf.xref().root();
        let catalog = self.object(root)?.and_then(Object::into_dict);
        Ok(catalog.unwrap_or_default())
    }

    /// Reads an indirect object.
    pub(super) fn object(&mut self, id: ObjRef) -> Result<Option<Object>> {
        self.shared.charge(self.parse.lookup(id.obj_number))?;
        Ok(self.pdf.xref().get::<Object>(id))
    }

    /// The value itself, read from the file if it is a reference.
    pub(super) fn value(&mut self, value: MaybeRef<Object>) -> Result<Option<Object>> {
        match value {
            MaybeRef::Ref(id) => self.object(id),
            MaybeRef::NotRef(value) => Ok(Some(value)),
        }
    }

    /// The value under `key`, read from the file if it is a reference.
    pub(super) fn entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<Object>> {
        match dict.get_raw::<Object>(key) {
            Some(value) => self.value(value),
            None => Ok(None),
        }
    }

    pub(super) fn dict_entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<Dict>> {
        Ok(self.entry(dict, key)?.and_then(Object::into_dict))
    }

    pub(super) fn array_entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<Array>> {
        match self.entry(dict, key)? {
            Some(Object::Array(array)) => {
                self.shared.charge_bytes(array.data().len())?;
                Ok(Some(array))
            }
            _ => Ok(None),
        }
    }

    pub(super) fn name_entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(match self.entry(dict, key)? {
            Some(Object::Name(name)) => Some(name),
            _ => None,
        })
    }

    pub(super) fn integer_entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<i64>> {
        Ok(match self.entry(dict, key)? {
            Some(Object::Number(number)) => Some(number as i64),
            _ => None,
        })
    }

    pub(super) fn string_entry(&mut self, dict: &Dict, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(match self.entry(dict, key)? {
            Some(Object::String(text)) => {
                self.shared.charge_bytes(text.len())?;
                Some(text)
            }
            _ => None,
        })
    }

    /// Whether the entry under `key` is the name `expected`. Unlike
    /// [`Dict::name_eq`], this charges for an indirect one.
    pub(super) fn is_named(&mut self, dict: &Dict, key: &[u8], expected: &[u8]) -> Result<bool> {
        Ok(self.name_entry(dict, key)?.as_deref() == Some(expected))
    }

    /// Charges for references below `keys` that the parser resolves itself.
    pub(super) fn charge_lookups(&mut self, dict: &Dict, keys: &[&[u8]]) -> Result<()> {
        for id in keys.iter().filter_map(|key| dict.get_ref(key)) {
            self.shared.charge(self.parse.lookup(id.obj_number))?;
        }
        Ok(())
    }

    /// Decodes a content stream. `None` if it cannot be read.
    pub(super) fn decode(&mut self, stream: &Stream) -> Result<Option<Vec<u8>>> {
        let meter = &mut *self.shared.meter.borrow_mut();
        Ok(decode_content(stream, meter, self.parse)?)
    }

    /// The new number of an object that was already met.
    pub(super) fn known(&self, id: ObjRef) -> Option<Ref> {
        self.targets.get(&id).copied().flatten()
    }

    /// Whether the fate of an object is decided.
    pub(super) fn is_decided(&self, id: ObjRef) -> bool {
        self.targets.contains_key(&id)
    }

    /// Decides the fate of an object before anything refers to it.
    pub(super) fn decide(&mut self, id: ObjRef, target: Option<Ref>) {
        self.targets.insert(id, target);
    }

    pub(super) fn push(&mut self, target: Ref, object: Pending) {
        self.pending.push((target, object));
    }

    /// The new number of an object that a copied object refers to.
    pub(super) fn resolve(&mut self, id: ObjRef) -> Result<Option<Ref>> {
        if let Some(&target) = self.targets.get(&id) {
            return Ok(target);
        }
        let target = match self.object(id)? {
            Some(object) if self.is_copied(&object)? => {
                let target = self.allocate();
                self.push(target, Pending::Object(object));
                Some(target)
            }
            _ => None,
        };
        self.decide(id, target);
        Ok(target)
    }

    /// Whether a reference may pull an object into the new file. Retained
    /// pages, annotations and fields are decided before anything is copied,
    /// so one that turns up here belongs to the rest of the document.
    fn is_copied(&mut self, object: &Object) -> Result<bool> {
        match object {
            Object::Null => Ok(false),
            Object::Dict(dict) => {
                self.shared.charge_bytes(dict.data().len())?;
                Ok(!is_structural(dict) && self.is_live_action(dict)?)
            }
            _ => Ok(true),
        }
    }

    /// Writes everything the copied objects refer to.
    pub(super) fn finish_pending(&mut self, chunk: &mut Chunk) -> Result<()> {
        while let Some((target, object)) = self.pending.pop() {
            self.shared.cancel.check()?;
            match object {
                Pending::Object(Object::Stream(stream)) => {
                    self.write_stream(&stream, target, chunk)?;
                }
                Pending::Object(object) => self.write_object(object, chunk.indirect(target))?,
                Pending::Annotation(annotation) => {
                    self.write_annotation(&annotation, target, &mut chunk.indirect(target).dict())?;
                }
                Pending::Field(field) => {
                    self.write_field(&field, target, &mut chunk.indirect(target).dict())?;
                }
            }
        }
        Ok(())
    }

    fn write_stream(&mut self, stream: &Stream, target: Ref, chunk: &mut Chunk) -> Result<()> {
        // Streams of a sound file never overlap. Counting them once each keeps
        // a small file from growing into a large one.
        self.stream_bytes = self.stream_bytes.saturating_add(stream.raw_data().len());
        if self.stream_bytes > self.pdf.data().len() {
            return Err(Refusal::Structure("overlapping streams").into());
        }
        let dict = stream.dict();
        let resources = self.form_resources(stream)?;
        charge_filters(dict, &mut self.shared.meter.borrow_mut(), self.parse)?;
        let crypt = stream.leading_crypt();
        let mut output = chunk.stream(target, stream.raw_data());
        self.write_entries(dict, &mut output, |key| {
            !(key == b"Length"
                || belongs_to_source(key)
                || (resources.is_some() && key == b"Resources")
                || (crypt && matches!(key, b"Filter" | b"DecodeParms" | b"DP")))
        })?;
        if let Some(resources) = resources {
            let mut output = output.insert(Name(b"Resources")).dict();
            self.write_resources(&resources, &mut output)?;
        }
        if crypt {
            self.write_filters_after_crypt(dict, &mut output)?;
        }
        Ok(())
    }

    /// An unencrypted file can still name an identity `Crypt` filter first.
    /// Its place in both lists goes with it.
    fn write_filters_after_crypt(&mut self, dict: &Dict, output: &mut WriteDict) -> Result<()> {
        for (key, names) in [
            (&b"Filter"[..], &[&b"Filter"[..]][..]),
            (b"DecodeParms", &[b"DecodeParms", b"DP"]),
        ] {
            let Some(array) = names.iter().find_map(|name| dict.get::<Array>(name)) else {
                continue;
            };
            let mut items = array.raw_iter().skip(1).peekable();
            if items.peek().is_some() {
                let mut output = output.insert(Name(key)).array();
                for item in items {
                    self.write_value(item, output.push())?;
                }
            }
        }
        Ok(())
    }

    /// Writes the entries of `dict` whose key `keep` accepts. Entries that
    /// lead out of the exported pages are left out.
    pub(super) fn write_entries(
        &mut self,
        dict: &Dict,
        output: &mut WriteDict,
        keep: impl Fn(&[u8]) -> bool,
    ) -> Result<()> {
        self.shared.charge_bytes(dict.data().len())?;
        let embeds = self.embeds_files(dict)?;
        for (key, value) in dict.entries() {
            if keep(key) && !(embeds && matches!(key, b"EF" | b"RF")) {
                self.write_entry(key, value, output)?;
            }
        }
        Ok(())
    }

    /// Whether `dict` is the specification of an embedded file. Its name
    /// stays, the file does not. Resources can be called `EF` as well, but
    /// do not contain streams below the names of a file.
    fn embeds_files(&mut self, dict: &Dict) -> Result<bool> {
        let files = self.dict_entry(dict, b"EF")?;
        Ok(files.is_some_and(|files| {
            [&b"F"[..], b"UF", b"DOS", b"Mac", b"Unix"]
                .iter()
                .any(|key| files.get_ref(key).is_some())
        }))
    }

    /// Copies single entries of `dict` where they exist.
    pub(super) fn write_keys(
        &mut self,
        dict: &Dict,
        keys: &[&[u8]],
        output: &mut WriteDict,
    ) -> Result<()> {
        for key in keys {
            if let Some(value) = dict.get_raw::<Object>(key) {
                self.write_entry(key, value, output)?;
            }
        }
        Ok(())
    }

    pub(super) fn write_entry(
        &mut self,
        key: &[u8],
        value: MaybeRef<Object>,
        output: &mut WriteDict,
    ) -> Result<()> {
        match value {
            MaybeRef::Ref(id) => {
                if let Some(target) = self.resolve(id)? {
                    output.pair(Name(key), target);
                }
            }
            // Lists of actions, fields and annotations have no fixed places:
            // what stays behind leaves no gap.
            MaybeRef::NotRef(Object::Array(list)) if matches!(key, b"Next" | b"Fields" | b"T") => {
                self.write_list(&list, output.insert(Name(key)))?;
            }
            MaybeRef::NotRef(value) => {
                if self.is_copied(&value)? {
                    self.write_object(value, output.insert(Name(key)))?;
                }
            }
        }
        Ok(())
    }

    /// Writes an array without the items that stay behind.
    pub(super) fn write_list(&mut self, list: &Array, output: Obj<'_>) -> Result<()> {
        self.shared.charge_bytes(list.data().len())?;
        let mut output = output.array();
        for item in list.raw_iter() {
            match item {
                MaybeRef::Ref(id) => {
                    if let Some(target) = self.resolve(id)? {
                        output.item(target);
                    }
                }
                MaybeRef::NotRef(value) => {
                    if self.is_copied(&value)? {
                        self.write_object(value, output.push())?;
                    }
                }
            }
        }
        Ok(())
    }

    pub(super) fn write_value(&mut self, value: MaybeRef<Object>, output: Obj<'_>) -> Result<()> {
        match value {
            MaybeRef::Ref(id) => {
                match self.resolve(id)? {
                    Some(target) => output.primitive(target),
                    None => output.primitive(Null),
                }
                Ok(())
            }
            MaybeRef::NotRef(value) => self.write_object(value, output),
        }
    }

    /// Writes a direct value. The parser bounds how deep values nest, so the
    /// recursion ends after [`IMPORT_MAX_NESTING`] levels.
    ///
    /// [`IMPORT_MAX_NESTING`]: crate::pdf::syntax::IMPORT_MAX_NESTING
    pub(super) fn write_object(&mut self, object: Object, output: Obj<'_>) -> Result<()> {
        match object {
            Object::Null => output.primitive(Null),
            Object::Boolean(value) => output.primitive(value),
            Object::Number(value) => output.primitive(Number(value)),
            Object::Name(value) => output.primitive(Name(&value)),
            Object::String(value) => output.primitive(Str(&value)),
            Object::Array(array) => {
                self.shared.charge_bytes(array.data().len())?;
                let mut output = output.array();
                for item in array.raw_iter() {
                    self.write_value(item, output.push())?;
                }
            }
            Object::Dict(dict) => {
                let mut output = output.dict();
                match self.name_entry(&dict, b"S")?.as_deref() {
                    Some(b"GoTo") => self.write_go_to(&dict, &mut output)?,
                    Some(b"Hide") if self.shares_form() => {
                        self.write_hide_action(&dict, &mut output)?;
                    }
                    Some(b"ResetForm" | b"SubmitForm") if self.shares_form() => {
                        self.write_form_action(&dict, &mut output)?;
                    }
                    _ => self.write_entries(&dict, &mut output, |_| true)?,
                }
            }
            Object::Stream(_) => return Err(Refusal::DirectStream.into()),
        }
        Ok(())
    }
}

/// A number with every digit of the source.
struct Number(f64);

impl Primitive for Number {
    fn write_to(&self, out: &mut Buf) {
        // `Display` never writes an exponent, which PDF numbers do not have.
        out.token(self.0.to_string().as_bytes());
    }
}

/// Entries of streams, pages and annotations that describe the source file:
/// its tags, metadata, attachments and the private data of its editor.
pub(super) fn belongs_to_source(key: &[u8]) -> bool {
    matches!(
        key,
        b"AF"
            | b"LastModified"
            | b"Metadata"
            | b"OPI"
            | b"PieceInfo"
            | b"StructParent"
            | b"StructParents"
    )
}

/// Whether a dictionary is a part of the document around the pages: a page, a
/// tag, an annotation or a form field. Fonts and resources name their glyphs
/// and images freely, `FT` for example, so a key alone proves nothing.
fn is_structural(dict: &Dict) -> bool {
    let has = |key: &[u8]| dict.get_raw::<Object>(key).is_some();
    let name = |key: &[u8]| match dict.get_raw::<Object>(key) {
        Some(MaybeRef::NotRef(Object::Name(name))) => Some(name),
        _ => None,
    };
    if let Some(kind) = name(b"Type")
        && matches!(
            &*kind,
            b"Page"
                | b"Pages"
                | b"Template"
                | b"Catalog"
                | b"Outlines"
                | b"StructTreeRoot"
                | b"StructElem"
                | b"Annot"
        )
    {
        return true;
    }
    let annotation = name(b"Subtype").is_some() && has(b"Rect");
    let field = name(b"FT").is_some() || (has(b"T") && (has(b"Kids") || has(b"Parent")));
    annotation || field
}

#[cfg(test)]
mod tests {
    use super::{Number, is_structural};
    use crate::pdf::syntax::object::Dict;
    use crate::pdf::writer::{Chunk, Ref, Settings};

    #[test]
    fn numbers_keep_their_digits() {
        for (value, text) in [
            (0.1, "0.1"),
            (-12.0, "-12"),
            (595.2756, "595.2756"),
            (123_456_789.123_456, "123456789.123456"),
            (1e21, "1000000000000000000000"),
            (0.000_000_1, "0.0000001"),
        ] {
            let mut chunk = Chunk::with_settings(Settings { pretty: false });
            chunk.indirect(Ref::new(1)).primitive(Number(value));
            assert_eq!(
                chunk.as_bytes(),
                format!("1 0 obj\n{text}\nendobj\n").as_bytes()
            );
        }
    }

    #[test]
    fn resources_and_actions_are_no_document_structure() {
        for (source, structural) in [
            (
                &b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>"[..],
                false,
            ),
            (b"<</S/URI/URI(https://example.test)>>", false),
            (b"<</Type/OCG/Name(Layer)>>", false),
            (b"<</FunctionType 2/N 1>>", false),
            (b"<</FT 4 0 R/T 5 0 R/Type 6 0 R>>", false),
            (b"<</Type/Page/Parent 2 0 R>>", true),
            (b"<</Subtype/Link/Rect[0 0 1 1]>>", true),
            (b"<</T(name)/Kids[4 0 R]>>", true),
            (b"<</FT/Tx>>", true),
        ] {
            let dict = Dict::from_bytes(source);
            assert_eq!(
                dict.as_ref().map(is_structural),
                Some(structural),
                "{}",
                String::from_utf8_lossy(source)
            );
        }
    }
}
