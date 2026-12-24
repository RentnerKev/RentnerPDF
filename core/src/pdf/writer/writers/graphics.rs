use super::*;
use crate::data::Data;

dictionary_writers! {
    FunctionShading [],
    ShadingPattern [b"Type" => b"Pattern"],
    StitchingFunction [],
    OutputIntent [b"Type" => b"OutputIntent"],
}

stream_writers! {
    IccProfile [],
    ImageXObject [b"Type" => b"XObject", b"Subtype" => b"Image"],
    FormXObject [b"Type" => b"XObject", b"Subtype" => b"Form"],
    TilingPattern [b"Type" => b"Pattern"],
    PostScriptFunction [],
}

impl Chunk {
    chunk_records! { function_shading => FunctionShading }
    chunk_streams! {
        icc_profile => IccProfile, image_xobject => ImageXObject, form_xobject => FormXObject,
    }

    /// An image as a [shared stream](Self::shared_stream).
    pub(crate) fn shared_image_xobject<'a>(
        &'a mut self,
        id: Ref,
        bytes: &'a Data,
    ) -> ImageXObject<'a> {
        ImageXObject::new(self.shared_stream(id, bytes))
    }

    pub fn tiling_pattern<'a>(&'a mut self, id: Ref, bytes: &'a [u8]) -> TilingPattern<'a> {
        let mut pattern = TilingPattern::new(self.stream(id, bytes));
        pattern.pair(Name(b"PatternType"), 1);
        pattern
    }

    pub fn shading_pattern(&mut self, id: Ref) -> ShadingPattern<'_> {
        let mut pattern: ShadingPattern<'_> = self.indirect(id).start();
        pattern.pair(Name(b"PatternType"), 2);
        pattern
    }

    pub fn exponential_function(&mut self, id: Ref) -> ExponentialFunction<'_> {
        ExponentialFunction::start(self.indirect(id))
    }

    pub fn stitching_function(&mut self, id: Ref) -> StitchingFunction<'_> {
        let mut function: StitchingFunction<'_> = self.indirect(id).start();
        function.pair(Name(b"FunctionType"), 3);
        function
    }

    pub fn post_script_function<'a>(
        &'a mut self,
        id: Ref,
        bytes: &'a [u8],
    ) -> PostScriptFunction<'a> {
        let mut function = PostScriptFunction::new(self.stream(id, bytes));
        function.pair(Name(b"FunctionType"), 4);
        function
    }
}

pub struct ExponentialFunction<'a>(Dict<'a>);
dereference!(ExponentialFunction => Dict);

impl<'a> Writer<'a> for ExponentialFunction<'a> {
    fn start(obj: Obj<'a>) -> Self {
        let mut dict = obj.dict();
        dict.pair(Name(b"FunctionType"), 2);
        Self(dict)
    }
}

impl ExponentialFunction<'_> {
    array_fields! { domain(f32) => b"Domain", range(f32) => b"Range", c0(f32) => b"C0", c1(f32) => b"C1" }
    fields! { n(f32) => b"N" }
}

impl StitchingFunction<'_> {
    array_fields! {
        domain(f32) => b"Domain", range(f32) => b"Range",
        functions(Ref) => b"Functions", bounds(f32) => b"Bounds", encode(f32) => b"Encode",
    }
}

impl PostScriptFunction<'_> {
    array_fields! { domain(f32) => b"Domain", range(f32) => b"Range" }
}

impl FunctionShading<'_> {
    fields! {
        shading_type(FunctionShadingType) => b"ShadingType", anti_alias(bool) => b"AntiAlias",
        domain([f32; 4]) => b"Domain", matrix([f32; 6]) => b"Matrix",
        function(Ref) => b"Function", extend([bool; 2]) => b"Extend",
    }
    array_fields! { coords(f32) => b"Coords" }
}

impl ShadingPattern<'_> {
    fields! { matrix([f32; 6]) => b"Matrix" }
}

impl TilingPattern<'_> {
    fields! {
        paint_type(PaintType) => b"PaintType", tiling_type(TilingType) => b"TilingType",
        bbox(Rect) => b"BBox", x_step(f32) => b"XStep", y_step(f32) => b"YStep", matrix([f32; 6]) => b"Matrix",
    }
    child_fields! { resources => b"Resources": Resources }
}

impl FormXObject<'_> {
    fields! {
        bbox(Rect) => b"BBox", matrix([f32; 6]) => b"Matrix",
        struct_parents(i32) => b"StructParents",
    }
    child_fields! { resources => b"Resources": Resources, group => b"Group": Group }
}

impl ImageXObject<'_> {
    fields! {
        width(i32) => b"Width", height(i32) => b"Height", bits_per_component(i32) => b"BitsPerComponent",
        s_mask(Ref) => b"SMask",
    }
    array_fields! { decode(f32) => b"Decode" }
}

impl Group<'_> {
    pub fn transparency(&mut self) -> &mut Self {
        self.pair(Name(b"S"), Name(b"Transparency"));
        self
    }
}

impl IccProfile<'_> {
    fields! { n(i32) => b"N" }
    array_fields! { range(f32) => b"Range" }
}

impl OutputIntent<'_> {
    fields! {
        subtype(OutputIntentSubtype) => b"S", output_condition(TextStr<'_>) => b"OutputCondition",
        output_condition_identifier(TextStr<'_>) => b"OutputConditionIdentifier",
        registry_name(TextStr<'_>) => b"RegistryName",
        info(TextStr<'_>) => b"Info", dest_output_profile(Ref) => b"DestOutputProfile",
    }
}
