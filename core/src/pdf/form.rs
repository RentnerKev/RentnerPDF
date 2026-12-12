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
use crate::pdf::configure::{PdfVersion, ValidationError};
use crate::pdf::content::write_fill_color;
use crate::pdf::graphics_state::ExtGState;
use crate::pdf::num::NormalizedF32;
use crate::pdf::paint::{InnerPaint, Paint};
use crate::pdf::resource::{ResourceDictionaryBuilder, ResourceKind};
use crate::pdf::serialize::{Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::surface::Location;
use crate::pdf::text::StandardFont;
use crate::pdf::writer::types::{CheckBoxState, FieldFlags, FieldType, Quadding};
use crate::pdf::writer::writers::Form;
use crate::pdf::writer::{Content, Finish, Ref, Str, TextStr};

pub use self::variable_text::{FormFont, TextAlignment, VariableAppearance};

/// The fields of a document.
#[derive(Default)]
pub struct FieldTree {
    /// The top-level nodes.
    pub fields: Vec<Node>,
}

impl FieldTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a field or a group.
    pub fn push(&mut self, node: impl Into<Node>) {
        self.fields.push(node.into());
    }
}

/// A group of fields. Its name is a prefix of the names of the fields in it.
pub struct FieldGroup {
    /// The name of the group, which must not contain a period.
    pub name: String,
    /// The children of the group.
    pub fields: Vec<Node>,
}

impl FieldGroup {
    /// An empty group.
    pub fn new(name: String) -> Self {
        Self {
            name,
            fields: Vec::new(),
        }
    }

    /// Appends a field or a group.
    pub fn push(&mut self, node: impl Into<Node>) {
        self.fields.push(node.into());
    }
}

/// A node of the field tree.
// There are far more leaves than groups.
#[allow(clippy::large_enum_variant)]
pub enum Node {
    /// A group of fields.
    Group(FieldGroup),
    /// A field.
    Leaf(FieldKind),
}

impl Node {
    fn serialize(&self, ser: &mut Serializer, parent: Option<Ref>) -> Ref {
        match self {
            Self::Group(group) => {
                let reference = ser.new_ref();
                let children: Vec<Ref> = group
                    .fields
                    .iter()
                    .map(|node| node.serialize(ser, Some(reference)))
                    .collect();
                let mut chunk = ser.new_chunk();
                let mut field = chunk.form_field(reference);
                field.partial_name(TextStr(&group.name)).children(children);
                if let Some(parent) = parent {
                    field.parent(parent);
                }
                field.finish();
                ser.chunk(Section::Fields).extend(&chunk);
                reference
            }
            Self::Leaf(kind) => match kind {
                FieldKind::Checkbox(field) => field.serialize(ser, parent),
                FieldKind::Text(field) => field.serialize(ser, parent),
            },
        }
    }

    /// Writes the default appearances of the text fields.
    fn prepare(&mut self, ser: &mut Serializer, resources: &mut ResourceDictionaryBuilder) {
        match self {
            Self::Group(group) => {
                for node in &mut group.fields {
                    node.prepare(ser, resources);
                }
            }
            Self::Leaf(FieldKind::Text(field)) => {
                if let VariableAppearanceData::Value(appearance) =
                    &field.kind.variable_text.appearance
                {
                    let buf = appearance.serialize(ser, resources);
                    field.kind.variable_text.appearance = VariableAppearanceData::Serialized(buf);
                }
            }
            Self::Leaf(FieldKind::Checkbox(_)) => {}
        }
    }
}

impl<T> From<FormField<T>> for Node
where
    FormField<T>: Into<FieldKind>,
{
    fn from(value: FormField<T>) -> Self {
        Self::Leaf(value.into())
    }
}

impl From<FieldGroup> for Node {
    fn from(value: FieldGroup) -> Self {
        Self::Group(value)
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
    mapping_name: Option<String>,
    flags: FieldFlags,
    /// The object of the field, once a widget was added.
    pub(crate) identifier: Option<Ref>,
    /// The page and the index of the widget annotations of the field.
    pub(crate) annotations: Vec<(usize, usize)>,
    kind: T,
    location: Option<Location>,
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

    /// Sets the mapping name, which is used when the field is exported.
    pub fn set_mapping_name(&mut self, mapping_name: Option<String>) {
        self.mapping_name = mapping_name;
    }

    /// Sets the mapping name, which is used when the field is exported.
    pub fn with_mapping_name(mut self, mapping_name: Option<String>) -> Self {
        self.set_mapping_name(mapping_name);
        self
    }

    /// Sets whether the user cannot change the field.
    pub fn set_read_only(&mut self, read_only: bool) {
        self.flags.set(FieldFlags::READ_ONLY, read_only);
    }

    /// Sets whether the user cannot change the field.
    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.set_read_only(read_only);
        self
    }

    /// Sets whether the field must have a value before the form is submitted.
    pub fn set_required(&mut self, required: bool) {
        self.flags.set(FieldFlags::REQUIRED, required);
    }

    /// Sets whether the field must have a value before the form is submitted.
    pub fn with_required(mut self, required: bool) -> Self {
        self.set_required(required);
        self
    }

    /// Sets whether the field is part of a submission.
    pub fn set_export(&mut self, export: bool) {
        self.flags.set(FieldFlags::NO_EXPORT, !export);
    }

    /// Sets whether the field is part of a submission.
    pub fn with_export(mut self, export: bool) -> Self {
        self.set_export(export);
        self
    }

    /// Sets the location, which validation errors report.
    pub fn set_location(&mut self, location: Option<Location>) {
        self.location = location;
    }

    /// Sets the location, which validation errors report.
    pub fn with_location(mut self, location: Option<Location>) -> Self {
        self.set_location(location);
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

    /// Sets whether the field has several lines.
    pub fn set_multiline(&mut self, multiline: bool) {
        self.flags.set(FieldFlags::MULTILINE, multiline);
    }

    /// Sets whether the field has several lines.
    pub fn with_multiline(mut self, multiline: bool) -> Self {
        self.set_multiline(multiline);
        self
    }

    /// Sets whether the field hides what the user types.
    pub fn set_password(&mut self, password: bool) {
        self.flags.set(FieldFlags::PASSWORD, password);
    }

    /// Sets whether the field hides what the user types.
    pub fn with_password(mut self, password: bool) -> Self {
        self.set_password(password);
        self
    }

    /// Sets whether the characters are spread over equal cells; needs a maximum length.
    pub fn set_comb(&mut self, comb: bool) {
        self.flags.set(FieldFlags::COMB, comb);
    }

    /// Sets whether the characters are spread over equal cells; needs a maximum length.
    pub fn with_comb(mut self, comb: bool) -> Self {
        self.set_comb(comb);
        self
    }

    /// Sets the maximum number of characters.
    pub fn set_max_length(&mut self, max_len: Option<i32>) {
        self.kind.max_length = max_len;
    }

    /// Sets the maximum number of characters.
    pub fn with_max_length(mut self, max_len: Option<i32>) -> Self {
        self.set_max_length(max_len);
        self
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

    /// Sets whether the viewer checks the spelling.
    pub fn set_spellcheck(&mut self, spellcheck: bool) {
        self.flags.set(FieldFlags::DO_NOT_SPELL_CHECK, !spellcheck);
    }

    /// Sets whether the viewer checks the spelling.
    pub fn with_spellcheck(mut self, spellcheck: bool) -> Self {
        self.set_spellcheck(spellcheck);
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

    /// Sets the alignment of the text.
    pub fn set_text_alignment(&mut self, alignment: TextAlignment) {
        self.kind.variable_text.text_alignment = alignment;
    }

    /// Sets the alignment of the text.
    pub fn with_text_alignment(mut self, alignment: TextAlignment) -> Self {
        self.set_text_alignment(alignment);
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
    fn serialize(&self, ser: &mut Serializer, parent: Option<Ref>) -> Ref {
        let root = self.identifier.unwrap_or_else(|| ser.new_ref());
        let mut flags = self.flags;
        if ser.settings.pdf_version() < PdfVersion::Pdf15 {
            // The flag is new in PDF 1.5.
            flags.remove(FieldFlags::RADIOS_IN_UNISON);
        }
        if self.alt_name.as_ref().is_none_or(String::is_empty) {
            ser.register_validation_error(ValidationError::MissingFieldAltName(self.location));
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
        field.partial_name(TextStr(&self.name)).field_flags(flags);
        if let Some(parent) = parent {
            field.parent(parent);
        }
        if let Some(alt_name) = &self.alt_name {
            field.alternate_name(TextStr(alt_name));
        }
        if let Some(mapping_name) = &self.mapping_name {
            field.mapping_name(TextStr(mapping_name));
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
        pub(super) max_length: Option<i32>,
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
            if let Some(len) = self.max_length {
                field.text_max_len(len);
            }
            if self.variable_text.text_alignment != super::TextAlignment::default() {
                field.vartext_quadding(self.variable_text.text_alignment.into());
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
        Color, Content, ExtGState, InnerPaint, NormalizedF32, Paint, Quadding,
        ResourceDictionaryBuilder, ResourceKind, Serializer, StandardFont, write_fill_color,
    };

    #[derive(Debug, Clone, Default)]
    pub(super) struct VariableText {
        pub(super) appearance: VariableAppearanceData,
        pub(super) text_alignment: TextAlignment,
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

    /// The alignment of the text of a field.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub enum TextAlignment {
        /// Aligned to the left.
        #[default]
        Left,
        /// Centered.
        Center,
        /// Aligned to the right.
        Right,
    }

    impl From<TextAlignment> for Quadding {
        fn from(value: TextAlignment) -> Self {
            match value {
                TextAlignment::Left => Self::Left,
                TextAlignment::Center => Self::Center,
                TextAlignment::Right => Self::Right,
            }
        }
    }
}

use self::variable_text::VariableAppearanceData;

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
            .map(|node| node.serialize(self, None))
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
