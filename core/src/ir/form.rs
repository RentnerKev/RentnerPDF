//! Fields of an interactive form: as a property of a view, whose place and
//! look come from the layout, or with a rectangle on a finished page.

use crate::decode::wire::{ReadError, ReadJson, Reader, read_name, wire_keyword, wire_struct};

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
    /// The name that the document sets. Only a button can do without one.
    pub(crate) fn name(&self) -> Option<&str> {
        Some(match self {
            Self::Text(field) => &field.name,
            Self::Checkbox(field) => &field.name,
            Self::Radio(field) => &field.name,
            Self::Select(field) => &field.name,
            Self::List(field) => &field.name,
            Self::Button(field) => return field.name.as_deref(),
        })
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
    /// Says what the whole group is about, for assistive technology. It
    /// applies to the group if one of its choices has it.
    pub group_label: Option<String>,
}

wire_struct!(RadioField {
    name: "name" => required,
    value: "value" => required,
    label: "label" => required,
    checked: "checked" => default,
    required: "required" => default,
    read_only: "readOnly" => default,
    group_label: "groupLabel" => optional,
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
    /// Names the button; unique in the document and without periods. Only
    /// scripts and other programs need it.
    pub name: Option<String>,
    /// The text on the button, unless a view has content of its own.
    pub label: String,
    pub action: ButtonAction,
    /// Where `submit` sends the form: an `http` or `https` address.
    pub url: Option<String>,
}

wire_struct!(ButtonField {
    name: "name" => optional,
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
    /// The number of the page, counted from 1.
    pub page: u32,
    pub rect: FormRect,
}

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
        use crate::typescript::TypeScript;
        let mut members = String::new();
        let object = "FormField";
        let page: fn(&Self) -> &u32 = |field| &field.page;
        crate::typescript::member(&mut members, (object, "page"), "page", false, page)?;
        let rect: fn(&Self) -> &FormRect = |field| &field.rect;
        crate::typescript::member(&mut members, (object, "rect"), "rect", false, rect)?;
        Ok(format!(
            "type FormField = {} & {{ {}}};",
            Field::reference(),
            members
        ))
    }
}

/// The members that `formFields` has as a list, in its order.
const POSITIONAL: &[&str] = &["type", "name", "label", "page", "rect", "value"];

impl ReadJson for FormField {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        // Its members belong to two structs: this pass reads the place, and
        // the second one the field without it.
        let is_list = reader.peek() == Some(b'[');
        let (mut kind, mut page, mut rect) = (None, None, None);
        let mut own = [0; 3];
        let mut probe = *reader;
        probe.structure(POSITIONAL, &mut |reader, member| {
            let position = reader.position();
            let is_duplicate = match member.name() {
                "type" => {
                    own[0] = position;
                    let value = read_name(reader).map_err(|error| member.locate(error))?;
                    kind.replace(value).is_some()
                }
                "page" => {
                    own[1] = position;
                    let value = reader.read().map_err(|error| member.locate(error))?;
                    page.replace(value).is_some()
                }
                "rect" => {
                    own[2] = position;
                    let value = reader.read().map_err(|error| member.locate(error))?;
                    rect.replace(value).is_some()
                }
                _ => {
                    reader
                        .skip_buffered()
                        .map_err(|error| member.locate(error))?;
                    false
                }
            };
            if is_duplicate {
                return Err(reader.duplicate_field(member.name()));
            }
            Ok(())
        })?;
        let kind = kind.ok_or_else(|| probe.missing_field("type"))?;
        if is_list && !matches!(kind, FieldType::Text | FieldType::Checkbox) {
            return Err(reader.expected("an object"));
        }
        let page = page.ok_or_else(|| probe.missing_field("page"))?;
        let rect = rect.ok_or_else(|| probe.missing_field("rect"))?;
        let field = reader.without(own, |reader| Field::read_as(&kind, reader))?;
        Ok(Self { field, page, rect })
    }
}
