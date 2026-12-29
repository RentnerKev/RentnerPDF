//! Interactive forms (AcroForm): text fields, check boxes, radio groups, lists and buttons.
//!
//! A [`FieldTree`] is the set of the fields of a document; set it with
//! [`Document::set_field_tree`](crate::pdf::Document::set_field_tree). Every field has one or more
//! widget annotations, which show it on a page: add each one with
//! [`Page::add_widget_annotation`](crate::pdf::Page::add_widget_annotation), which connects the
//! two, then push the field to the tree.
//!
//! The text of a field is drawn by the appearance stream of its widget. Use
//! [`Surface::start_variable_text`](crate::pdf::Surface::start_variable_text) and
//! [`Surface::end_variable_text`](crate::pdf::Surface::end_variable_text) around it, so that
//! viewers can regenerate the appearance when the user edits the field.

use crate::pdf::configure::ValidationError;
use crate::pdf::content::write_fill_color;
use crate::pdf::graphics_state::ExtGState;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{InnerPaint, Paint};
use crate::pdf::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::text::StandardFont;
use crate::pdf::writer::types::FieldType;
use crate::pdf::writer::writers::{Field, Form};
use crate::pdf::writer::{Content, Finish, Name, Ref, Str, TextStr};

/// The state of a button that is not selected.
pub(crate) const OFF: &str = "Off";
/// The state of a selected check box.
pub(crate) const YES: &str = "Yes";

const READ_ONLY: i32 = 1;
const REQUIRED: i32 = 1 << 1;
const MULTILINE: i32 = 1 << 12;
const PASSWORD: i32 = 1 << 13;
const NO_TOGGLE_TO_OFF: i32 = 1 << 14;
const RADIO: i32 = 1 << 15;
const PUSH_BUTTON: i32 = 1 << 16;
const COMBO: i32 = 1 << 17;
const EDIT: i32 = 1 << 18;
const MULTI_SELECT: i32 = 1 << 21;

/// The fields of a document.
#[derive(Default)]
pub struct FieldTree {
    fields: Vec<FormField>,
}

impl FieldTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a field to the document.
    pub fn push(&mut self, field: FormField) {
        self.fields.push(field);
    }
}

/// A form field.
#[derive(Debug)]
pub struct FormField {
    /// The name, which must not contain a period.
    pub name: String,
    /// The alternate name, which assistive technology reads. PDF/UA requires it.
    pub alt_name: String,
    /// Whether users cannot change the value.
    pub read_only: bool,
    /// Whether the form is only sent with a value.
    pub required: bool,
    /// What the field holds.
    pub kind: FieldKind,
    /// The object of the field, once a widget was added.
    pub(crate) identifier: Option<Ref>,
    /// The page and the index of the widget annotations of the field.
    pub(crate) annotations: Vec<(usize, usize)>,
}

/// What a field holds. The values are also those of the form when it is reset.
#[derive(Debug)]
pub enum FieldKind {
    /// A text.
    Text {
        /// The text at the beginning.
        value: String,
        /// Whether the text can have several lines.
        multiline: bool,
        /// Whether viewers hide what is typed.
        password: bool,
        /// The largest number of characters.
        max_length: Option<i32>,
        /// How the text looks.
        style: VariableText,
    },
    /// A box to tick.
    Checkbox {
        /// Whether it is ticked.
        checked: bool,
    },
    /// A group of buttons, of which one is selected.
    Radio {
        /// The state of the selected button.
        selected: Option<String>,
    },
    /// A list of options.
    Choice {
        /// The value and the text of every option.
        options: Vec<(String, String)>,
        /// The values of the selected options.
        values: Vec<String>,
        /// Whether the list opens when it is clicked.
        combo: bool,
        /// Whether a value that is not in the list can be typed.
        editable: bool,
        /// Whether several options can be selected.
        multiple: bool,
        /// How the options look.
        style: VariableText,
    },
    /// A button without a value.
    Push,
}

impl FormField {
    /// A field without widgets.
    pub fn new(name: String, alt_name: String, kind: FieldKind) -> Self {
        Self {
            name,
            alt_name,
            read_only: false,
            required: false,
            kind,
            identifier: None,
            annotations: Vec::new(),
        }
    }

    fn flags(&self) -> i32 {
        let set = |condition: bool, flag: i32| if condition { flag } else { 0 };
        let kind = match &self.kind {
            FieldKind::Text {
                multiline,
                password,
                ..
            } => set(*multiline, MULTILINE) | set(*password, PASSWORD),
            FieldKind::Checkbox { .. } => 0,
            FieldKind::Radio { .. } => RADIO | NO_TOGGLE_TO_OFF,
            FieldKind::Choice {
                combo,
                editable,
                multiple,
                ..
            } => set(*combo, COMBO) | set(*editable, EDIT) | set(*multiple, MULTI_SELECT),
            FieldKind::Push => PUSH_BUTTON,
        };
        kind | set(self.read_only, READ_ONLY) | set(self.required, REQUIRED)
    }

    /// Registers the font and the color of the text that the user types.
    fn default_appearance(
        &self,
        ser: &mut Serializer,
        resources: &mut ResourceDictionaryBuilder,
    ) -> Option<Vec<u8>> {
        match &self.kind {
            FieldKind::Text { style, .. } | FieldKind::Choice { style, .. } => {
                Some(style.appearance.serialize(ser, resources))
            }
            FieldKind::Checkbox { .. } | FieldKind::Radio { .. } | FieldKind::Push => None,
        }
    }

    fn serialize(&self, ser: &mut Serializer, appearance: Option<&[u8]>) -> Ref {
        let root = self.identifier.unwrap_or_else(|| ser.new_ref());
        if self.alt_name.is_empty() {
            ser.register_validation_error(ValidationError::MissingFieldAltName(None));
        }
        let children: Vec<Ref> = self
            .annotations
            .iter()
            .filter_map(|&(page, index)| {
                ser.page_infos
                    .get(page)
                    .and_then(|page| page.annotations.get(index))
                    .map(|annotation| annotation.reference)
            })
            .collect();

        let mut chunk = ser.new_chunk();
        let mut field = chunk.form_field(root);
        field
            .partial_name(TextStr(&self.name))
            .field_flags(self.flags())
            .alternate_name(TextStr(&self.alt_name));
        self.kind.serialize(&mut field);
        if let Some(appearance) = appearance {
            field.vartext_default_appearance(Str(appearance));
        }
        if !children.is_empty() {
            field.children(children);
        }
        field.finish();
        ser.chunk(Section::Fields).extend(&chunk);
        root
    }
}

impl FieldKind {
    fn serialize(&self, field: &mut Field<'_>) {
        match self {
            Self::Text {
                value,
                max_length,
                style,
                ..
            } => {
                field
                    .field_type(FieldType::Text)
                    .text_value(TextStr(value))
                    .text_default_value(TextStr(value));
                if let Some(length) = *max_length {
                    field.max_length(length);
                }
                style.write_alignment(field);
            }
            Self::Checkbox { checked } => {
                let state = Name(if *checked { YES } else { OFF }.as_bytes());
                field
                    .field_type(FieldType::Button)
                    .button_value(state)
                    .button_default_value(state);
            }
            Self::Radio { selected } => {
                let state = Name(selected.as_deref().unwrap_or(OFF).as_bytes());
                field
                    .field_type(FieldType::Button)
                    .button_value(state)
                    .button_default_value(state);
            }
            Self::Choice {
                options,
                values,
                multiple,
                style,
                ..
            } => {
                field.field_type(FieldType::Choice);
                let mut list = field.insert(Name(b"Opt")).array();
                for (value, label) in options {
                    if value == label {
                        list.item(TextStr(label));
                    } else {
                        list.push().array().items([TextStr(value), TextStr(label)]);
                    }
                }
                list.finish();
                for key in [Name(b"V"), Name(b"DV")] {
                    match values.as_slice() {
                        [] => {}
                        [value] => {
                            field.pair(key, TextStr(value));
                        }
                        values => {
                            let values = values.iter().map(|value| TextStr(value));
                            field.insert(key).array().items(values);
                        }
                    }
                }
                if *multiple && !values.is_empty() {
                    let is_selected =
                        |(value, _): &(String, String)| values.iter().any(|other| other == value);
                    let indices = options
                        .iter()
                        .enumerate()
                        .filter(|(_, option)| is_selected(option))
                        .filter_map(|(index, _)| i32::try_from(index).ok());
                    field.insert(Name(b"I")).array().items(indices);
                }
                style.write_alignment(field);
            }
            Self::Push => {
                field.field_type(FieldType::Button);
            }
        }
    }
}

/// The text of a field that the user types.
#[derive(Debug, Clone, Default)]
pub struct VariableText {
    /// The font, size and colour.
    pub appearance: VariableAppearance,
    /// Where the lines are.
    pub alignment: Alignment,
}

impl VariableText {
    fn write_alignment(&self, field: &mut Field<'_>) {
        match self.alignment {
            Alignment::Left => {}
            Alignment::Center => {
                field.quadding(1);
            }
            Alignment::Right => {
                field.quadding(2);
            }
        }
    }
}

/// Where the lines of a field are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Alignment {
    #[default]
    /// At the left side.
    Left,
    /// In the middle.
    Center,
    /// At the right side.
    Right,
}

/// The font, size and colour of the text the user types: the default appearance string
/// of the field.
#[derive(Debug, Clone)]
pub struct VariableAppearance {
    /// The font: one of the 14 standard fonts. PDF 2.0 documents cannot use them.
    pub font: StandardFont,
    /// The font size; 0 lets the viewer choose the size so that the text fits.
    pub font_size: f32,
    /// The colour of the text, black if `None`. Only solid colours are supported; others
    /// are written as black.
    pub paint: Option<Paint>,
    /// The opacity of the text.
    pub opacity: NormalizedF32,
}

impl VariableAppearance {
    /// Writes the default appearance string and registers what it uses in the resources
    /// of the form.
    fn serialize(
        &self,
        ser: &mut Serializer,
        resources: &mut ResourceDictionaryBuilder,
    ) -> Vec<u8> {
        let font_ref = ser.register_standard_font(self.font);
        let font_name = resources.register(ResourceKind::Font, font_ref);

        let mut content = Content::with_settings(ser.chunk_settings);
        content.set_font(Name(font_name.as_bytes()), self.font_size);
        if self.opacity != NormalizedF32::ONE {
            let state = ExtGState::new().non_stroking_alpha(self.opacity);
            let object = state.register(ser);
            let name = resources.register(ResourceKind::ExtGState, object);
            content.set_parameters(Name(name.as_bytes()));
        }
        if let Some(Paint(InnerPaint::Color(color))) = &self.paint {
            // Most readers only read device colour spaces in the default appearance. That is
            // still PDF/A compliant because of the sRGB output intent.
            let space = color.color_space_prefer_device();
            write_fill_color(&mut content, ser, resources, space, color);
        }
        let buf = content.finish();
        ser.register_limits(buf.limits());
        buf.into_vec()
    }
}

impl Default for VariableAppearance {
    fn default() -> Self {
        Self {
            font: StandardFont::Helvetica,
            font_size: 0.0,
            paint: None,
            opacity: NormalizedF32::ONE,
        }
    }
}

impl Serializer {
    /// Writes the AcroForm dictionary and the fields. The fonts of the default appearances
    /// are registered, so the fonts must be written afterwards.
    pub(crate) fn serialize_forms(&mut self) -> Option<Ref> {
        let tree = self.field_tree.take()?;
        let mut resources = ResourceDictionaryBuilder::new_with_prefix("f");
        let appearances: Vec<Option<Vec<u8>>> = tree
            .fields
            .iter()
            .map(|field| field.default_appearance(self, &mut resources))
            .collect();
        let root = self.new_ref();
        let fields: Vec<Ref> = tree
            .fields
            .iter()
            .zip(&appearances)
            .map(|(field, appearance)| field.serialize(self, appearance.as_deref()))
            .collect();

        let mut chunk = self.new_chunk();
        let mut form = chunk.indirect(root).start::<Form>();
        form.fields(fields);
        resources.finish().write_to(&mut form, self);
        form.finish();
        self.chunk(Section::Forms).extend(&chunk);
        Some(root)
    }
}
