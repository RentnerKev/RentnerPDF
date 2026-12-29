//! The edited fields of a revision and their widget appearances.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;

use crate::data::Data;
use crate::pdf::syntax::object::{Dict, ObjRef, Stream};
use crate::viewer::write_pdf_name;

use super::super::revision::{DictPatch, Patches, Revision, name_bytes, text};
use super::fonts::Fonts;
use super::shaped::Shape;
#[cfg(not(target_arch = "wasm32"))]
use super::shaper::{EngineShaper, unpacked_font};
use super::{
    Document, Error, FieldRegion, FieldType, MAX_REGION_BYTES, Reader, Update, Widget, appearance,
};

const MAX_EDIT_BYTES: usize = 1024 * 1024;
const MAX_EDITS: usize = 4096;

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
        let fonts = fonts
            .into_iter()
            .map(|font| unpacked_font(font).map(Data::from))
            .collect::<Result<_, _>>()?;
        self.revised_pdf(|revision| {
            fill(
                self,
                values,
                fonts,
                fallback,
                &mut EngineShaper::default(),
                revision,
            )
        })
    }
}

/// Adds edited values, encoded as for [`Document::filled_pdf`].
pub(in crate::viewer) fn fill(
    document: &Document,
    values: &[u8],
    fonts: Vec<Data>,
    fallback: Option<Data>,
    shaper: &mut dyn Shape,
    revision: &mut Revision,
) -> Result<(), Error> {
    let edits = read_edits(values)?;
    if edits.is_empty() {
        return Ok(());
    }
    let Some(mut reader) = Reader::for_document(document)? else {
        return Err(Error::UnsupportedContent);
    };
    let mut widgets: BTreeMap<&str, Vec<Widget>> = BTreeMap::new();
    for page in 0..document.page_count() {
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
    let Revision { update, patches } = revision;
    let mut fonts = Fonts::new(
        document,
        fallback,
        fonts,
        shaper,
        widgets.values().flatten(),
    );
    for (name, value) in edits {
        let group = widgets.remove(name).ok_or(Error::UnsupportedContent)?;
        fill_group(update, patches, &mut fonts, &group, value)?;
    }
    fonts.finish(update)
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
    patches: &mut Patches,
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
    let field = patches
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
                let patch = widget_patch(patches, widget, field_ref)?;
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
            let choices = choices(region, value)?;
            let selected: Vec<_> = choices
                .iter()
                .filter_map(|&index| region.options.get(index))
                .map(|option| option.value.as_str())
                .collect();
            field.set(
                b"V",
                match selected.as_slice() {
                    [] => text(value),
                    [value] => text(value),
                    values => {
                        let values = values.iter().flat_map(|value| text(value));
                        [b"[".to_vec(), values.collect(), b"]".to_vec()].concat()
                    }
                },
            );
            if region.field_type == FieldType::Select {
                if choices.is_empty() {
                    field.remove(b"I");
                } else {
                    let indices: Vec<_> = choices.iter().map(usize::to_string).collect();
                    field.set(b"I", format!("[{}]", indices.join(" ")).into_bytes());
                }
            }
            for widget in widgets {
                let patch = widget_patch(patches, widget, field_ref)?;
                let body = appearance::text(widget, value, &choices, fonts, update)?;
                let appearance = update.add(body)?;
                let mut ap = Vec::with_capacity(28);
                let _ = write!(ap, "<< /N {} 0 R >>", appearance.obj_number);
                patch.set(b"AP", ap);
            }
        }
    }
    Ok(())
}

/// The options of a choice field that `value` selects, in their order.
fn choices(region: &FieldRegion, value: &str) -> Result<Vec<usize>, Error> {
    let position = |value: &str| {
        let mut options = region.options.iter();
        options.position(|option| option.value == value)
    };
    if region.multiple && !value.is_empty() {
        let selected: Option<BTreeSet<_>> = value.split('\n').map(position).collect();
        return Ok(selected
            .ok_or(Error::UnsupportedContent)?
            .into_iter()
            .collect());
    }
    let choice = position(value);
    if region.field_type == FieldType::Select
        && choice.is_none()
        && !value.is_empty()
        && !region.editable
    {
        return Err(Error::UnsupportedContent);
    }
    Ok(choice.into_iter().collect())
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
    patches: &'a mut Patches,
    widget: &Widget,
    field_ref: ObjRef,
) -> Result<&'a mut DictPatch, Error> {
    let reference = widget.annotation_ref.ok_or(Error::UnsupportedContent)?;
    let patch = patches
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
