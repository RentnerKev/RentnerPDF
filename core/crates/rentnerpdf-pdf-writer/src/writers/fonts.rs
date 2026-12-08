use super::*;

dictionary_writers! {
    Type1Font [b"Type" => b"Font", b"Subtype" => b"Type1"],
    Type3Font [b"Type" => b"Font", b"Subtype" => b"Type3"],
    Type0Font [b"Type" => b"Font", b"Subtype" => b"Type0"],
    CidFont [b"Type" => b"Font"],
    Encoding [b"Type" => b"Encoding"],
    FontDescriptor [b"Type" => b"FontDescriptor"],
}

stream_writers! { Cmap [b"Type" => b"CMap"] }

impl Chunk {
    chunk_records! {
        type1_font => Type1Font, type3_font => Type3Font, type0_font => Type0Font,
        cid_font => CidFont, font_descriptor => FontDescriptor,
    }
    chunk_streams! { cmap => Cmap }
}

impl Type1Font<'_> {
    fields! {
        base_font(Name<'_>) => b"BaseFont", encoding_predefined(Name<'_>) => b"Encoding",
    }
}

impl Type3Font<'_> {
    fields! {
        name(Name<'_>) => b"Name", bbox(Rect) => b"FontBBox", matrix([f32; 6]) => b"FontMatrix",
        first_char(u8) => b"FirstChar", last_char(u8) => b"LastChar",
        font_descriptor(Ref) => b"FontDescriptor", to_unicode(Ref) => b"ToUnicode",
    }
    array_fields! { widths(f32) => b"Widths" }
    child_fields! {
        char_procs => b"CharProcs": Dict, encoding_custom => b"Encoding": Encoding,
        resources => b"Resources": Resources,
    }
}

impl Type0Font<'_> {
    fields! { base_font(Name<'_>) => b"BaseFont", encoding_predefined(Name<'_>) => b"Encoding", to_unicode(Ref) => b"ToUnicode" }

    pub fn descendant_font(&mut self, font: Ref) -> &mut Self {
        self.pair(Name(b"DescendantFonts"), [font]);
        self
    }
}

impl CidFont<'_> {
    fields! {
        subtype(CidFontType) => b"Subtype", base_font(Name<'_>) => b"BaseFont",
        font_descriptor(Ref) => b"FontDescriptor", default_width(f32) => b"DW",
        cid_to_gid_map_predefined(Name<'_>) => b"CIDToGIDMap",
    }

    pub fn system_info(&mut self, info: SystemInfo<'_>) -> &mut Self {
        info.write(self.insert(Name(b"CIDSystemInfo")));
        self
    }

    pub fn widths(&mut self) -> Widths<'_> {
        Widths(self.insert(Name(b"W")).array())
    }
}

pub struct Widths<'a>(Array<'a>);

impl Widths<'_> {
    pub fn consecutive(&mut self, first: u16, widths: impl IntoIterator<Item = f32>) -> &mut Self {
        self.0.item(first).push().array().items(widths);
        self
    }

    pub fn same(&mut self, first: u16, last: u16, width: f32) -> &mut Self {
        self.0.item(first).item(last).item(width);
        self
    }
}

impl Encoding<'_> {
    pub fn differences(&mut self) -> Differences<'_> {
        Differences(self.insert(Name(b"Differences")).array())
    }
}

pub struct Differences<'a>(Array<'a>);

impl Differences<'_> {
    pub fn consecutive<'name>(
        &mut self,
        first: u8,
        names: impl IntoIterator<Item = Name<'name>>,
    ) -> &mut Self {
        self.0.item(first).items(names);
        self
    }
}

impl FontDescriptor<'_> {
    fields! {
        name(Name<'_>) => b"FontName", family(Str<'_>) => b"FontFamily",
        stretch(FontStretch) => b"FontStretch", weight(u16) => b"FontWeight",
        flags(FontFlags) => b"Flags", bbox(Rect) => b"FontBBox", italic_angle(f32) => b"ItalicAngle",
        ascent(f32) => b"Ascent", descent(f32) => b"Descent", cap_height(f32) => b"CapHeight",
        stem_v(f32) => b"StemV", font_file2(Ref) => b"FontFile2", font_file3(Ref) => b"FontFile3",
        cid_set(Ref) => b"CIDSet",
    }

    pub fn style(&mut self, class: u8, subclass: u8, panose: [u8; 10]) -> &mut Self {
        let mut bytes = [0; 12];
        bytes[0] = class;
        bytes[1] = subclass;
        bytes[2..].copy_from_slice(&panose);
        self.insert(Name(b"Style"))
            .dict()
            .pair(Name(b"Panose"), Str(&bytes));
        self
    }
}

impl Cmap<'_> {
    fields! { name(Name<'_>) => b"CMapName", writing_mode(WMode) => b"WMode" }

    pub fn system_info(&mut self, info: SystemInfo<'_>) -> &mut Self {
        info.write(self.insert(Name(b"CIDSystemInfo")));
        self
    }
}
