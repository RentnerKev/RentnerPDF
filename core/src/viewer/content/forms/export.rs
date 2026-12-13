//! A bounded incremental revision for edited fields and their widget appearances.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;

use crate::pdf::syntax::object::{Dict, ObjRef, Stream, dictionary_fields};

use super::{Document, Error, FieldType, MAX_REGION_BYTES, Reader, Widget, appearance};

const MAX_EDIT_BYTES: usize = 1024 * 1024;
const MAX_EDITS: usize = 4096;
const MAX_REVISION_BYTES: usize = 16 * 1024 * 1024;

impl Document {
    /// Append a PDF revision with supplied AcroForm values and printable widget appearances.
    ///
    /// The input contains repeated little-endian 32-bit lengths and UTF-8 bytes
    /// for each field name and each value, in that order.
    pub fn filled_pdf(&self, values: &[u8]) -> Result<Vec<u8>, Error> {
        if self.is_encrypted() {
            return Err(Error::UnsupportedContent);
        }
        let edits = read_edits(values)?;
        let source = self.indexed.data();
        if edits.is_empty() {
            return Ok(source.as_ref().clone());
        }
        let Some(mut reader) = Reader::new(self)? else {
            return Err(Error::UnsupportedContent);
        };
        let mut widgets: BTreeMap<&str, Vec<Widget>> = BTreeMap::new();
        for page in 0..self.page_count() {
            reader.page(page, |widget| {
                if let Some((&name, _)) = edits.get_key_value(widget.region.name.as_str()) {
                    widgets.entry(name).or_default().push(widget);
                }
                Ok(())
            })?;
        }
        if widgets.len() != edits.len() {
            return Err(Error::UnsupportedContent);
        }
        let mut update = Update::new(self)?;
        let mut dictionaries = BTreeMap::new();
        for (name, value) in edits {
            let group = widgets.remove(name).ok_or(Error::UnsupportedContent)?;
            fill_group(&mut update, &mut dictionaries, &group, value)?;
        }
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
            field.set(b"V", name(selected));
            for widget in widgets {
                let patch = widget_patch(dictionaries, widget)?;
                let state = widget
                    .on_state
                    .as_deref()
                    .ok_or(Error::UnsupportedContent)?;
                patch.set(b"AS", name(if state == selected { state } else { b"Off" }));
                if !has_button_appearance(widget, state) {
                    let off = update.add(appearance::button(widget, false))?;
                    let on = update.add(appearance::button(widget, true))?;
                    let mut normal = format!("<< /N << /Off {} 0 R ", off.obj_number).into_bytes();
                    normal.extend(name(state));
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
                let patch = widget_patch(dictionaries, widget)?;
                let appearance = update.add(appearance::text(widget, value, choice))?;
                patch.set(
                    b"AP",
                    format!("<< /N {} 0 R >>", appearance.obj_number).into_bytes(),
                );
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
) -> Result<&'a mut DictPatch, Error> {
    let reference = widget.annotation_ref.ok_or(Error::UnsupportedContent)?;
    let patch = dictionaries
        .entry(reference)
        .or_insert_with(|| DictPatch::new(widget.annotation.clone()));
    let flags = widget.annotation.get::<i32>(b"F").unwrap_or(0);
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
        let mut result = b"<<".to_vec();
        let original = self.original.data();
        if original.len() > MAX_REVISION_BYTES {
            return Err(Error::Limit);
        }
        dictionary_fields(original, |key, span| {
            if !self.values.contains_key(key.as_ref()) {
                pair(&mut result, &key, &original[span]);
            }
        })
        .ok_or(Error::InvalidPdf)?;
        for (key, value) in self.values {
            if let Some(value) = value {
                pair(&mut result, key, &value);
            }
        }
        result.extend_from_slice(b"\n>>");
        Ok(result)
    }
}

fn pair(out: &mut Vec<u8>, key: &[u8], value: &[u8]) {
    out.push(b'\n');
    out.extend(name(key));
    out.push(b' ');
    out.extend_from_slice(value);
}

fn name(value: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut encoded = vec![b'/'];
    for &byte in value {
        if (b'!'..=b'~').contains(&byte) && !b"#%()/<>[]{}".contains(&byte) {
            encoded.push(byte);
        } else {
            encoded.extend([
                b'#',
                HEX[usize::from(byte >> 4)],
                HEX[usize::from(byte & 15)],
            ]);
        }
    }
    encoded
}

fn text(value: &str) -> Vec<u8> {
    let mut encoded = String::from("<FEFF");
    for unit in value.encode_utf16() {
        let _ = write!(encoded, "{unit:04X}");
    }
    encoded.push('>');
    encoded.into_bytes()
}

struct Update {
    objects: BTreeMap<ObjRef, Vec<u8>>,
    next: u32,
    bytes: usize,
    previous: usize,
    id: Option<Vec<u8>>,
}

impl Update {
    fn new(document: &Document) -> Result<Self, Error> {
        let source = document.indexed.data();
        let marker = source
            .windows(9)
            .rposition(|window| window == b"startxref")
            .ok_or(Error::UnsupportedContent)?;
        let previous = words(&source[marker + 9..])
            .next()
            .and_then(number::<usize>)
            .ok_or(Error::UnsupportedContent)?;
        let section = source.get(previous..marker).ok_or(Error::InvalidPdf)?;
        let trailer = if section.starts_with(b"xref") {
            let marker = section
                .windows(7)
                .position(|window| window == b"trailer")
                .ok_or(Error::InvalidPdf)?;
            let (start, _) = section[marker + 7..]
                .iter()
                .enumerate()
                .find(|(_, byte)| !space(**byte))
                .ok_or(Error::InvalidPdf)?;
            let bytes = &section[marker + 7 + start..];
            if bytes.len() > MAX_EDIT_BYTES {
                return Err(Error::Limit);
            }
            Dict::from_bytes(bytes).ok_or(Error::InvalidPdf)?
        } else {
            let mut fields = words(section);
            let id = ObjRef {
                obj_number: fields
                    .next()
                    .and_then(number::<u32>)
                    .ok_or(Error::InvalidPdf)?,
                generation: fields
                    .next()
                    .and_then(number::<i32>)
                    .ok_or(Error::InvalidPdf)?,
            };
            if fields.next() != Some(b"obj") {
                return Err(Error::InvalidPdf);
            }
            let stream = document
                .indexed
                .xref()
                .get::<Stream>(id)
                .ok_or(Error::InvalidPdf)?;
            if stream.dict().get::<Vec<u8>>(b"Type").as_deref() != Some(b"XRef") {
                return Err(Error::InvalidPdf);
            }
            stream.dict().clone()
        };
        if trailer
            .get_raw::<crate::pdf::syntax::object::Object>(b"Encrypt")
            .is_some()
        {
            return Err(Error::EncryptedPdf);
        }
        let mut id = None;
        dictionary_fields(trailer.data(), |key, span| {
            if key.as_ref() == b"ID" && span.len() <= 4096 {
                id = Some(trailer.data()[span].to_vec());
            }
        })
        .ok_or(Error::InvalidPdf)?;
        let max_live = document
            .indexed
            .xref()
            .ids_in_file_order()
            .into_iter()
            .map(|reference| reference.obj_number)
            .max()
            .unwrap_or(0);
        let size = trailer
            .get::<usize>(b"Size")
            .and_then(|size| u32::try_from(size).ok())
            .ok_or(Error::InvalidPdf)?;
        let next = size.max(max_live.checked_add(1).ok_or(Error::Limit)?);
        Ok(Self {
            objects: BTreeMap::new(),
            next,
            bytes: 0,
            previous,
            id,
        })
    }

    fn add(&mut self, body: Vec<u8>) -> Result<ObjRef, Error> {
        let reference = ObjRef {
            obj_number: self.next,
            generation: 0,
        };
        self.next = self.next.checked_add(1).ok_or(Error::Limit)?;
        self.insert(reference, body)?;
        Ok(reference)
    }

    fn insert(&mut self, reference: ObjRef, body: Vec<u8>) -> Result<(), Error> {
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
        let mut output = Vec::new();
        output
            .try_reserve_exact(source.len().saturating_add(self.bytes))
            .map_err(|_| Error::Limit)?;
        output.extend_from_slice(source);
        output.push(b'\n');
        let mut locations = Vec::new();
        for (reference, body) in self.objects {
            locations.push((reference, output.len()));
            let _ = writeln!(
                output,
                "{} {} obj",
                reference.obj_number, reference.generation
            );
            output.extend(body);
            output.extend_from_slice(b"\nendobj\n");
        }
        let xref = output.len();
        output.extend_from_slice(b"xref\n");
        for (reference, offset) in locations {
            let _ = writeln!(
                output,
                "{} 1\n{offset:010} {:05} n ",
                reference.obj_number, reference.generation
            );
        }
        let index = document.indexed.xref();
        let root = index.root();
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
            output.extend(id);
        }
        let _ = write!(output, " >>\nstartxref\n{xref}\n%%EOF\n");
        Ok(output)
    }
}

fn words(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .split(|&byte| space(byte))
        .filter(|word| !word.is_empty())
}

fn space(byte: u8) -> bool {
    matches!(byte, b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn number<T: std::str::FromStr>(bytes: &[u8]) -> Option<T> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}
