//! Fields of an interactive form: as a property of a view, whose place and
//! look come from the layout, or with a rectangle on a finished page.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use crate::decode::wire::{
    BufferedValue, ReadError, ReadJson, Reader, read_name, wire_keyword, wire_struct,
};

/// A field of a form.
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Text(TextField),
    Checkbox(CheckboxField),
    Radio(RadioField),
    Select(SelectField),
    List(ListField),
    Button(ButtonField),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(Field {
    Text: "type" = "text" => TextField,
    Checkbox: "type" = "checkbox" => CheckboxField,
    Radio: "type" = "radio" => RadioField,
    Select: "type" = "select" => SelectField,
    List: "type" = "list" => ListField,
    Button: "type" = "button" => ButtonField,
});

impl Field {
    pub(crate) fn name(&self) -> &str {
        match self {
            Self::Text(field) => &field.name,
            Self::Checkbox(field) => &field.name,
            Self::Radio(field) => &field.name,
            Self::Select(field) => &field.name,
            Self::List(field) => &field.name,
            Self::Button(field) => &field.name,
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Text(field) => &field.label,
            Self::Checkbox(field) => &field.label,
            Self::Radio(field) => &field.label,
            Self::Select(field) => &field.label,
            Self::List(field) => &field.label,
            Self::Button(field) => &field.label,
        }
    }
}

/// Editable text. The initial value is also the reset value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextField {
    /// Names the field in the data of the form; unique in the document and
    /// without periods.
    pub name: String,
    /// Says what to enter, for assistive technology and as a tooltip.
    pub label: String,
    pub value: String,
    /// Whether the text can have several lines.
    pub multiline: bool,
    /// Lines that the field shows if nothing else sets its height: 1, or 3
    /// with `multiline`. Only for fields in the layout.
    pub rows: Option<u32>,
    /// Whether readers show dots instead of the characters. The PDF contains
    /// the value as it is.
    pub password: bool,
    /// The most characters that can be entered.
    pub max_length: Option<u32>,
    /// Whether the form needs a value before it is submitted.
    pub required: bool,
    /// Whether readers refuse to change the value.
    pub read_only: bool,
}

wire_struct!(TextField {
    name: "name" => required,
    label: "label" => required,
    value: "value" => default,
    multiline: "multiline" => default,
    rows: "rows" => optional,
    password: "password" => default,
    max_length: "maxLength" => optional,
    required: "required" => default,
    read_only: "readOnly" => default,
});

/// A box to tick. Its initial state is also the reset state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CheckboxField {
    /// Names the field in the data of the form; unique in the document and
    /// without periods.
    pub name: String,
    /// Says what the box is about, for assistive technology and as a tooltip.
    pub label: String,
    pub checked: bool,
    /// Whether the form needs the tick before it is submitted.
    pub required: bool,
    /// Whether readers refuse to change the box.
    pub read_only: bool,
}

wire_struct!(CheckboxField {
    name: "name" => required,
    label: "label" => required,
    checked: "checked" => default,
    required: "required" => default,
    read_only: "readOnly" => default,
});

/// One choice of a group, in which only one can be selected.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RadioField {
    /// Names the group in the data of the form. All choices of a group have
    /// the same name.
    pub name: String,
    /// The value of the group while this choice is selected; unique in the
    /// group.
    pub value: String,
    /// Says what this choice is, for assistive technology and as a tooltip.
    pub label: String,
    pub checked: bool,
    /// Whether the form needs a choice before it is submitted. It applies to
    /// the group if one of its choices has it.
    pub required: bool,
    /// Whether readers refuse to change the group. It applies to the group if
    /// one of its choices has it.
    pub read_only: bool,
}

wire_struct!(RadioField {
    name: "name" => required,
    value: "value" => required,
    label: "label" => required,
    checked: "checked" => default,
    required: "required" => default,
    read_only: "readOnly" => default,
});

/// One choice of a list, which opens when it is clicked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectField {
    /// Names the field in the data of the form; unique in the document and
    /// without periods.
    pub name: String,
    /// Says what to choose, for assistive technology and as a tooltip.
    pub label: String,
    pub options: Vec<FieldOption>,
    /// The value of the option that is selected at first.
    pub value: Option<String>,
    /// Whether a value that is not in the list can be entered.
    pub editable: bool,
    /// Whether the form needs a value before it is submitted.
    pub required: bool,
    /// Whether readers refuse to change the value.
    pub read_only: bool,
}

wire_struct!(SelectField {
    name: "name" => required,
    label: "label" => required,
    options: "options" => required,
    value: "value" => optional,
    editable: "editable" => default,
    required: "required" => default,
    read_only: "readOnly" => default,
});

/// A list that shows several options at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListField {
    /// Names the field in the data of the form; unique in the document and
    /// without periods.
    pub name: String,
    /// Says what to choose, for assistive technology and as a tooltip.
    pub label: String,
    pub options: Vec<FieldOption>,
    /// The values of the options that are selected at first.
    pub values: Vec<String>,
    /// Whether several options can be selected.
    pub multiple: bool,
    /// Options that the field shows if nothing else sets its height: up to 4.
    /// Only for fields in the layout.
    pub rows: Option<u32>,
    /// Whether the form needs a choice before it is submitted.
    pub required: bool,
    /// Whether readers refuse to change the selection.
    pub read_only: bool,
}

wire_struct!(ListField {
    name: "name" => required,
    label: "label" => required,
    options: "options" => required,
    values: "values" => default,
    multiple: "multiple" => default,
    rows: "rows" => optional,
    required: "required" => default,
    read_only: "readOnly" => default,
});

/// A button that does something with the form.
#[derive(Debug, Clone, PartialEq)]
pub struct ButtonField {
    /// Names the button; unique in the document and without periods.
    pub name: String,
    /// The text on the button, unless a view has content of its own.
    pub label: String,
    pub action: ButtonAction,
    /// Where `submit` sends the form: an `http` or `https` address.
    pub url: Option<String>,
}

wire_struct!(ButtonField {
    name: "name" => required,
    label: "label" => required,
    action: "action" => required,
    url: "url" => optional,
});

/// What a button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    /// Sets all fields to their initial values.
    Reset,
    /// Sends the values to an address, like an HTML form with `POST`.
    Submit,
}

wire_keyword!(ButtonAction {
    "reset" => Reset,
    "submit" => Submit,
});

/// An option of a list: a value, or a value with the text to show for it.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldOption {
    Value(String),
    Labeled(LabeledOption),
}

#[cfg(feature = "typescript")]
crate::typescript::union_type!(FieldOption { Value, Labeled });

impl FieldOption {
    pub(crate) fn value(&self) -> &str {
        match self {
            Self::Value(value) => value,
            Self::Labeled(option) => &option.value,
        }
    }

    pub(crate) fn label(&self) -> &str {
        match self {
            Self::Value(value) => value,
            Self::Labeled(option) => &option.label,
        }
    }
}

impl ReadJson for FieldOption {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        match reader.peek() {
            Some(b'"') => reader.read().map(Self::Value),
            Some(b'{') => reader.read().map(Self::Labeled),
            _ => Err(reader.expected("a string or an object with `value` and `label`")),
        }
    }
}

/// An option with a text of its own.
#[derive(Debug, Clone, PartialEq)]
pub struct LabeledOption {
    /// The value in the data of the form.
    pub value: String,
    /// The text that readers show.
    pub label: String,
}

wire_struct!(LabeledOption {
    value: "value" => required,
    label: "label" => required,
});

enum FieldType {
    Text,
    Checkbox,
    Radio,
    Select,
    List,
    Button,
}

wire_keyword!(FieldType {
    "text" => Text,
    "checkbox" => Checkbox,
    "radio" => Radio,
    "select" => Select,
    "list" => List,
    "button" => Button,
});

/// The member that tells the fields of `formFields` apart.
struct FieldTag {
    kind: FieldType,
}

wire_struct!(FieldTag { kind: "type" => required });

impl Field {
    fn read_as(kind: &FieldType, payload: &mut Reader<'_>) -> Result<Self, ReadError> {
        Ok(match kind {
            FieldType::Text => Self::Text(payload.read()?),
            FieldType::Checkbox => Self::Checkbox(payload.read()?),
            FieldType::Radio => Self::Radio(payload.read()?),
            FieldType::Select => Self::Select(payload.read()?),
            FieldType::List => Self::List(payload.read()?),
            FieldType::Button => Self::Button(payload.read()?),
        })
    }
}

impl ReadJson for Field {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        super::tagged::read(reader, "type", |kind: FieldType, payload| {
            Self::read_as(&kind, payload)
        })
    }
}

/// A field with its place on a page of the finished document.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    pub field: Field,
    pub page: u32,
    pub rect: FormRect,
}

/// Where a field is on the finished document.
struct FieldPlace {
    /// The number of the page, counted from 1.
    page: u32,
    rect: FormRect,
}

wire_struct!(FieldPlace {
    page: "page" => required,
    rect: "rect" => required,
});

/// Rectangle in PDF points measured from the top left of the physical page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FormRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

wire_struct!(FormRect {
    x: "x" => required,
    y: "y" => required,
    width: "width" => required,
    height: "height" => required,
});

/// The members of a field and its place are in one object.
#[cfg(feature = "typescript")]
impl crate::typescript::TypeScript for FormField {
    fn reference() -> String {
        "FormField".to_owned()
    }
}

#[cfg(feature = "typescript")]
impl crate::typescript::Declaration for FormField {
    fn declaration() -> Result<String, String> {
        use crate::typescript::{Object, TypeScript};
        Ok(format!(
            "type FormField = {} & {{ {}}};",
            Field::reference(),
            FieldPlace::members()?
        ))
    }
}

/// The names of the members that `formFields` had as a list, in its order.
fn positional_name(kind: &FieldType, index: usize) -> Option<&'static str> {
    let own = match kind {
        FieldType::Text => "value",
        FieldType::Checkbox => "checked",
        _ => return None,
    };
    ["type", "name", "label", "page", "rect", own]
        .get(index)
        .copied()
}

impl ReadJson for FormField {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        // Its members belong to two structs, so they are sorted first.
        // Errors in them point at the list with the field.
        let mut members = if reader.peek() == Some(b'[') {
            positional_members(reader)?
        } else {
            named_members(reader)?
        };
        let Some(kind) = members.remove("type") else {
            return Err(reader.error("missing field `type`").at_aggregate(true));
        };
        let kind = Members::from([(Cow::Borrowed("type"), kind)]);
        let FieldTag { kind } = read_members(&kind, |payload| payload.read())?;
        let mut place = Members::new();
        for name in ["page", "rect"] {
            if let Some(value) = members.remove(name) {
                place.insert(Cow::Borrowed(name), value);
            }
        }
        let place: FieldPlace = read_members(&place, |payload| payload.read())?;
        let field = read_members(&members, |payload| Field::read_as(&kind, payload))?;
        Ok(Self {
            field,
            page: place.page,
            rect: place.rect,
        })
    }
}

type Members<'a> = BTreeMap<Cow<'a, str>, BufferedValue<'a>>;

/// Reads `payload` from `members` as from an object.
fn read_members<T>(
    members: &Members<'_>,
    payload: impl FnOnce(&mut Reader<'_>) -> Result<T, ReadError>,
) -> Result<T, ReadError> {
    let mut text = String::new();
    BufferedValue::write_object(members, &mut text);
    payload(&mut Reader::new(text.as_bytes())).map_err(|error| error.at_aggregate(true))
}

fn named_members<'a>(reader: &mut Reader<'a>) -> Result<Members<'a>, ReadError> {
    reader.object(|reader| {
        let mut members = Members::new();
        while let Some(name) = reader.next_field()? {
            let value = reader
                .buffered_value()
                .map_err(|error| error.at_aggregate(true))?;
            match members.entry(name) {
                Entry::Vacant(entry) => {
                    entry.insert(value);
                }
                Entry::Occupied(entry) => {
                    return Err(reader.duplicate_field(entry.key()).at_aggregate(true));
                }
            }
        }
        Ok(members)
    })
}

/// The members of a field that is written as a list: its type, name, label,
/// page, rectangle and value.
fn positional_members<'a>(reader: &mut Reader<'a>) -> Result<Members<'a>, ReadError> {
    let kind = {
        let mut probe = *reader;
        probe.array(|probe| {
            if !probe.next_item()? {
                return Err(probe.error("missing field `type`").at_aggregate(true));
            }
            let kind = read_name::<FieldType>(probe).map_err(|error| error.at_aggregate(true))?;
            while probe.next_item()? {
                probe.skip_buffered()?;
            }
            Ok(kind)
        })?
    };
    reader.array(|reader| {
        let mut members = Members::new();
        while reader.next_item()? {
            let value = reader
                .buffered_value()
                .map_err(|error| error.at_aggregate(true))?;
            let Some(name) = positional_name(&kind, members.len()) else {
                return Err(reader.error("too many values").at_aggregate(true));
            };
            members.insert(Cow::Borrowed(name), value);
        }
        Ok(members)
    })
}
