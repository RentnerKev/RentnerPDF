//! Interactive AcroForm widgets and their inherited field properties.

mod appearance;
pub(in crate::viewer) mod export;
mod fonts;
#[cfg(any(target_arch = "wasm32", test))]
pub(in crate::viewer) mod relay;
pub(super) mod shaped;
#[cfg(any(not(target_arch = "wasm32"), rentnerpdf_layout_viewer))]
pub(in crate::viewer) mod shaper;

use crate::geometry::{Affine, Rect};
use crate::hash::FxHashMap;
use crate::pdf::syntax::decode_text;
use crate::pdf::syntax::object::{Array, Dict, MaybeRef, ObjRef, Object};

use super::revision::Update;
use super::{Document, Error, MAX_REGION_BYTES, clipped_rect};
use appearance::TextStyle;

const MAX_FORM_WORK: usize = 16 * 1024 * 1024;
const MAX_WIDGETS: usize = 8192;
const MAX_FIELD_DEPTH: usize = 32;
const MAX_OPTIONS: usize = 4096;
const READ_ONLY: u32 = 1;
const REQUIRED: u32 = 1 << 1;
const MULTILINE: u32 = 1 << 12;
const PASSWORD: u32 = 1 << 13;
const NO_TOGGLE_TO_OFF: u32 = 1 << 14;
const RADIO: u32 = 1 << 15;
const PUSH_BUTTON: u32 = 1 << 16;
const COMBO: u32 = 1 << 17;
const EDIT: u32 = 1 << 18;
const FILE_SELECT: u32 = 1 << 20;
const MULTI_SELECT: u32 = 1 << 21;
const RICH_TEXT: u32 = 1 << 25;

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
    /// Field value or selected export token. An unselected button has an empty
    /// value, a list with several values has one per line, and a password is
    /// left out.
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
    /// Whether several choices of a list can be selected.
    pub multiple: bool,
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
    text: TextStyle,
    // Appearance streams use the unrotated dimensions in PDF user space.
    width: f64,
    height: f64,
}

type FieldObject = (Dict, Option<ObjRef>);

pub(super) struct Reader<'a> {
    document: &'a Document,
    /// The `AcroForm` with the defaults of its fields.
    form: Dict,
    remaining: usize,
    widgets: usize,
    parents: FxHashMap<ObjRef, Dict>,
}

impl<'a> Reader<'a> {
    pub(super) fn for_document(document: &'a Document) -> Result<Option<Self>, Error> {
        let index = document.indexed.xref();
        let catalog = index.get::<Dict>(index.root()).ok_or(Error::InvalidPdf)?;
        let Some(form) = catalog.get::<Dict>(b"AcroForm") else {
            return Ok(None);
        };
        // Dynamic XFA has its own field model; this reader handles AcroForm objects.
        if form.get_raw::<Object>(b"XFA").is_some() || form.get::<Array>(b"Fields").is_none() {
            return Ok(None);
        }
        let bytes = catalog.data().len().saturating_add(form.data().len());
        let mut reader = Self {
            document,
            form,
            remaining: MAX_FORM_WORK,
            widgets: 0,
            parents: FxHashMap::default(),
        };
        reader.charge(bytes)?;
        Ok(Some(reader))
    }

    pub(super) fn charge(&mut self, bytes: usize) -> Result<(), Error> {
        self.remaining = self
            .remaining
            .checked_sub(bytes.max(1))
            .ok_or(Error::Limit)?;
        Ok(())
    }

    pub(super) fn collect_annotation(
        &mut self,
        annotation: Dict,
        reference: Option<ObjRef>,
        transform: Affine,
        size: (f64, f64),
        fields: &mut Vec<FieldRegion>,
    ) -> Result<(), Error> {
        self.widgets += 1;
        if self.widgets > MAX_WIDGETS {
            return Err(Error::Limit);
        }
        let flags = annotation.get::<u32>(b"F").unwrap_or(0);
        if flags & (1 | 2 | 32) != 0 {
            return Ok(());
        }
        if let Some(mut widget) = self.widget(annotation, reference, true, None)?
            && let Some(rect) =
                clipped_rect(transform.transform_rect_bbox(widget.region.rect), size)
        {
            widget.region.rect = rect;
            widget.region.read_only |= self.document.is_encrypted();
            fields.push(widget.region);
        }
        Ok(())
    }

    fn page_filtered(
        &mut self,
        index: usize,
        mut keep: impl FnMut(&str) -> bool,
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
            if !annotation.name_eq(b"Subtype", b"Widget") {
                continue;
            }
            self.widgets += 1;
            if self.widgets > MAX_WIDGETS {
                return Err(Error::Limit);
            }
            if let Some(widget) = self.widget(annotation, reference, false, Some(&mut keep))? {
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

    fn parent_dictionary(&mut self, value: MaybeRef<Object>) -> Option<FieldObject> {
        match value {
            MaybeRef::Ref(reference) => {
                if let Some(cached) = self.parents.get(&reference) {
                    return Some((cached.clone(), Some(reference)));
                }
                let dict = self.document.indexed.xref().get::<Dict>(reference)?;
                self.parents.insert(reference, dict.clone());
                Some((dict, Some(reference)))
            }
            MaybeRef::NotRef(Object::Dict(dict)) => Some((dict, None)),
            _ => None,
        }
    }

    fn lineage(
        &mut self,
        annotation: Dict,
        reference: Option<ObjRef>,
    ) -> Result<Option<Vec<FieldObject>>, Error> {
        let mut lineage = Vec::with_capacity(4);
        lineage.push((annotation, reference));
        while let Some((dict, _)) = lineage.last() {
            let Some(parent) = dict.get_raw::<Object>(b"Parent") else {
                break;
            };
            if lineage.len() >= MAX_FIELD_DEPTH {
                return Err(Error::Limit);
            }
            let Some((parent, parent_ref)) = self.parent_dictionary(parent) else {
                return Ok(None);
            };
            if parent_ref.is_some() && lineage.iter().any(|(_, existing)| *existing == parent_ref) {
                return Ok(None);
            }
            self.charge(parent.data().len())?;
            lineage.push((parent, parent_ref));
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
        include_label: bool,
        filter: Option<&mut dyn FnMut(&str) -> bool>,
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
        let flags = lineage
            .iter()
            .find_map(|(dict, _)| dict.get::<u32>(b"Ff"))
            .unwrap_or(0);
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
        if let Some(keep) = filter
            && !keep(&name)
        {
            return Ok(None);
        }
        let label = if include_label {
            match get(b"TU") {
                Some(label) => self.string(label)?,
                None => None,
            }
        } else {
            None
        };
        let button = matches!(field_type, FieldType::Checkbox | FieldType::Radio);
        let appearance_state = if button {
            annotation.get::<Vec<u8>>(b"AS")
        } else {
            None
        };
        let on_state = if button {
            Some(self.on_state(&annotation, appearance_state.as_deref())?)
        } else {
            None
        };
        let password = field_type == FieldType::Text && flags & PASSWORD != 0;
        let list = field_type == FieldType::Select && flags & COMBO == 0;
        let multiple = list && flags & MULTI_SELECT != 0;
        let value = match (!password).then(|| get(b"V")).flatten() {
            Some(Object::Name(value)) if button => button_value(&self.state(value)?),
            Some(Object::Array(values)) if field_type == FieldType::Select => {
                self.charge(values.data().len())?;
                let limit = if multiple { MAX_OPTIONS } else { 1 };
                let mut selected = Vec::new();
                for value in values.iter::<Object>().take(limit) {
                    selected.extend(self.string(value)?);
                }
                selected.join("\n")
            }
            Some(value) => self.string(value)?.unwrap_or_default(),
            None if button => match appearance_state {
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
            // The value of such a list has one line per option, so one with a line
            // break or without any text could be another selection.
            || (multiple
                && options
                    .iter()
                    .any(|option| option.value.is_empty() || option.value.contains('\n')))
            || (field_type == FieldType::Text && flags & (FILE_SELECT | RICH_TEXT) != 0)
            || field_ref.is_none()
            || annotation_ref.is_none();
        let max_length = (field_type == FieldType::Text)
            .then(|| {
                lineage
                    .iter()
                    .find_map(|(dict, _)| dict.get::<usize>(b"MaxLen"))
                    .filter(|&maximum| maximum != 0)
            })
            .flatten();
        // Only the appearance of a new value needs the style.
        let text = if include_label || button {
            TextStyle::default()
        } else {
            let own = |key| get(key).or_else(|| self.form.get::<Object>(key));
            TextStyle::new(own(b"DA"), own(b"Q"))
        };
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
                max_length,
                password,
                export_value: on_state.as_deref().map(button_value),
                options,
                editable: field_type == FieldType::Select
                    && flags & (COMBO | EDIT) == (COMBO | EDIT),
                list,
                multiple,
                no_toggle_to_off: field_type == FieldType::Radio && flags & NO_TOGGLE_TO_OFF != 0,
            },
            field,
            field_ref,
            annotation,
            annotation_ref,
            on_state,
            text,
            width: rect.width(),
            height: rect.height(),
        }))
    }

    fn on_state(
        &mut self,
        widget: &Dict,
        appearance_state: Option<&[u8]>,
    ) -> Result<Vec<u8>, Error> {
        if let Some(appearance) = widget.get::<Dict>(b"AP") {
            self.charge(appearance.data().len())?;
            if let Some(normal) = appearance.get::<Dict>(b"N") {
                self.charge(normal.data().len())?;
                if let Some(value) = appearance_state
                    && !value.is_empty()
                    && value != b"Off"
                    && normal.keys().any(|name| name == value)
                {
                    return self.state(value.to_vec());
                }
                if let Some(value) = normal
                    .keys()
                    .find(|&name| !name.is_empty() && name != b"Off")
                {
                    return self.state(value.to_vec());
                }
            }
        }
        self.state(
            appearance_state
                .filter(|value| !value.is_empty() && *value != b"Off")
                .map_or_else(|| b"Yes".to_vec(), <[u8]>::to_vec),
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
