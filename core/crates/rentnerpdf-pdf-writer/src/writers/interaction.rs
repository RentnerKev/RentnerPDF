use super::*;

dictionary_writers! {
    FileSpec [b"Type" => b"Filespec"],
    EmbeddingParams [],
    Action [b"Type" => b"Action"],
    AdditionalActions [],
    Annotation [b"Type" => b"Annot"],
    Appearance [],
    BorderStyle [],
    AppearanceCharacteristics [],
    Form [],
    Field [],
}

stream_writers! { EmbeddedFile [b"Type" => b"EmbeddedFile"] }

impl Chunk {
    chunk_records! { file_spec => FileSpec, form_field => Field }
    chunk_streams! { embedded_file => EmbeddedFile }
}

impl FileSpec<'_> {
    fields! {
        file_system(Name<'_>) => b"FS", path(Str<'_>) => b"F", unic_file(TextStr<'_>) => b"UF",
        description(TextStr<'_>) => b"Desc", association_kind(AssociationKind) => b"AFRelationship",
    }

    pub fn embedded_file(&mut self, id: Ref) -> &mut Self {
        self.insert(Name(b"EF")).dict().pair(Name(b"F"), id);
        self
    }
}

impl EmbeddedFile<'_> {
    fields! { subtype(Name<'_>) => b"Subtype" }
    child_fields! { params => b"Params": EmbeddingParams }
}

impl EmbeddingParams<'_> {
    fields! { size(i32) => b"Size", creation_date(Date) => b"CreationDate", modification_date(Date) => b"ModDate" }
}

impl Action<'_> {
    fields! { action_type(ActionType) => b"S", uri(Str<'_>) => b"URI", form_flags(FormActionFlags) => b"Flags" }
    child_fields! { destination => b"D": Destination, file_spec => b"F": FileSpec }

    pub fn fields(&mut self) -> Fields<'_> {
        Fields(self.insert(Name(b"Fields")).array())
    }
}

pub struct Fields<'a>(Array<'a>);

impl Fields<'_> {
    pub fn items<T: Primitive>(&mut self, values: impl IntoIterator<Item = T>) -> &mut Self {
        self.0.items(values);
        self
    }

    pub fn id(&mut self, id: Ref) -> &mut Self {
        self.0.item(id);
        self
    }

    pub fn name(&mut self, name: TextStr<'_>) -> &mut Self {
        self.0.item(name);
        self
    }

    pub fn names<'name>(&mut self, names: impl IntoIterator<Item = TextStr<'name>>) -> &mut Self {
        self.0.items(names);
        self
    }
}

impl AdditionalActions<'_> {
    child_fields! { annot_mouse_press => b"D": Action }
}

impl Annotation<'_> {
    fields! {
        subtype(AnnotationType) => b"Subtype", rect(Rect) => b"Rect",
        contents(TextStr<'_>) => b"Contents", page(Ref) => b"P",
        name(TextStr<'_>) => b"NM", flags(AnnotationFlags) => b"F",
        appearance_state(Name<'_>) => b"AS", struct_parent(i32) => b"StructParent",
        highlight(HighlightEffect) => b"H", author(TextStr<'_>) => b"T",
        subject(TextStr<'_>) => b"Subj", parent(Ref) => b"Parent",
    }
    child_fields! {
        appearance => b"AP": Appearance, action => b"A": Action, additional_actions => b"AA": AdditionalActions,
        border_style => b"BS": BorderStyle, appearance_characteristics => b"MK": AppearanceCharacteristics,
        file_spec => b"FS": FileSpec,
    }
    array_fields! { quad_points(f32) => b"QuadPoints" }

    pub fn destination(&mut self) -> Destination<'_> {
        self.insert(Name(b"Dest")).start()
    }

    pub fn border(
        &mut self,
        h_radius: f32,
        v_radius: f32,
        width: f32,
        dash: Option<&[f32]>,
    ) -> &mut Self {
        {
            let mut array = self.insert(Name(b"Border")).array();
            array.items([h_radius, v_radius, width]);
            if let Some(dash) = dash {
                array.push().array().items(dash);
            }
        }
        self
    }

    pub fn color_gray(&mut self, gray: f32) -> &mut Self {
        self.pair(Name(b"C"), [gray]);
        self
    }

    pub fn color_rgb(&mut self, red: f32, green: f32, blue: f32) -> &mut Self {
        self.pair(Name(b"C"), [red, green, blue]);
        self
    }

    pub fn color_cmyk(&mut self, cyan: f32, magenta: f32, yellow: f32, black: f32) -> &mut Self {
        self.pair(Name(b"C"), [cyan, magenta, yellow, black]);
        self
    }
}

pub struct AppearanceEntry<'a>(Obj<'a>);

impl AppearanceEntry<'_> {
    pub fn stream(self, stream: Ref) {
        self.0.primitive(stream);
    }
}

impl<'a> AppearanceEntry<'a> {
    pub fn streams(self) -> Dict<'a> {
        self.0.dict()
    }
}

macro_rules! appearance_states {
    ($($method:ident => $key:literal),+ $(,)?) => {$(
        pub fn $method(&mut self) -> AppearanceEntry<'_> {
            AppearanceEntry(self.insert(Name($key)))
        }
    )+};
}

impl Appearance<'_> {
    appearance_states! { normal => b"N", rollover => b"R", alternate => b"D" }
}

impl AppearanceCharacteristics<'_> {
    fields! { rotate(i32) => b"R" }
}

impl BorderStyle<'_> {
    fields! { width(f32) => b"W" }
}

impl Form<'_> {
    array_fields! { fields(Ref) => b"Fields" }
    child_fields! { default_resources => b"DR": Resources }
}

impl Field<'_> {
    fields! {
        field_type(FieldType) => b"FT", parent(Ref) => b"Parent", partial_name(TextStr<'_>) => b"T",
        alternate_name(TextStr<'_>) => b"TU", mapping_name(TextStr<'_>) => b"TM",
        field_flags(FieldFlags) => b"Ff", checkbox_value(CheckBoxState) => b"V",
        checkbox_default_value(CheckBoxState) => b"DV", radio_value(Name<'_>) => b"V",
        radio_default_value(Name<'_>) => b"DV", text_max_len(i32) => b"MaxLen", text_value(TextStr<'_>) => b"V",
        text_default_value(TextStr<'_>) => b"DV", vartext_default_appearance(Str<'_>) => b"DA",
        vartext_quadding(Quadding) => b"Q",
    }
    array_fields! { children(Ref) => b"Kids", choice_indices(i32) => b"I" }
    child_fields! { additional_actions => b"AA": AdditionalActions }

    pub fn choice_options(&mut self) -> ChoiceOptions<'_> {
        ChoiceOptions(self.insert(Name(b"Opt")).array())
    }

    pub fn choice_value(&mut self, value: Option<TextStr<'_>>) -> &mut Self {
        self.choice(b"V", value)
    }

    pub fn choice_default_value(&mut self, value: Option<TextStr<'_>>) -> &mut Self {
        self.choice(b"DV", value)
    }

    fn choice(&mut self, key: &[u8], value: Option<TextStr<'_>>) -> &mut Self {
        match value {
            Some(value) => self.pair(Name(key), value),
            None => self.pair(Name(key), Null),
        };
        self
    }

    pub fn choice_values<'text>(
        &mut self,
        values: impl IntoIterator<Item = TextStr<'text>>,
    ) -> &mut Self {
        self.insert(Name(b"V")).array().items(values);
        self
    }

    pub fn choice_default_values<'text>(
        &mut self,
        values: impl IntoIterator<Item = TextStr<'text>>,
    ) -> &mut Self {
        self.insert(Name(b"DV")).array().items(values);
        self
    }
}

pub struct ChoiceOptions<'a>(Array<'a>);

impl ChoiceOptions<'_> {
    pub fn option(&mut self, value: TextStr<'_>) -> &mut Self {
        self.0.item(value);
        self
    }

    pub fn export(&mut self, label: TextStr<'_>, value: TextStr<'_>) -> &mut Self {
        self.0.item([value, label]);
        self
    }
}
