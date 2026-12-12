//! Interactive forms (AcroForm): text fields and check boxes.
//!
//! A [`FieldTree`] is the set of the fields of a document; set it with
//! [`Document::set_field_tree`](crate::pdf::Document::set_field_tree). Every field has one or more
//! widget annotations, which show it on a page: create the widget with the `new_widget` method
//! of the field and add it with [`Page::add_widget_annotation`](crate::pdf::Page::add_widget_annotation),
//! which connects the two, then push the field to the tree.
//!
//! The text of a text field is drawn by the appearance stream of its widget. Use
//! [`Surface::start_variable_text`](crate::pdf::Surface::start_variable_text) and
//! [`Surface::end_variable_text`](crate::pdf::Surface::end_variable_text) around it, so that
//! viewers can regenerate the appearance when the user edits the field.

use crate::geometry::Rect;
use crate::pdf::annotation::WidgetAnnotation;
use crate::pdf::color::Color;
use crate::pdf::configure::ValidationError;
use crate::pdf::content::write_fill_color;
use crate::pdf::graphics_state::ExtGState;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{InnerPaint, Paint};
use crate::pdf::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::text::StandardFont;
use crate::pdf::writer::types::{CheckBoxState, FieldType};
use crate::pdf::writer::writers::Form;
use crate::pdf::writer::{Content, Finish, Ref, Str, TextStr};

use self::variable_text::{VariableAppearance, VariableAppearanceData};

/// The fields of a document.
#[derive(Default)]
pub struct FieldTree {
    fields: Vec<FieldKind>,
}

impl FieldTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a text field or checkbox to the document.
    pub fn push(&mut self, field: impl Into<FieldKind>) {
        self.fields.push(field.into());
    }
}

impl FieldKind {
    fn serialize(&self, ser: &mut Serializer) -> Ref {
        match self {
            Self::Checkbox(field) => field.serialize(ser),
            Self::Text(field) => field.serialize(ser),
        }
    }

    fn prepare(&mut self, ser: &mut Serializer, resources: &mut ResourceDictionaryBuilder) {
        if let Self::Text(field) = self
            && let VariableAppearanceData::Value(appearance) = &field.kind.variable_text.appearance
        {
            let buf = appearance.serialize(ser, resources);
            field.kind.variable_text.appearance = VariableAppearanceData::Serialized(buf);
        }
    }
}

/// A field.
#[derive(Debug)]
pub enum FieldKind {
    /// A check box.
    Checkbox(FormField<kind::Checkbox>),
    /// A text field.
    Text(FormField<kind::Text>),
}

impl From<FormField<kind::Checkbox>> for FieldKind {
    fn from(value: FormField<kind::Checkbox>) -> Self {
        Self::Checkbox(value)
    }
}

impl From<FormField<kind::Text>> for FieldKind {
    fn from(value: FormField<kind::Text>) -> Self {
        Self::Text(value)
    }
}

/// A form field of kind `T`.
#[derive(Debug, Default)]
pub struct FormField<T> {
    name: String,
    alt_name: Option<String>,
    /// The object of the field, once a widget was added.
    pub(crate) identifier: Option<Ref>,
    /// The page and the index of the widget annotations of the field.
    pub(crate) annotations: Vec<(usize, usize)>,
    kind: T,
}

impl<T> FormField<T> {
    /// Sets the alternate name, which assistive technology reads. PDF/UA requires it.
    pub fn set_alt_name(&mut self, alt_name: Option<String>) {
        self.alt_name = alt_name;
    }

    /// Sets the alternate name, which assistive technology reads.
    pub fn with_alt_name(mut self, alt_name: Option<String>) -> Self {
        self.set_alt_name(alt_name);
        self
    }
}

impl FormField<kind::Checkbox> {
    /// A check box, which is checked or not. The name must not contain a period.
    pub fn checkbox(name: String, checked: bool) -> Self {
        Self {
            name,
            kind: kind::Checkbox {
                checked,
                default_checked: None,
            },
            ..Self::default()
        }
    }

    /// Sets whether the check box is checked when the form is reset.
    pub fn set_default_checked(&mut self, checked: Option<bool>) {
        self.kind.default_checked = checked;
    }

    /// Sets whether the check box is checked when the form is reset.
    pub fn with_default_checked(mut self, checked: Option<bool>) -> Self {
        self.set_default_checked(checked);
        self
    }

    /// A widget with the appearances of the unchecked and the checked state.
    pub fn new_widget(&self, rect: Rect, off: Stream, on: Stream) -> WidgetAnnotation {
        WidgetAnnotation::dual(rect, self.kind.checked, off, on)
    }
}

impl FormField<kind::Text> {
    /// A text field. The name must not contain a period.
    pub fn text(name: String) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    /// Sets the value of the field.
    pub fn set_value(&mut self, value: Option<String>) {
        self.kind.value = value;
    }

    /// Sets the value of the field.
    pub fn with_value(mut self, value: Option<String>) -> Self {
        self.set_value(value);
        self
    }

    /// Sets the value of the field when the form is reset.
    pub fn set_default_value(&mut self, value: Option<String>) {
        self.kind.default_value = value;
    }

    /// Sets the value of the field when the form is reset.
    pub fn with_default_value(mut self, value: Option<String>) -> Self {
        self.set_default_value(value);
        self
    }

    /// Sets the font, size and colour of the text the user types.
    pub fn set_appearance(&mut self, appearance: VariableAppearance) {
        self.kind.variable_text.appearance = VariableAppearanceData::Value(appearance);
    }

    /// Sets the font, size and colour of the text the user types.
    pub fn with_appearance(mut self, appearance: VariableAppearance) -> Self {
        self.set_appearance(appearance);
        self
    }

    /// A widget with the appearance of the field.
    pub fn new_widget(&self, rect: Rect, appearance: Stream) -> WidgetAnnotation {
        WidgetAnnotation::simple(rect, appearance)
    }
}

/// What a field kind writes into the field dictionary.
trait SerializableField {
    fn serialize_field(&self, field: &mut crate::pdf::writer::writers::Field<'_>);
}

#[allow(private_bounds)]
impl<T: SerializableField> FormField<T> {
    fn serialize(&self, ser: &mut Serializer) -> Ref {
        let root = self.identifier.unwrap_or_else(|| ser.new_ref());
        if self.alt_name.as_ref().is_none_or(String::is_empty) {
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
        field.partial_name(TextStr(&self.name)).field_flags(0);
        if let Some(alt_name) = &self.alt_name {
            field.alternate_name(TextStr(alt_name));
        }
        self.kind.serialize_field(&mut field);
        if !children.is_empty() {
            field.children(children);
        }
        field.finish();
        ser.chunk(Section::Fields).extend(&chunk);
        root
    }
}

/// The kinds of fields.
pub mod kind {
    use super::variable_text::VariableText;
    use super::{CheckBoxState, FieldType, SerializableField, Str, TextStr};

    /// A check box.
    #[derive(Debug, Clone, Default)]
    pub struct Checkbox {
        pub(super) checked: bool,
        pub(super) default_checked: Option<bool>,
    }

    impl SerializableField for Checkbox {
        fn serialize_field(&self, field: &mut crate::pdf::writer::writers::Field<'_>) {
            let state = |checked| {
                if checked {
                    CheckBoxState::Yes
                } else {
                    CheckBoxState::Off
                }
            };
            field
                .field_type(FieldType::Button)
                .checkbox_value(state(self.checked))
                .checkbox_default_value(state(self.default_checked.unwrap_or(false)));
        }
    }

    /// A text field.
    #[derive(Debug, Clone, Default)]
    pub struct Text {
        pub(super) variable_text: VariableText,
        pub(super) value: Option<String>,
        pub(super) default_value: Option<String>,
    }

    impl SerializableField for Text {
        fn serialize_field(&self, field: &mut crate::pdf::writer::writers::Field<'_>) {
            field.field_type(FieldType::Text);
            if let Some(value) = &self.value {
                field.text_value(TextStr(value));
            }
            if let Some(value) = &self.default_value {
                field.text_default_value(TextStr(value));
            }
            if let Some(buf) = self.variable_text.appearance.serialized() {
                field.vartext_default_appearance(Str(buf));
            }
        }
    }
}

/// The text of a field that the user types.
pub mod variable_text {
    use super::{
        Color, Content, ExtGState, InnerPaint, NormalizedF32, Paint, ResourceDictionaryBuilder,
        ResourceKind, Serializer, StandardFont, write_fill_color,
    };

    #[derive(Debug, Clone, Default)]
    pub(super) struct VariableText {
        pub(super) appearance: VariableAppearanceData,
    }

    #[derive(Debug, Clone)]
    pub(super) enum VariableAppearanceData {
        Value(VariableAppearance),
        Serialized(Vec<u8>),
    }

    impl VariableAppearanceData {
        pub(super) fn serialized(&self) -> Option<&[u8]> {
            match self {
                Self::Value(_) => None,
                Self::Serialized(buf) => Some(buf),
            }
        }
    }

    impl Default for VariableAppearanceData {
        fn default() -> Self {
            Self::Value(VariableAppearance::default())
        }
    }

    /// The font, size and colour of the text the user types: the default appearance string
    /// of the field.
    #[derive(Debug, Clone)]
    pub struct VariableAppearance {
        /// The font.
        pub font: FormFont,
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
        pub(super) fn serialize(
            &self,
            ser: &mut Serializer,
            resources: &mut ResourceDictionaryBuilder,
        ) -> Vec<u8> {
            let FormFont::Standard(font) = self.font;
            let font_ref = ser.register_standard_font(font);
            let font_name = resources.register(ResourceKind::Font, font_ref);

            let mut content = Content::with_settings(ser.chunk_settings);
            content.set_font(
                crate::pdf::writer::Name(font_name.as_bytes()),
                self.font_size,
            );
            if self.opacity != NormalizedF32::ONE {
                let state = ExtGState::new().non_stroking_alpha(self.opacity);
                let object = state.register(ser);
                let name = resources.register(ResourceKind::ExtGState, object);
                content.set_parameters(crate::pdf::writer::Name(name.as_bytes()));
            }
            if let Some(Paint(InnerPaint::Color(color))) = &self.paint {
                // Most readers only read device colour spaces in the default appearance. That is
                // still PDF/A compliant because of the sRGB output intent.
                let space = Color::color_space_prefer_device(color, ser);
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
                font: FormFont::Standard(StandardFont::Helvetica),
                font_size: 0.0,
                paint: None,
                opacity: NormalizedF32::ONE,
            }
        }
    }

    /// The font of a field.
    #[derive(Debug, Clone)]
    pub enum FormFont {
        /// One of the 14 standard fonts. PDF 2.0 documents cannot use them.
        Standard(StandardFont),
    }
}

impl Serializer {
    /// Writes the AcroForm dictionary and the fields. The fonts of the default appearances
    /// are registered, so the fonts must be written afterwards.
    pub(crate) fn serialize_forms(&mut self) -> Option<Ref> {
        let mut tree = self.field_tree.take()?;
        let mut resources = ResourceDictionaryBuilder::new_with_prefix("f");
        for node in &mut tree.fields {
            node.prepare(self, &mut resources);
        }
        let root = self.new_ref();
        let fields: Vec<Ref> = tree
            .fields
            .iter()
            .map(|node| node.serialize(self))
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
