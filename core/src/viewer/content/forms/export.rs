//! A bounded incremental revision for edited fields and their widget appearances.

use std::collections::BTreeMap;
use std::io::Write as _;

use crate::data::Data;
use crate::pdf::syntax::object::{Dict, ObjRef, Stream, dictionary_fields};
use crate::viewer::{UPPER_HEX, write_pdf_name};

use super::fonts::Fonts;
use super::shaped::Shape;
#[cfg(not(target_arch = "wasm32"))]
use super::shaper::EngineShaper;
use super::{Document, Error, FieldType, MAX_REGION_BYTES, Reader, Widget, appearance};

const MAX_EDIT_BYTES: usize = 1024 * 1024;
const MAX_EDITS: usize = 4096;
const MAX_REVISION_BYTES: usize = 16 * 1024 * 1024;

impl Document {
    /// Append a PDF revision with supplied AcroForm values and printable widget appearances.
    ///
    /// The input contains repeated little-endian 32-bit lengths and UTF-8 bytes
    /// for each field name and each value, in that order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn filled_pdf(&self, values: &[u8]) -> Result<Vec<u8>, Error> {
        self.filled_pdf_with_fonts(values, Vec::new())
    }

    /// [`filled_pdf`](Self::filled_pdf) with font files for characters that
    /// neither the document nor the packaged font can show, such as Arabic.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn filled_pdf_with_fonts(
        &self,
        values: &[u8],
        fonts: Vec<Vec<u8>>,
    ) -> Result<Vec<u8>, Error> {
        let fallback = Some(Data::from(
            &include_bytes!("../../../../../web/src/fonts/NotoSans-Regular.ttf")[..],
        ));
        let fonts = fonts.into_iter().map(Data::from).collect();
        self.filled_pdf_with_shaper(values, fonts, fallback, &mut EngineShaper::default())
    }

    pub(in crate::viewer) fn filled_pdf_with_shaper(
        &self,
        values: &[u8],
        fonts: Vec<Data>,
        fallback: Option<Data>,
        shaper: &mut dyn Shape,
    ) -> Result<Vec<u8>, Error> {
        if self.is_encrypted() {
            return Err(Error::UnsupportedContent);
        }
        let edits = read_edits(values)?;
        let source = self.indexed.data();
        if edits.is_empty() {
            return Ok(source.as_ref().clone());
        }
        let Some(mut reader) = Reader::for_document(self)? else {
            return Err(Error::UnsupportedContent);
        };
        let mut widgets: BTreeMap<&str, Vec<Widget>> = BTreeMap::new();
        for page in 0..self.page_count() {
            reader.page_filtered(
                page,
                |name| edits.contains_key(name),
                |widget| {
                    if let Some((&name, _)) = edits.get_key_value(widget.region.name.as_str()) {
                        widgets.entry(name).or_default().push(widget);
                    }
                    Ok(())
                },
            )?;
        }
        if widgets.len() != edits.len() {
            return Err(Error::UnsupportedContent);
        }
        let mut update = Update::new(self)?;
        let mut fonts = Fonts::new(self, fallback, fonts, shaper, widgets.values().flatten());
        let mut dictionaries = BTreeMap::new();
        for (name, value) in edits {
            let group = widgets.remove(name).ok_or(Error::UnsupportedContent)?;
            fill_group(&mut update, &mut dictionaries, &mut fonts, &group, value)?;
        }
        fonts.finish(&mut update)?;
        for (reference, patch) in dictionaries {
            update.insert(reference, patch.apply()?)?;
        }
        update.finish(self)
    }
}

fn read_edits(mut bytes: &[u8]) -> Result<BTreeMap<&str, &str>, Error> {
    fn string<'a>(input: &mut &'a [u8]) -> Result<&'a str, Error> {
        let (prefix, rest) = input.split_first_chunk::<4>().ok_or(Error::InvalidPdf)?;
        let length = u32::from_le_bytes(*prefix) as usize;
        if length > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        let (value, rest) = rest.split_at_checked(length).ok_or(Error::InvalidPdf)?;
        *input = rest;
        std::str::from_utf8(value).map_err(|_| Error::InvalidPdf)
    }
    if bytes.len() > MAX_EDIT_BYTES {
        return Err(Error::Limit);
    }
    let mut edits = BTreeMap::new();
    while !bytes.is_empty() {
        let key = string(&mut bytes)?;
        let value = string(&mut bytes)?;
        if key.is_empty() || edits.insert(key, value).is_some() {
            return Err(Error::InvalidPdf);
        }
        if edits.len() > MAX_EDITS {
            return Err(Error::Limit);
        }
    }
    Ok(edits)
}

fn fill_group(
    update: &mut Update,
    dictionaries: &mut BTreeMap<ObjRef, DictPatch>,
    fonts: &mut Fonts<'_>,
    widgets: &[Widget],
    value: &str,
) -> Result<(), Error> {
    let first = widgets.first().ok_or(Error::UnsupportedContent)?;
    let field_ref = first.field_ref.ok_or(Error::UnsupportedContent)?;
    let region = &first.region;
    if widgets.iter().any(|widget| {
        widget.region.read_only
            || widget.field_ref != Some(field_ref)
            || widget.region.field_type != region.field_type
    }) || (region.required && value.is_empty())
    {
        return Err(Error::UnsupportedContent);
    }
    if region.field_type == FieldType::Text
        && (region
            .max_length
            .is_some_and(|max| value.encode_utf16().count() > max)
            || (!region.multiline && value.contains(['\n', '\r'])))
    {
        return Err(Error::UnsupportedContent);
    }
    let field = dictionaries
        .entry(field_ref)
        .or_insert_with(|| DictPatch::new(first.field.clone()));
    match region.field_type {
        FieldType::Checkbox | FieldType::Radio => {
            let selected = if value.is_empty() {
                if region.no_toggle_to_off && !region.value.is_empty() {
                    return Err(Error::UnsupportedContent);
                }
                b"Off".as_slice()
            } else {
                widgets
                    .iter()
                    .find(|widget| widget.region.export_value.as_deref() == Some(value))
                    .and_then(|widget| widget.on_state.as_deref())
                    .ok_or(Error::UnsupportedContent)?
            };
            field.set(b"V", name_bytes(selected));
            for widget in widgets {
                let patch = widget_patch(dictionaries, widget, field_ref)?;
                let state = widget
                    .on_state
                    .as_deref()
                    .ok_or(Error::UnsupportedContent)?;
                patch.set(
                    b"AS",
                    name_bytes(if state == selected { state } else { b"Off" }),
                );
                if !has_button_appearance(widget, state) {
                    let off = update.add(appearance::button(widget, false))?;
                    let on = update.add(appearance::button(widget, true))?;
                    let mut normal = Vec::with_capacity(48 + state.len());
                    let _ = write!(normal, "<< /N << /Off {} 0 R ", off.obj_number);
                    write_pdf_name(&mut normal, state);
                    let _ = write!(normal, " {} 0 R >> >>", on.obj_number);
                    patch.set(b"AP", normal);
                }
            }
        }
        FieldType::Text | FieldType::Select => {
            field.set(b"V", text(value));
            let choice = region
                .options
                .iter()
                .position(|option| option.value == value);
            if region.field_type == FieldType::Select {
                if choice.is_none() && !value.is_empty() && !region.editable {
                    return Err(Error::UnsupportedContent);
                }
                match choice {
                    Some(index) => field.set(b"I", format!("[{index}]").into_bytes()),
                    None => field.remove(b"I"),
                }
            }
            for widget in widgets {
                let patch = widget_patch(dictionaries, widget, field_ref)?;
                let body = appearance::text(widget, value, choice, fonts, update)?;
                let appearance = update.add(body)?;
                let mut ap = Vec::with_capacity(28);
                let _ = write!(ap, "<< /N {} 0 R >>", appearance.obj_number);
                patch.set(b"AP", ap);
            }
        }
    }
    Ok(())
}

fn has_button_appearance(widget: &Widget, on: &[u8]) -> bool {
    widget
        .annotation
        .get::<Dict>(b"AP")
        .and_then(|appearance| appearance.get::<Dict>(b"N"))
        .is_some_and(|states| {
            states.get::<Stream>(b"Off").is_some() && states.get::<Stream>(on).is_some()
        })
}

fn widget_patch<'a>(
    dictionaries: &'a mut BTreeMap<ObjRef, DictPatch>,
    widget: &Widget,
    field_ref: ObjRef,
) -> Result<&'a mut DictPatch, Error> {
    let reference = widget.annotation_ref.ok_or(Error::UnsupportedContent)?;
    let patch = dictionaries
        .entry(reference)
        .or_insert_with(|| DictPatch::new(widget.annotation.clone()));
    if reference != field_ref
        && widget
            .annotation
            .get_raw::<crate::pdf::syntax::object::Object>(b"V")
            .is_some()
    {
        patch.remove(b"V");
    }
    let flags = widget.annotation.get::<u32>(b"F").unwrap_or(0);
    if flags & (1 | 2 | 32) == 0 && flags & 4 == 0 {
        patch.set(b"F", (flags | 4).to_string().into_bytes());
    }
    Ok(patch)
}

struct DictPatch {
    original: Dict,
    values: BTreeMap<&'static [u8], Option<Vec<u8>>>,
}

impl DictPatch {
    fn new(original: Dict) -> Self {
        Self {
            original,
            values: BTreeMap::new(),
        }
    }

    fn set(&mut self, key: &'static [u8], value: Vec<u8>) {
        self.values.insert(key, Some(value));
    }

    fn remove(&mut self, key: &'static [u8]) {
        self.values.insert(key, None);
    }

    fn apply(self) -> Result<Vec<u8>, Error> {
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

fn name_bytes(value: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(value.len() + 1);
    write_pdf_name(&mut encoded, value);
    encoded
}

fn text(value: &str) -> Vec<u8> {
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

pub(super) struct Update {
    objects: BTreeMap<ObjRef, Vec<u8>>,
    next: u32,
    bytes: usize,
    previous: usize,
    is_xref_stream: bool,
    id: Option<Vec<u8>>,
}

impl Update {
    fn new(document: &Document) -> Result<Self, Error> {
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

    fn finish(self, document: &Document) -> Result<Vec<u8>, Error> {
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
