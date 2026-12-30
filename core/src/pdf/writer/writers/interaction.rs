use super::*;

dictionary_writers! {
    FileSpec [b"Type" => b"Filespec"],
    EmbeddingParams [],
    Action [b"Type" => b"Action"],
    Annotation [b"Type" => b"Annot"],
    Appearance [],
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
        path(Str<'_>) => b"F", file_system(Name<'_>) => b"FS", unic_file(TextStr<'_>) => b"UF",
        description(TextStr<'_>) => b"Desc", association_kind(AssociationKind) => b"AFRelationship",
    }
}

impl EmbeddedFile<'_> {
    fields! { subtype(Name<'_>) => b"Subtype" }
    child_fields! { params => b"Params": EmbeddingParams }
}

impl EmbeddingParams<'_> {
    fields! { size(i32) => b"Size", modification_date(Date) => b"ModDate" }
}

impl Action<'_> {
    fields! {
        action_type(ActionType) => b"S", uri(Str<'_>) => b"URI",
        submit_flags(i32) => b"Flags",
    }
    child_fields! { target => b"F": FileSpec }
}

impl Annotation<'_> {
    fields! {
        subtype(AnnotationType) => b"Subtype", rect(Rect) => b"Rect",
        contents(TextStr<'_>) => b"Contents", flags(AnnotationFlags) => b"F",
        appearance_state(Name<'_>) => b"AS", struct_parent(i32) => b"StructParent",
        parent(Ref) => b"Parent", alternate_name(TextStr<'_>) => b"TU",
        title(TextStr<'_>) => b"T", icon(Name<'_>) => b"Name", changed(Date) => b"M",
    }
    child_fields! {
        appearance => b"AP": Appearance, action => b"A": Action,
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

impl Appearance<'_> {
    pub fn normal(&mut self) -> AppearanceEntry<'_> {
        AppearanceEntry(self.insert(Name(b"N")))
    }
}

impl Form<'_> {
    array_fields! { fields(Ref) => b"Fields" }
    child_fields! { default_resources => b"DR": Resources }
}

impl Field<'_> {
    fields! {
        field_type(FieldType) => b"FT", partial_name(TextStr<'_>) => b"T",
        alternate_name(TextStr<'_>) => b"TU", field_flags(i32) => b"Ff",
        button_value(Name<'_>) => b"V", button_default_value(Name<'_>) => b"DV",
        text_value(TextStr<'_>) => b"V", text_default_value(TextStr<'_>) => b"DV",
        vartext_default_appearance(Str<'_>) => b"DA", quadding(i32) => b"Q",
        max_length(i32) => b"MaxLen",
    }
    array_fields! { children(Ref) => b"Kids" }
}
