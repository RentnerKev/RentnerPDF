use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

use crate::types::*;
use crate::{
    Array, Chunk, Date, Dict, Name, Null, Obj, Primitive, Rect, Ref, Str, Stream, TextStr, Writer,
};

pub use crate::types::WMode;

macro_rules! dereference {
    ($writer:ident => $storage:ident) => {
        impl<'a> Deref for $writer<'a> {
            type Target = $storage<'a>;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }

        impl DerefMut for $writer<'_> {
            fn deref_mut(&mut self) -> &mut Self::Target {
                &mut self.0
            }
        }
    };
}

macro_rules! dictionary_writers {
    ($($writer:ident [$($key:literal => $initial:literal),*]),+ $(,)?) => {$(
        pub struct $writer<'a>(Dict<'a>);

        impl<'a> Writer<'a> for $writer<'a> {
            #[allow(unused_mut)]
            fn start(obj: Obj<'a>) -> Self {
                let mut dict = obj.dict();
                $(dict.pair(Name($key), Name($initial));)*
                Self(dict)
            }
        }

        dereference!($writer => Dict);
    )+};
}

macro_rules! stream_writers {
    ($($writer:ident [$($key:literal => $initial:literal),*]),+ $(,)?) => {$(
        pub struct $writer<'a>(Stream<'a>);

        dereference!($writer => Stream);

        impl<'a> $writer<'a> {
            #[allow(unused_mut)]
            fn new(mut stream: Stream<'a>) -> Self {
                $(stream.pair(Name($key), Name($initial));)*
                Self(stream)
            }
        }
    )+};
}

macro_rules! fields {
    ($($method:ident($kind:ty) => $key:literal),+ $(,)?) => {$(
        pub fn $method(&mut self, value: $kind) -> &mut Self {
            self.pair(Name($key), value);
            self
        }
    )+};
}

macro_rules! array_fields {
    ($($method:ident($kind:ty) => $key:literal),+ $(,)?) => {$(
        pub fn $method(&mut self, values: impl IntoIterator<Item = $kind>) -> &mut Self {
            self.insert(Name($key)).array().items(values);
            self
        }
    )+};
}

macro_rules! child_fields {
    ($($method:ident => $key:literal : $kind:ident),+ $(,)?) => {$(
        pub fn $method(&mut self) -> $kind<'_> {
            self.insert(Name($key)).start()
        }
    )+};
}

macro_rules! chunk_records {
    ($($method:ident => $kind:ident),+ $(,)?) => {$(
        pub fn $method(&mut self, id: Ref) -> $kind<'_> {
            self.indirect(id).start()
        }
    )+};
}

macro_rules! chunk_streams {
    ($($method:ident => $kind:ident),+ $(,)?) => {$(
        pub fn $method<'a>(&'a mut self, id: Ref, bytes: &'a [u8]) -> $kind<'a> {
            $kind::new(self.stream(id, bytes))
        }
    )+};
}

dictionary_writers! {
    Catalog [b"Type" => b"Catalog"],
    ViewerPreferences [],
    Names [],
    Pages [b"Type" => b"Pages"],
    Page [b"Type" => b"Page"],
    MarkInfo [],
    PageLabel [],
    DocumentInfo [],
    Resources [],
    PropertyList [],
    Outline [b"Type" => b"Outlines"],
    OutlineItem [],
    StructTreeRoot [b"Type" => b"StructTreeRoot"],
    StructElement [b"Type" => b"StructElem"],
    MarkedRef [b"Type" => b"MCR"],
    ObjectRef [b"Type" => b"OBJR"],
    RoleMap [],
    Namespace [b"Type" => b"Namespace"],
    NamespaceRoleMap [],
    ExtGraphicsState [b"Type" => b"ExtGState"],
    SoftMask [],
    Group [b"Type" => b"Group"],
}

impl Chunk {
    chunk_records! {
        pages => Pages, page => Page, outline => Outline, outline_item => OutlineItem,
        struct_tree_root => StructTreeRoot, struct_element => StructElement,
        namespace => Namespace, ext_graphics => ExtGraphicsState,
    }

    pub fn destination(&mut self, id: Ref) -> Destination<'_> {
        self.indirect(id).start()
    }
}

impl Catalog<'_> {
    fields! {
        pages(Ref) => b"Pages", lang(TextStr<'_>) => b"Lang", outlines(Ref) => b"Outlines",
        page_layout(PageLayout) => b"PageLayout", metadata(Ref) => b"Metadata",
    }
    child_fields! {
        mark_info => b"MarkInfo": MarkInfo, names => b"Names": Names,
        viewer_preferences => b"ViewerPreferences": ViewerPreferences,
    }
}

impl ViewerPreferences<'_> {
    fields! { display_doc_title(bool) => b"DisplayDocTitle", direction(Direction) => b"Direction" }
}

impl Names<'_> {
    pub fn destinations(&mut self) -> NameTree<'_, Ref> {
        self.insert(Name(b"Dests")).start()
    }

    pub fn embedded_files(&mut self) -> NameTree<'_, Ref> {
        self.insert(Name(b"EmbeddedFiles")).start()
    }
}

impl Pages<'_> {
    fields! { parent(Ref) => b"Parent", count(i32) => b"Count", media_box(Rect) => b"MediaBox" }
    array_fields! { kids(Ref) => b"Kids" }
    child_fields! { resources => b"Resources": Resources }
}

impl Page<'_> {
    fields! {
        parent(Ref) => b"Parent", media_box(Rect) => b"MediaBox", crop_box(Rect) => b"CropBox",
        bleed_box(Rect) => b"BleedBox", trim_box(Rect) => b"TrimBox", art_box(Rect) => b"ArtBox",
        contents(Ref) => b"Contents", rotate(i32) => b"Rotate",
        struct_parents(i32) => b"StructParents", tab_order(TabOrder) => b"Tabs",
    }
    array_fields! { annotations(Ref) => b"Annots" }
    child_fields! { resources => b"Resources": Resources, group => b"Group": Group }
}

impl MarkInfo<'_> {
    fields! { marked(bool) => b"Marked", suspects(bool) => b"Suspects" }
}

impl PageLabel<'_> {
    fields! { style(NumberingStyle) => b"S", prefix(TextStr<'_>) => b"P", offset(i32) => b"St" }
}

impl DocumentInfo<'_> {
    fields! {
        title(TextStr<'_>) => b"Title", author(TextStr<'_>) => b"Author",
        subject(TextStr<'_>) => b"Subject", keywords(TextStr<'_>) => b"Keywords",
        creator(TextStr<'_>) => b"Creator", producer(TextStr<'_>) => b"Producer",
        creation_date(Date) => b"CreationDate", modified_date(Date) => b"ModDate",
        trapped(TrappingStatus) => b"Trapped",
    }
}

impl Resources<'_> {
    array_fields! { proc_sets(ProcSet) => b"ProcSet" }
    child_fields! {
        x_objects => b"XObject": Dict, fonts => b"Font": Dict,
        color_spaces => b"ColorSpace": Dict, patterns => b"Pattern": Dict,
        shadings => b"Shading": Dict, ext_g_states => b"ExtGState": Dict,
    }
}

impl<'a> PropertyList<'a> {
    fields! { actual_text(TextStr<'_>) => b"ActualText", marked_content_id(i32) => b"MCID" }

    pub fn artifact(self) -> Artifact<'a> {
        Artifact(self.0)
    }
}

pub struct Artifact<'a>(Dict<'a>);
dereference!(Artifact => Dict);

impl Artifact<'_> {
    fields! { kind(ArtifactType) => b"Type", subtype(ArtifactSubtype<'_>) => b"Subtype", bounding_box(Rect) => b"BBox" }
    array_fields! { attached(ArtifactAttachment) => b"Attached" }
}

impl Outline<'_> {
    fields! { first(Ref) => b"First", last(Ref) => b"Last", count(i32) => b"Count" }
}

impl OutlineItem<'_> {
    fields! {
        title(TextStr<'_>) => b"Title", parent(Ref) => b"Parent",
        prev(Ref) => b"Prev", next(Ref) => b"Next",
        first(Ref) => b"First", last(Ref) => b"Last", count(i32) => b"Count",
    }

    pub fn color_rgb(&mut self, red: f32, green: f32, blue: f32) -> &mut Self {
        self.pair(Name(b"C"), [red, green, blue]);
        self
    }

    pub fn destination(&mut self) -> Destination<'_> {
        self.insert(Name(b"Dest")).start()
    }
}

pub struct Destination<'a>(Array<'a>);

impl<'a> Writer<'a> for Destination<'a> {
    fn start(obj: Obj<'a>) -> Self {
        Self(obj.array())
    }
}

impl Destination<'_> {
    pub fn page(mut self, page: Ref) -> Self {
        self.0.item(page);
        self
    }

    pub fn xyz(mut self, left: f32, top: f32, zoom: Option<f32>) {
        self.0.item(Name(b"XYZ")).item(left).item(top);
        self.0.item(zoom.unwrap_or(0.0));
    }
}

macro_rules! tree {
    ($kind:ident, $open:ident, $entries:ident, $pdf_key:literal, $key_kind:ty) => {
        pub struct $kind<'a, T>(Dict<'a>, PhantomData<T>);

        impl<'a, T> Writer<'a> for $kind<'a, T> {
            fn start(obj: Obj<'a>) -> Self {
                Self(obj.dict(), PhantomData)
            }
        }

        impl<T> $kind<'_, T> {
            pub fn $open(&mut self) -> $entries<'_, T> {
                $entries(self.0.insert(Name($pdf_key)).array(), PhantomData)
            }
        }

        pub struct $entries<'a, T>(Array<'a>, PhantomData<T>);

        impl<T: Primitive> $entries<'_, T> {
            pub fn insert(&mut self, key: $key_kind, value: T) -> &mut Self {
                self.0.item(key).item(value);
                self
            }
        }
    };
}

tree!(NameTree, names, NameEntries, b"Names", Str<'_>);
tree!(NumberTree, nums, NumberEntries, b"Nums", i32);

impl StructTreeRoot<'_> {
    fields! { parent_tree_next_key(i32) => b"ParentTreeNextKey" }
    child_fields! { role_map => b"RoleMap": RoleMap }

    pub fn id_tree(&mut self) -> NameTree<'_, Ref> {
        self.insert(Name(b"IDTree")).start()
    }

    pub fn parent_tree(&mut self) -> NumberTree<'_, Ref> {
        self.insert(Name(b"ParentTree")).start()
    }

    pub fn children(&mut self) -> Array<'_> {
        self.insert(Name(b"K")).array()
    }

    pub fn namespaces(&mut self) -> Array<'_> {
        self.insert(Name(b"Namespaces")).array()
    }
}

impl StructElement<'_> {
    fields! {
        kind(StructRole) => b"S", custom_kind(Name<'_>) => b"S", parent(Ref) => b"P",
        id(Str<'_>) => b"ID", page(Ref) => b"Pg", title(TextStr<'_>) => b"T",
        lang(TextStr<'_>) => b"Lang", alt(TextStr<'_>) => b"Alt",
        expanded(TextStr<'_>) => b"E", actual_text(TextStr<'_>) => b"ActualText", namespace(Ref) => b"NS",
    }
    array_fields! { refs(Ref) => b"Ref" }

    pub fn kind_2(&mut self, role: StructRole2, namespace: Ref) -> &mut Self {
        self.pair(Name(b"S"), role).pair(Name(b"NS"), namespace);
        self
    }

    pub fn children(&mut self) -> StructChildren<'_> {
        StructChildren(self.insert(Name(b"K")).array())
    }

    pub fn attributes(&mut self) -> AttributeArray<'_> {
        AttributeArray(self.insert(Name(b"A")).array())
    }
}

pub struct StructChildren<'a>(Array<'a>);

impl StructChildren<'_> {
    pub fn struct_element(&mut self, id: Ref) -> &mut Self {
        self.0.item(id);
        self
    }

    pub fn marked_content_id(&mut self, id: i32) -> &mut Self {
        self.0.item(id);
        self
    }

    pub fn marked_content_ref(&mut self) -> MarkedRef<'_> {
        self.0.push().start()
    }

    pub fn object_ref(&mut self) -> ObjectRef<'_> {
        self.0.push().start()
    }
}

impl MarkedRef<'_> {
    fields! { page(Ref) => b"Pg", stream(Ref) => b"Stm", marked_content_id(i32) => b"MCID" }
}

impl ObjectRef<'_> {
    fields! { page(Ref) => b"Pg", object(Ref) => b"Obj" }
}

impl RoleMap<'_> {
    pub fn insert(&mut self, name: Name<'_>, role: StructRole) -> &mut Self {
        self.pair(name, role);
        self
    }
}

impl Namespace<'_> {
    fields! { ns(TextStr<'_>) => b"NS" }
    child_fields! { role_map_ns => b"RoleMapNS": NamespaceRoleMap }
    pub fn pdf_2_ns(mut self) {
        self.ns(TextStr("http://iso.org/pdf2/ssn"));
    }
}

impl NamespaceRoleMap<'_> {
    pub fn to_pdf_2_0(&mut self, name: Name<'_>, role: StructRole2, namespace: Ref) -> &mut Self {
        self.insert(name).array().item(role).item(namespace);
        self
    }
}

impl ExtGraphicsState<'_> {
    fields! { blend_mode(BlendMode) => b"BM", stroking_alpha(f32) => b"CA", non_stroking_alpha(f32) => b"ca" }

    pub fn font(&mut self, font: Name<'_>, size: f32) -> &mut Self {
        self.insert(Name(b"Font")).array().item(font).item(size);
        self
    }
}

impl SoftMask<'_> {
    fields! { subtype(MaskType) => b"S", group(Ref) => b"G" }
}

impl Group<'_> {
    fields! { isolated(bool) => b"I", knockout(bool) => b"K" }
}

mod attributes;
mod fonts;
mod graphics;
mod interaction;

pub use attributes::*;
pub use fonts::*;
pub use graphics::*;
pub use interaction::*;
