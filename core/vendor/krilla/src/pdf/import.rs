use std::collections::hash_map::Entry;

use hayro_syntax::object::dict::keys::{DECODE_PARMS, DP, FILTER, GROUP, LENGTH};
use hayro_syntax::object::{Array, Dict, MaybeRef, ObjRef, Object, Stream};
use hayro_syntax::page::{Page, Rotation};
use hayro_syntax::{Filter as ReadFilter, Pdf};
use pdf_writer::{Chunk, Dict as WriteDict, Filter, Name, Null, Obj, Rect, Ref, Settings, Str};
use rentnerpdf_deflate::encode_zlib;
use rustc_hash::FxHashMap;

use super::{import_dict_key, import_resources, PdfError, IMPORT_MAX_NESTING};

#[derive(Clone, Copy, Debug)]
pub(super) enum ImportPage {
    Page(usize),
    Form(usize),
}

pub(super) struct PageImporter<'pdf> {
    chunk: Chunk,
    references: ImportReferences<'pdf>,
    contents: FxHashMap<usize, Ref>,
    parent: Ref,
}

impl<'pdf> PageImporter<'pdf> {
    pub(super) fn new(pdf: &'pdf Pdf, settings: Settings) -> Self {
        let mut next = Ref::new(1);
        let parent = next.bump();
        Self {
            chunk: Chunk::with_settings(settings),
            references: ImportReferences {
                pdf,
                next,
                resolved: FxHashMap::default(),
                pending: Vec::new(),
            },
            contents: FxHashMap::default(),
            parent,
        }
    }

    pub(super) fn parent(&self) -> Ref {
        self.parent
    }

    pub(super) fn add(&mut self, request: ImportPage) -> Result<Ref, PdfError> {
        let index = match request {
            ImportPage::Page(index) | ImportPage::Form(index) => index,
        };
        let page = self
            .references
            .pdf
            .pages()
            .get(index)
            .ok_or(PdfError::InvalidPage(index))?;
        let target = self.references.next.bump();
        match request {
            ImportPage::Page(_) => self.add_page(page, index, target)?,
            ImportPage::Form(_) => self.add_form(page, target)?,
        }
        Ok(target)
    }

    fn add_page(&mut self, source: &Page<'_>, index: usize, target: Ref) -> Result<(), PdfError> {
        // Each page gets its own entry in the page tree. Copies share the
        // encoded content stream and any indirect resources.
        let contents = *self.contents.entry(index).or_insert_with(|| {
            let contents = self.references.next.bump();
            let bytes = encode_zlib(source.page_stream().unwrap_or_default());
            self.chunk
                .stream(contents, &bytes)
                .filter(Filter::FlateDecode);
            contents
        });
        let mut page = self.chunk.page(target);
        page.media_box(rect(source.media_box()))
            .crop_box(rect(source.crop_box()))
            .rotate(match source.rotation() {
                Rotation::None => 0,
                Rotation::Horizontal => 90,
                Rotation::Flipped => 180,
                Rotation::FlippedHorizontal => 270,
            })
            .parent(self.parent)
            .contents(contents);
        self.references.group(source, &mut page)?;
        self.references.resources(source, &mut page.resources())?;
        Ok(())
    }

    fn add_form(&mut self, source: &Page<'_>, target: Ref) -> Result<(), PdfError> {
        let bytes = encode_zlib(source.page_stream().unwrap_or_default());
        let mut form = self.chunk.form_xobject(target, &bytes);
        form.filter(Filter::FlateDecode);
        form.bbox(rect(source.crop_box()));
        form.matrix(
            source
                .initial_transform(false)
                .as_coeffs()
                .map(|value| value as f32),
        );
        self.references.resources(source, &mut form.resources())?;
        self.references.group(source, &mut form)
    }

    pub(super) fn finish(mut self) -> Result<Chunk, PdfError> {
        while let Some((id, object)) = self.references.pending.pop() {
            match object {
                Object::Stream(stream) => self.copy_stream(id, &stream)?,
                object => {
                    let output = self.chunk.indirect(id);
                    self.references.write_object(object, output, 0)?;
                }
            }
        }
        Ok(self.chunk)
    }

    fn copy_stream(&mut self, id: Ref, source: &Stream<'_>) -> Result<(), PdfError> {
        let data = source.raw_data();
        let mut output = self.chunk.stream(id, &data);
        let dict = source.dict();
        let strip_crypt = source.filters().first() == Some(&ReadFilter::Crypt);
        self.references.write_entries(dict, &mut output, 1, |key| {
            key != LENGTH
                && import_dict_key(key)
                && !(strip_crypt && matches!(key, FILTER | DECODE_PARMS | DP))
        })?;
        // Imported documents are unencrypted. A leading identity filter can
        // still be present, and its parameter slot belongs to that filter.
        if strip_crypt {
            for (key, candidates) in [(FILTER, &[FILTER][..]), (DECODE_PARMS, &[DECODE_PARMS, DP])]
            {
                if let Some(array) = candidates
                    .iter()
                    .find_map(|name| dict.get::<Array<'_>>(name))
                {
                    let items = array.raw_iter().skip(1);
                    let mut items = items.peekable();
                    if items.peek().is_some() {
                        let mut output = output.insert(Name(key)).array();
                        for item in items {
                            self.references.write_value(item, output.push(), 2)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

struct ImportReferences<'pdf> {
    pdf: &'pdf Pdf,
    next: Ref,
    resolved: FxHashMap<ObjRef, Option<Ref>>,
    pending: Vec<(Ref, Object<'pdf>)>,
}

impl ImportReferences<'_> {
    fn resolve(&mut self, reference: ObjRef) -> Option<Ref> {
        match self.resolved.entry(reference) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let target = self
                    .pdf
                    .xref()
                    .get::<Object<'_>>(reference.into())
                    .map(|object| {
                        let target = self.next.bump();
                        self.pending.push((target, object));
                        target
                    });
                *entry.insert(target)
            }
        }
    }

    fn resources(&mut self, source: &Page<'_>, output: &mut WriteDict<'_>) -> Result<(), PdfError> {
        for (key, dict) in import_resources(source.resources()) {
            if !dict.is_empty() {
                self.write_entries(dict, &mut output.insert(Name(key)).dict(), 1, |_| true)?;
            }
        }
        Ok(())
    }

    fn group(&mut self, source: &Page<'_>, output: &mut WriteDict<'_>) -> Result<(), PdfError> {
        if let Some(group) = source.raw().get_raw::<Object<'_>>(GROUP) {
            self.write_value(group, output.insert(Name(GROUP)), 0)?;
        }
        Ok(())
    }

    fn write_entries(
        &mut self,
        source: &Dict<'_>,
        output: &mut WriteDict<'_>,
        nesting: usize,
        keep: impl Fn(&[u8]) -> bool,
    ) -> Result<(), PdfError> {
        for (name, value) in source.entries() {
            if keep(name.as_ref()) {
                self.write_value(value, output.insert(Name(name.as_ref())), nesting)?;
            }
        }
        Ok(())
    }

    fn write_value(
        &mut self,
        value: MaybeRef<Object<'_>>,
        output: Obj<'_>,
        nesting: usize,
    ) -> Result<(), PdfError> {
        match value {
            MaybeRef::NotRef(value) => self.write_object(value, output, nesting),
            MaybeRef::Ref(reference) => {
                if let Some(target) = self.resolve(reference) {
                    output.primitive(target);
                } else {
                    output.primitive(Null);
                }
                Ok(())
            }
        }
    }

    fn write_object(
        &mut self,
        object: Object<'_>,
        output: Obj<'_>,
        nesting: usize,
    ) -> Result<(), PdfError> {
        match object {
            Object::Null(_) => output.primitive(Null),
            Object::Boolean(value) => output.primitive(value),
            Object::Name(name) => output.primitive(Name(name.as_ref())),
            Object::String(string) => output.primitive(Str(string.as_ref())),
            Object::Number(number) => {
                let value = number.as_f64();
                if value.fract() == 0.0 {
                    output.primitive(value as i32);
                } else if number.as_f32().is_finite() {
                    output.primitive(number.as_f32());
                } else {
                    return Err(PdfError::InvalidResource);
                }
            }
            Object::Array(array) if nesting < IMPORT_MAX_NESTING => {
                let mut output = output.array();
                for item in array.raw_iter() {
                    self.write_value(item, output.push(), nesting + 1)?;
                }
            }
            Object::Dict(dict) if nesting < IMPORT_MAX_NESTING => {
                self.write_entries(&dict, &mut output.dict(), nesting + 1, import_dict_key)?;
            }
            // Streams must be indirect. The same nesting bound is used by
            // the engine's preflight for direct dictionaries and arrays.
            Object::Stream(_) | Object::Array(_) | Object::Dict(_) => {
                return Err(PdfError::InvalidResource);
            }
        }
        Ok(())
    }
}

fn rect(source: hayro_syntax::object::Rect) -> Rect {
    Rect::new(
        source.x0 as f32,
        source.y0 as f32,
        source.x1 as f32,
        source.y1 as f32,
    )
}
