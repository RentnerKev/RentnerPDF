use std::io::Write;
use std::num::NonZeroU16;

use crate::{Buf, Name, Obj, Primitive, Str};

macro_rules! name_values {
    ($name:ident { $($variant:ident $(=> $pdf:literal)?),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant),+ }

        impl Primitive for $name {
            fn write_to(&self, out: &mut Buf) {
                let name: &[u8] = match self {
                    $(Self::$variant => name_values!(@value $variant $($pdf)?),)+
                };
                Name(name).write_to(out);
            }
        }
    };
    (@value $variant:ident $pdf:literal) => { $pdf };
    (@value $variant:ident) => { stringify!($variant).as_bytes() };
}

macro_rules! custom_names {
    ($name:ident { $($variant:ident $(=> $pdf:literal)?),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name<'a> {
            $($variant,)+
            Custom(Name<'a>),
        }

        impl Primitive for $name<'_> {
            fn write_to(&self, out: &mut Buf) {
                let name = match self {
                    $(Self::$variant => Name(name_values!(@value $variant $($pdf)?)),)+
                    Self::Custom(name) => *name,
                };
                name.write_to(out);
            }
        }
    };
}

macro_rules! int_values {
    ($name:ident { $($variant:ident = $pdf:literal),+ $(,)? }) => {
        #[repr(i32)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($variant = $pdf),+ }

        impl Primitive for $name {
            fn write_to(&self, out: &mut Buf) {
                (*self as i32).write_to(out);
            }
        }
    };
}

name_values!(Filter { FlateDecode });
name_values!(ActionType { GoTo, Uri => b"URI", SubmitForm, ResetForm });
name_values!(AnnotationType { Link, Widget });
name_values!(HighlightEffect { None => b"N", Invert => b"I", Outline => b"O", Push => b"P" });
name_values!(Placement {
    Block,
    Inline,
    Before,
    Start,
    End
});
name_values!(WritingMode { LtrTtb => b"LrTb", RtlTtb => b"RlTb", TtbRtl => b"TbRl" });
name_values!(LayoutBorderStyle {
    None,
    Hidden,
    Solid,
    Dashed,
    Dotted,
    Double,
    Groove,
    Ridge,
    Inset,
    Outset
});
name_values!(TextAlign {
    Start,
    Center,
    End,
    Justify
});
name_values!(BlockAlign {
    Before,
    Middle,
    After,
    Justify
});
name_values!(InlineAlign { Start, Center, End });
name_values!(TextDecorationType {
    None,
    Underline,
    Overline,
    LineThrough
});
name_values!(ListNumbering {
    None,
    Disc,
    Circle,
    Square,
    Decimal,
    LowerRoman,
    UpperRoman,
    LowerAlpha,
    UpperAlpha
});
name_values!(TableHeaderScope { Row, Column, Both });
name_values!(DeviceColorSpace { Rgb => b"DeviceRGB", Cmyk => b"DeviceCMYK", Gray => b"DeviceGray" });
int_values!(PaintType { Colored = 1, Uncolored = 2 });
int_values!(TilingType { ConstantSpacing = 1, NoDistortion = 2, FastConstantSpacing = 3 });
int_values!(FunctionShadingType { Function = 1, Axial = 2, Radial = 3 });
custom_names!(OutputIntentSubtype { PDFA => b"GTS_PDFA1" });
int_values!(LineCapStyle { ButtCap = 0, RoundCap = 1, ProjectingSquareCap = 2 });
int_values!(LineJoinStyle { MiterJoin = 0, RoundJoin = 1, BevelJoin = 2 });
int_values!(TextRenderingMode {
    Fill = 0, Stroke = 1, FillStroke = 2, Invisible = 3, FillClip = 4,
    StrokeClip = 5, FillStrokeClip = 6, Clip = 7,
});
name_values!(ArtifactType {
    Pagination,
    Layout,
    Page,
    Background,
    Inline
});
custom_names!(ArtifactSubtype {
    Header, Footer, Watermark, PageNumber => b"PageNum", Bates, LineNumber => b"LineNum", Redaction,
});
name_values!(ArtifactAttachment {
    Left,
    Top,
    Right,
    Bottom
});
name_values!(ProcSet { Pdf => b"PDF", Text, ImageGrayscale => b"ImageB", ImageColor => b"ImageC", ImageIndexed => b"ImageI" });
name_values!(BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
});
name_values!(MaskType { Alpha, Luminosity });
name_values!(AssociationKind {
    Source,
    Data,
    Alternative,
    Supplement,
    Schema,
    Unspecified
});
name_values!(CidFontType { Type0 => b"CIDFontType0", Type2 => b"CIDFontType2" });
name_values!(FontStretch {
    UltraCondensed,
    ExtraCondensed,
    Condensed,
    SemiCondensed,
    Normal,
    SemiExpanded,
    Expanded,
    ExtraExpanded,
    UltraExpanded,
});
int_values!(WMode { Horizontal = 0, Vertical = 1 });
name_values!(FieldType { Button => b"Btn", Text => b"Tx", Choice => b"Ch", Signature => b"Sig" });
name_values!(CheckBoxState { Yes, Off });
int_values!(Quadding { Left = 0, Center = 1, Right = 2 });
name_values!(PageLayout {
    SinglePage,
    OneColumn,
    TwoColumnLeft,
    TwoColumnRight,
    TwoPageLeft,
    TwoPageRight
});
name_values!(Direction { L2R, R2L });
name_values!(NumberingStyle {
    Arabic => b"D", LowerRoman => b"r", UpperRoman => b"R", LowerAlpha => b"a", UpperAlpha => b"A",
});
name_values!(TrappingStatus { Trapped => b"True", NotTrapped => b"False", Unknown });
name_values!(TabOrder { RowOrder => b"R", ColumnOrder => b"C", StructureOrder => b"S" });

name_values!(StructRole {
    Document, Part, Art, Sect, Div, BlockQuote, Caption, TOC, TOCI, Index, NonStruct, Private,
    P, StructuredHeading => b"H", H1, H2, H3, H4, H5, H6, L, LI, Lbl, LBody, Table, TR, TH,
    TD, THead, TBody, TFoot, Span, Quote, Note, Reference, BibEntry, Code, Link, Annot, Ruby,
    Warichu, RB, RT, RP, WT, WP, Figure, Formula, Form,
});

macro_rules! role_two {
    ($($shared:ident),+ ; $($role:ident => $mapped:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum StructRole2 { Heading(NonZeroU16), StructuredHeading, $($shared,)+ $($role),+ }

        impl StructRole2 {
            pub fn to_name(self, buf: &mut [u8; 6]) -> Name<'_> {
                match self {
                    Self::Heading(level) => {
                        let mut number = itoa::Buffer::new();
                        let digits = number.format(level.get()).as_bytes();
                        buf[0] = b'H';
                        buf[1..=digits.len()].copy_from_slice(digits);
                        Name(&buf[..=digits.len()])
                    }
                    Self::StructuredHeading => Name(b"H"),
                    $(Self::$shared => Name(stringify!($shared).as_bytes()),)+
                    $(Self::$role => Name(stringify!($role).as_bytes()),)+
                }
            }

            pub fn compatibility_1_7(self) -> StructRole2Compat {
                use StructRole2Compat::{Compatible, RoleMapping};
                match self {
                    Self::Heading(level) => {
                        [StructRole::H1, StructRole::H2, StructRole::H3, StructRole::H4,
                         StructRole::H5, StructRole::H6]
                            .get(usize::from(level.get()) - 1)
                            .map_or(RoleMapping(StructRole::P), |&role| Compatible(role))
                    }
                    Self::StructuredHeading => Compatible(StructRole::StructuredHeading),
                    $(Self::$shared => Compatible(StructRole::$shared),)+
                    $(Self::$role => RoleMapping(StructRole::$mapped),)+
                }
            }
        }

        impl Primitive for StructRole2 {
            fn write_to(&self, out: &mut Buf) {
                self.to_name(&mut [0; 6]).write_to(out);
            }
        }
    };
}

role_two! {
    Document, Part, Sect, Div, NonStruct, P, Lbl, Span, Link, Annot, Form, Ruby, RB, RT, RP,
    Warichu, WT, WP, L, LI, LBody, Table, TR, TH, TD, THead, TBody, TFoot, Caption, Figure, Formula;
    DocumentFragment => Div, Aside => Div, Title => P, FENote => Note,
    Sub => Div, Em => Span, Strong => Span, Artifact => Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StructRole2Compat {
    Compatible(StructRole),
    RoleMapping(StructRole),
}

impl StructRole2Compat {
    pub fn into_pdf_1_7(self) -> Option<StructRole> {
        match self {
            Self::Compatible(role) => Some(role),
            Self::RoleMapping(_) => None,
        }
    }

    pub fn role(self) -> StructRole {
        match self {
            Self::Compatible(role) | Self::RoleMapping(role) => role,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LineHeight {
    Normal,
    Auto,
    Custom(f32),
}

impl Primitive for LineHeight {
    fn write_to(&self, out: &mut Buf) {
        match self {
            Self::Normal => Name(b"Normal").write_to(out),
            Self::Auto => Name(b"Auto").write_to(out),
            Self::Custom(value) => value.write_to(out),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphOrientationVertical {
    Auto,
    Angle(i32),
}

impl Primitive for GlyphOrientationVertical {
    fn write_to(&self, out: &mut Buf) {
        match self {
            Self::Auto => Name(b"Auto").write_to(out),
            Self::Angle(angle) => angle.write_to(out),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSpaceOperand<'a> {
    DeviceGray,
    DeviceRgb,
    DeviceCmyk,
    Pattern,
    Named(Name<'a>),
}

impl<'a> From<Name<'a>> for ColorSpaceOperand<'a> {
    fn from(name: Name<'a>) -> Self {
        Self::Named(name)
    }
}

impl Primitive for ColorSpaceOperand<'_> {
    fn write_to(&self, out: &mut Buf) {
        match self {
            Self::DeviceGray => Name(b"DeviceGray"),
            Self::DeviceRgb => Name(b"DeviceRGB"),
            Self::DeviceCmyk => Name(b"DeviceCMYK"),
            Self::Pattern => Name(b"Pattern"),
            Self::Named(name) => *name,
        }
        .write_to(out);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sides<T>([T; 4]);

impl<T> Sides<T> {
    pub fn from_array(values: [T; 4]) -> Self {
        Self(values)
    }
}

impl<T: Primitive> Primitive for Sides<T> {
    fn write_to(&self, out: &mut Buf) {
        self.0.write_to(out);
    }
}

macro_rules! pdf_flags {
    ($name:ident { $($variant:ident = $value:expr),+ $(,)? }) => {
        bitflags::bitflags! {
            #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
            pub struct $name: u32 {
                $(const $variant = $value;)+
            }
        }

        impl Primitive for $name {
            fn write_to(&self, out: &mut Buf) {
                self.bits().write_to(out);
            }
        }
    };
}

pdf_flags!(AnnotationFlags { PRINT = 1 << 2 });
pdf_flags!(FontFlags {
    FIXED_PITCH = 1,
    SERIF = 1 << 1,
    SYMBOLIC = 1 << 2,
    ITALIC = 1 << 6,
    SMALL_CAP = 1 << 17,
});
pdf_flags!(FormActionFlags {
    INCLUDE_EXCLUDE = 1,
    EXPORT_FORMAT = 1 << 2,
    GET_METHOD = 1 << 3,
    XFDF = 1 << 5,
    SUBMIT_PDF = 1 << 8,
    EXCLUDE_F_KEY = 1 << 11,
});
pdf_flags!(FieldFlags {
    READ_ONLY = 1,
    REQUIRED = 1 << 1,
    NO_EXPORT = 1 << 2,
    MULTILINE = 1 << 12,
    PASSWORD = 1 << 13,
    NO_TOGGLE_TO_OFF = 1 << 14,
    RADIO = 1 << 15,
    PUSHBUTTON = 1 << 16,
    COMBO = 1 << 17,
    EDIT = 1 << 18,
    MULTI_SELECT = 1 << 21,
    DO_NOT_SPELL_CHECK = 1 << 22,
    COMB = 1 << 24,
    RADIOS_IN_UNISON = 1 << 25,
});

#[derive(Clone, Copy, Debug)]
pub struct SystemInfo<'a> {
    pub registry: Str<'a>,
    pub ordering: Str<'a>,
    pub supplement: i32,
}

impl SystemInfo<'_> {
    pub(crate) fn write(self, entry: Obj<'_>) {
        entry
            .dict()
            .pair(Name(b"Registry"), self.registry)
            .pair(Name(b"Ordering"), self.ordering)
            .pair(Name(b"Supplement"), self.supplement);
    }
}

pub trait GlyphId: Copy + Into<u32> {
    const BYTES: usize;
}
impl GlyphId for u8 {
    const BYTES: usize = 1;
}
impl GlyphId for u16 {
    const BYTES: usize = 2;
}

pub struct UnicodeCmap<G = u16> {
    output: Buf,
    entries: Buf,
    count: usize,
    glyph: std::marker::PhantomData<G>,
}

impl<G: GlyphId> UnicodeCmap<G> {
    pub fn new(name: Name<'_>, info: SystemInfo<'_>) -> Self {
        let mut output = Buf::default();
        output.raw(
            b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo ",
        );
        info.write(Obj::new(
            &mut output,
            crate::Settings { pretty: false },
            0,
            crate::syntax::End::Value,
        ));
        output.raw(b" def\n/CMapName ");
        name.write_to(&mut output);
        output.raw(b" def\n/CMapType 2 def\n1 begincodespacerange\n<");
        for _ in 0..G::BYTES {
            output.raw(b"00");
        }
        output.raw(b"> <");
        for _ in 0..G::BYTES {
            output.raw(b"FF");
        }
        output.raw(b">\nendcodespacerange\n");
        Self {
            output,
            entries: Buf::with_capacity(2 * 1024),
            count: 0,
            glyph: std::marker::PhantomData,
        }
    }

    pub fn pair_with_multiple(&mut self, glyph: G, text: impl IntoIterator<Item = char>) {
        self.entries.raw(b"<");
        let glyph = glyph.into().to_be_bytes();
        for &byte in &glyph[glyph.len() - G::BYTES..] {
            self.entries.hex_byte(byte);
        }
        self.entries.raw(b"> <");
        for scalar in text {
            for &mut unit in scalar.encode_utf16(&mut [0; 2]) {
                for byte in unit.to_be_bytes() {
                    self.entries.hex_byte(byte);
                }
            }
        }
        self.entries.raw(b">\n");
        self.count += 1;
        if self.count == 100 {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.count != 0 {
            let _ = writeln!(self.output.bytes, "{} beginbfchar", self.count);
            self.output.raw(self.entries.as_slice());
            self.output.raw(b"endbfchar\n");
            self.entries.bytes.clear();
            self.count = 0;
        }
    }

    pub fn finish(mut self) -> Buf {
        self.flush();
        self.output
            .raw(b"endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
        self.output
    }
}

macro_rules! postscript {
    ($($operator:ident => $token:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug)]
        pub enum PostScriptOp<'a> {
            Integer(i32), Real(f32), If(&'a [Self]), IfElse(&'a [Self], &'a [Self]),
            $($operator),+
        }

        impl PostScriptOp<'_> {
            pub fn encode(program: &[Self]) -> Buf {
                let mut out = Buf::default();
                Self::procedure(program, &mut out);
                out
            }

            fn procedure(program: &[Self], out: &mut Buf) {
                out.raw(b"{ ");
                for op in program {
                    match op {
                        Self::Integer(value) => value.write_to(out),
                        Self::Real(value) => value.write_to(out),
                        Self::If(body) => {
                            Self::procedure(body, out);
                            out.raw(b" if");
                        }
                        Self::IfElse(valid, invalid) => {
                            Self::procedure(valid, out);
                            out.raw(b" ");
                            Self::procedure(invalid, out);
                            out.raw(b" ifelse");
                        }
                        $(Self::$operator => out.raw($token),)+
                    }
                    out.raw(b" ");
                }
                out.raw(b"}");
            }
        }
    };
}

postscript! {
    Abs => b"abs", Add => b"add", Atan => b"atan", Ceiling => b"ceiling", Cos => b"cos",
    Cvi => b"cvi", Cvr => b"cvr", Div => b"div", Exp => b"exp", Floor => b"floor",
    Idiv => b"idiv", Ln => b"ln", Log => b"log", Mod => b"mod", Mul => b"mul", Neg => b"neg",
    Round => b"round", Sin => b"sin", Sqrt => b"sqrt", Sub => b"sub", Truncate => b"truncate",
    And => b"and", Bitshift => b"bitshift", Eq => b"eq", False => b"false", Ge => b"ge", Gt => b"gt",
    Le => b"le", Lt => b"lt", Ne => b"ne", Not => b"not", Or => b"or", True => b"true", Xor => b"xor",
    Copy => b"copy", Dup => b"dup", Exch => b"exch", Index => b"index", Pop => b"pop", Roll => b"roll",
}
