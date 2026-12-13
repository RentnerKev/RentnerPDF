//! Interactive AcroForm widgets and their inherited field properties.

mod appearance;
mod export;

use std::collections::HashSet;

use crate::geometry::{Affine, Rect};
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object};

use super::links::decode_text;
use super::{Document, Error, MAX_REGION_BYTES, clipped_rect};

const MAX_FORM_WORK: usize = 16 * 1024 * 1024;
const MAX_WIDGETS: usize = 8192;
const MAX_FIELD_DEPTH: usize = 32;
const MAX_OPTIONS: usize = 4096;
const READ_ONLY: i32 = 1;
const REQUIRED: i32 = 1 << 1;
const MULTILINE: i32 = 1 << 12;
const PASSWORD: i32 = 1 << 13;
const NO_TOGGLE_TO_OFF: i32 = 1 << 14;
const RADIO: i32 = 1 << 15;
const PUSH_BUTTON: i32 = 1 << 16;
const COMBO: i32 = 1 << 17;
const EDIT: i32 = 1 << 18;
const FILE_SELECT: i32 = 1 << 20;
const MULTI_SELECT: i32 = 1 << 21;
const RICH_TEXT: i32 = 1 << 25;

/// A kind of editable AcroForm widget.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldType {
    /// A single- or multi-line text entry.
    Text,
    /// A checkbox.
    Checkbox,
    /// One member of a radio group.
    Radio,
    /// A combo box or list.
    Select,
}

/// A selectable item in a choice field.
#[derive(Debug)]
pub struct FieldOption {
    /// Exported value.
    pub value: String,
    /// Caption shown in the widget.
    pub label: String,
}

/// AcroForm widget metadata in unscaled viewer points.
#[derive(Debug)]
pub struct FieldRegion {
    /// Visible part of the widget's page rectangle.
    pub rect: Rect,
    /// Fully qualified field name.
    pub name: String,
    /// Widget kind.
    pub field_type: FieldType,
    /// Field value or selected export token. An unselected button has an empty value.
    pub value: String,
    /// Alternate field name intended for users.
    pub label: Option<String>,
    /// Whether edits are prohibited.
    pub read_only: bool,
    /// Whether an entry is required.
    pub required: bool,
    /// Whether a text widget accepts multiple lines.
    pub multiline: bool,
    /// Maximum entry length when supplied by the PDF.
    pub max_length: Option<usize>,
    /// Whether the text is masked on display.
    pub password: bool,
    /// This button's checked or selected token.
    pub export_value: Option<String>,
    /// Available choices.
    pub options: Vec<FieldOption>,
    /// Whether a combo box accepts custom values.
    pub editable: bool,
    /// Whether a choice field is a list box.
    pub list: bool,
    /// Whether a radio field prohibits clearing its selected button.
    pub no_toggle_to_off: bool,
}

struct Widget {
    region: FieldRegion,
    field: Dict,
    field_ref: Option<ObjRef>,
    annotation: Dict,
    annotation_ref: Option<ObjRef>,
    on_state: Option<Vec<u8>>,
    // Appearance streams use the unrotated dimensions in PDF user space.
    width: f64,
    height: f64,
}

type FieldObject = (Dict, Option<ObjRef>);

pub(super) fn collect(
    document: &Document,
    page: usize,
    transform: Affine,
    size: (f64, f64),
) -> Result<Vec<FieldRegion>, Error> {
    let Some(mut reader) = Reader::new(document)? else {
        return Ok(Vec::new());
    };
    let mut fields = Vec::new();
    reader.page(page, |mut widget| {
        let flags = widget.annotation.get::<i32>(b"F").unwrap_or(0);
        if flags & (1 | 2 | 32) == 0
            && let Some(rect) =
                clipped_rect(transform.transform_rect_bbox(widget.region.rect), size)
        {
            widget.region.rect = rect;
            widget.region.read_only |= document.is_encrypted();
            fields.push(widget.region);
        }
        Ok(())
    })?;
    Ok(fields)
}

struct Reader<'a> {
    document: &'a Document,
    remaining: usize,
    widgets: usize,
}

impl<'a> Reader<'a> {
    fn new(document: &'a Document) -> Result<Option<Self>, Error> {
        let index = document.indexed.xref();
        let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
        let Some(form) = catalog.get::<Dict>(b"AcroForm") else {
            return Ok(None);
        };
        // Dynamic XFA has its own field model; this reader handles AcroForm objects.
        if form.get_raw::<Object>(b"XFA").is_some() || form.get::<Array>(b"Fields").is_none() {
            return Ok(None);
        }
        let mut reader = Self {
            document,
            remaining: MAX_FORM_WORK,
            widgets: 0,
        };
        reader.charge(catalog.data().len().saturating_add(form.data().len()))?;
        Ok(Some(reader))
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.max(1))
            .ok_or(Error::Limit)?;
        Ok(())
    }

    fn page(
        &mut self,
        index: usize,
        mut collect: impl FnMut(Widget) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let page = self
            .document
            .indexed
            .pages()
            .get(index)
            .ok_or(Error::PageNotFound)?;
        let Some(annotations) = page.raw().get::<Array>(b"Annots") else {
            return Ok(());
        };
        self.charge(annotations.data().len())?;
        for value in annotations.raw_iter() {
            let Some((annotation, reference)) = self.dictionary(value) else {
                continue;
            };
            self.charge(annotation.data().len())?;
            if annotation.get::<Vec<u8>>(b"Subtype").as_deref() != Some(b"Widget") {
                continue;
            }
            self.widgets += 1;
            if self.widgets > MAX_WIDGETS {
                return Err(Error::Limit);
            }
            if let Some(widget) = self.widget(annotation, reference)? {
                collect(widget)?;
            }
        }
        Ok(())
    }

    fn dictionary(&self, value: MaybeRef<Object>) -> Option<FieldObject> {
        match value {
            MaybeRef::Ref(reference) => Some((
                self.document.indexed.xref().get(reference)?,
                Some(reference),
            )),
            MaybeRef::NotRef(Object::Dict(dict)) => Some((dict, None)),
            _ => None,
        }
    }

    fn lineage(
        &mut self,
        annotation: Dict,
        reference: Option<ObjRef>,
    ) -> Result<Option<Vec<FieldObject>>, Error> {
        let mut lineage = vec![(annotation, reference)];
        let mut visited = HashSet::new();
        visited.extend(reference);
        while let Some((dict, _)) = lineage.last() {
            let Some(parent) = dict.get_raw::<Object>(b"Parent") else {
                break;
            };
            if lineage.len() >= MAX_FIELD_DEPTH {
                return Err(Error::Limit);
            }
            let Some((parent, reference)) = self.dictionary(parent) else {
                return Ok(None);
            };
            if reference.is_some_and(|id| !visited.insert(id)) {
                return Ok(None);
            }
            self.charge(parent.data().len())?;
            lineage.push((parent, reference));
        }
        Ok(Some(lineage))
    }

    fn string(&mut self, value: Object) -> Result<Option<String>, Error> {
        let Object::String(value) = value else {
            return Ok(None);
        };
        if value.len() > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        self.charge(value.len())?;
        Ok(Some(decode_text(&value)))
    }

    fn options(&mut self, options: Option<Object>) -> Result<Vec<FieldOption>, Error> {
        let Some(Object::Array(options)) = options else {
            return Ok(Vec::new());
        };
        self.charge(options.data().len())?;
        let mut choices = Vec::new();
        for item in options.iter::<Object>() {
            let choice = match item {
                Object::Array(entry) => {
                    self.charge(entry.data().len())?;
                    let mut parts = entry.iter::<Object>();
                    match (parts.next(), parts.next()) {
                        (Some(value), Some(label)) => self.string(value)?.zip(self.string(label)?),
                        _ => None,
                    }
                }
                value => self.string(value)?.map(|value| (value.clone(), value)),
            };
            if let Some((value, label)) = choice {
                if choices.len() >= MAX_OPTIONS {
                    return Err(Error::Limit);
                }
                choices.push(FieldOption { value, label });
            }
        }
        Ok(choices)
    }

    fn widget(
        &mut self,
        annotation: Dict,
        annotation_ref: Option<ObjRef>,
    ) -> Result<Option<Widget>, Error> {
        let Some(raw) = annotation.get::<crate::pdf::syntax::Rect>(b"Rect") else {
            return Ok(None);
        };
        let rect = Rect::new(raw.x0, raw.y0, raw.x1, raw.y1);
        if !super::valid_rect(rect) {
            return Ok(None);
        }
        let Some(lineage) = self.lineage(annotation.clone(), annotation_ref)? else {
            return Ok(None);
        };
        let get = |key| lineage.iter().find_map(|(dict, _)| dict.get::<Object>(key));
        let int = |key| {
            lineage
                .iter()
                .find_map(|(dict, _)| dict.get::<i32>(key))
                .unwrap_or_default()
        };
        let flags = int(b"Ff");
        let field_type = match get(b"FT") {
            Some(Object::Name(kind)) => match kind.as_slice() {
                b"Tx" => FieldType::Text,
                b"Ch" => FieldType::Select,
                b"Btn" if flags & PUSH_BUTTON == 0 && flags & RADIO != 0 => FieldType::Radio,
                b"Btn" if flags & PUSH_BUTTON == 0 => FieldType::Checkbox,
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        let mut names = Vec::new();
        let mut field = None;
        for (dict, reference) in &lineage {
            if let Some(name) = dict.get::<Object>(b"T")
                && let Some(name) = self.string(name)?.filter(|name| !name.is_empty())
            {
                field.get_or_insert_with(|| (dict.clone(), *reference));
                names.push(name);
            }
        }
        let Some((field, field_ref)) = field else {
            return Ok(None);
        };
        names.reverse();
        let name = names.join(".");
        if name.len() > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        let label = match get(b"TU") {
            Some(label) => self.string(label)?,
            None => None,
        };
        let button = matches!(field_type, FieldType::Checkbox | FieldType::Radio);
        let on_state = if button {
            Some(self.on_state(&annotation)?)
        } else {
            None
        };
        let password = field_type == FieldType::Text && flags & PASSWORD != 0;
        let value = match (!password).then(|| get(b"V")).flatten() {
            Some(Object::Name(value)) if button => button_value(&self.state(value)?),
            Some(Object::Array(values)) if field_type == FieldType::Select => {
                self.charge(values.data().len())?;
                match values.iter::<Object>().next() {
                    Some(value) => self.string(value)?.unwrap_or_default(),
                    None => String::new(),
                }
            }
            Some(value) => self.string(value)?.unwrap_or_default(),
            None if button => match annotation.get::<Vec<u8>>(b"AS") {
                Some(value) => button_value(&self.state(value)?),
                None => String::new(),
            },
            _ => String::new(),
        };
        let options = if field_type == FieldType::Select {
            self.options(get(b"Opt"))?
        } else {
            Vec::new()
        };
        let read_only = flags & READ_ONLY != 0
            || password
            || (field_type == FieldType::Select && flags & MULTI_SELECT != 0)
            || (field_type == FieldType::Text && flags & (FILE_SELECT | RICH_TEXT) != 0)
            || field_ref.is_none()
            || annotation_ref.is_none();
        Ok(Some(Widget {
            region: FieldRegion {
                rect,
                name,
                field_type,
                value,
                label,
                read_only,
                required: flags & REQUIRED != 0,
                multiline: field_type == FieldType::Text && flags & MULTILINE != 0,
                max_length: (field_type == FieldType::Text)
                    .then(|| {
                        usize::try_from(int(b"MaxLen"))
                            .ok()
                            .filter(|&maximum| maximum != 0)
                    })
                    .flatten(),
                password,
                export_value: on_state.as_deref().map(button_value),
                options,
                editable: field_type == FieldType::Select
                    && flags & (COMBO | EDIT) == (COMBO | EDIT),
                list: field_type == FieldType::Select && flags & COMBO == 0,
                no_toggle_to_off: field_type == FieldType::Radio && flags & NO_TOGGLE_TO_OFF != 0,
            },
            field,
            field_ref,
            annotation,
            annotation_ref,
            on_state,
            width: rect.width(),
            height: rect.height(),
        }))
    }

    fn on_state(&mut self, widget: &Dict) -> Result<Vec<u8>, Error> {
        if let Some(normal) = widget
            .get::<Dict>(b"AP")
            .and_then(|appearance| appearance.get::<Dict>(b"N"))
        {
            self.charge(normal.data().len())?;
            if let Some(value) = widget.get::<Vec<u8>>(b"AS")
                && value != b"Off"
                && normal.keys().any(|name| name == value)
            {
                return self.state(value);
            }
            if let Some(value) = normal
                .keys()
                .find(|&name| !name.is_empty() && name != b"Off")
            {
                return self.state(value.to_vec());
            }
        }
        self.state(
            widget
                .get::<Vec<u8>>(b"AS")
                .filter(|value| value != b"Off" && !value.is_empty())
                .unwrap_or_else(|| b"Yes".to_vec()),
        )
    }

    fn state(&mut self, value: Vec<u8>) -> Result<Vec<u8>, Error> {
        if value.len() > MAX_REGION_BYTES {
            return Err(Error::Limit);
        }
        self.charge(value.len())?;
        Ok(value)
    }
}

fn button_value(state: &[u8]) -> String {
    if state == b"Off" {
        String::new()
    } else {
        String::from_utf8_lossy(state).into_owned()
    }
}
