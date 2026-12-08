use crate::syntax::End;
use crate::types::{ColorSpaceOperand, LineCapStyle, LineJoinStyle, TextRenderingMode};
use crate::writers::PropertyList;
use crate::{Array, Buf, Name, Obj, Primitive, Settings, Str};

pub struct Content {
    out: Buf,
    settings: Settings,
    saved_states: usize,
}

macro_rules! commands {
    ($($method:ident => $operator:literal),+ $(,)?) => {$(
        pub fn $method(&mut self) -> &mut Self {
            self.operator($operator)
        }
    )+};
}

macro_rules! numeric_commands {
    ($($method:ident($($arg:ident),+) => $operator:literal),+ $(,)?) => {$(
        pub fn $method(&mut self, $($arg: f32),+) -> &mut Self {
            self.operands([$($arg),+], $operator)
        }
    )+};
}

impl Content {
    pub fn with_settings(settings: Settings) -> Self {
        Self {
            out: Buf::with_capacity(1024),
            settings,
            saved_states: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.out.len()
    }

    pub fn is_empty(&self) -> bool {
        self.out.is_empty()
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.out.as_slice()
    }

    pub fn state_nesting_depth(&self) -> usize {
        self.saved_states
    }

    pub fn finish(mut self) -> Buf {
        if self.out.last() == Some(&b'\n') {
            self.out.bytes.pop();
        }
        self.out
    }

    fn operator(&mut self, operator: &[u8]) -> &mut Self {
        finish_operator(&mut self.out, self.settings, operator, false);
        self
    }

    fn operands_start(&mut self) {
        if self.settings.pretty && !self.out.is_empty() {
            self.out.raw(b"\n");
        }
    }

    fn operand_separator(&mut self) {
        if self.settings.pretty {
            self.out.raw(b" ");
        }
    }

    fn operands_end(&mut self, operator: &[u8]) -> &mut Self {
        finish_operator(&mut self.out, self.settings, operator, true);
        self
    }

    fn operand(&mut self, operand: impl Primitive, operator: &[u8]) -> &mut Self {
        self.operands_start();
        operand.write_to(&mut self.out);
        self.operands_end(operator)
    }

    fn operands<T: Primitive>(
        &mut self,
        operands: impl IntoIterator<Item = T>,
        operator: &[u8],
    ) -> &mut Self {
        self.operands_start();
        for (index, operand) in operands.into_iter().enumerate() {
            if index != 0 {
                self.operand_separator();
            }
            operand.write_to(&mut self.out);
        }
        self.operands_end(operator)
    }

    commands! {
        close_path => b"h", stroke => b"S", fill_nonzero => b"f", fill_even_odd => b"f*",
        fill_nonzero_and_stroke => b"B", fill_even_odd_and_stroke => b"B*",
        end_path => b"n", clip_nonzero => b"W", clip_even_odd => b"W*",
        begin_text => b"BT", end_text => b"ET", end_marked_content => b"EMC",
    }

    numeric_commands! {
        move_to(x, y) => b"m", line_to(x, y) => b"l",
        cubic_to(x1, y1, x2, y2, x3, y3) => b"c",
        rect(x, y, width, height) => b"re",
        set_line_width(width) => b"w", set_miter_limit(limit) => b"M",
        set_stroke_gray(gray) => b"G", set_fill_gray(gray) => b"g",
        set_stroke_rgb(r, g, b) => b"RG", set_fill_rgb(r, g, b) => b"rg",
        set_stroke_cmyk(c, m, y, k) => b"K", set_fill_cmyk(c, m, y, k) => b"k",
    }

    pub fn save_state(&mut self) -> &mut Self {
        self.saved_states += 1;
        self.operator(b"q")
    }

    pub fn restore_state(&mut self) -> &mut Self {
        self.saved_states = self.saved_states.saturating_sub(1);
        self.operator(b"Q")
    }

    pub fn set_line_cap(&mut self, cap: LineCapStyle) -> &mut Self {
        self.operand(cap, b"J")
    }

    pub fn set_line_join(&mut self, join: LineJoinStyle) -> &mut Self {
        self.operand(join, b"j")
    }

    pub fn set_dash_pattern(
        &mut self,
        array: impl IntoIterator<Item = f32>,
        phase: f32,
    ) -> &mut Self {
        self.operands_start();
        Obj::new(&mut self.out, self.settings, 0, End::Value)
            .array()
            .items(array);
        self.operand_separator();
        phase.write_to(&mut self.out);
        self.operands_end(b"d")
    }

    pub fn set_parameters(&mut self, dictionary: Name<'_>) -> &mut Self {
        self.operand(dictionary, b"gs")
    }

    pub fn transform(&mut self, matrix: [f32; 6]) -> &mut Self {
        self.operands(matrix, b"cm")
    }

    pub fn set_font(&mut self, font: Name<'_>, size: f32) -> &mut Self {
        self.operands_start();
        font.write_to(&mut self.out);
        self.operand_separator();
        size.write_to(&mut self.out);
        self.operands_end(b"Tf")
    }

    pub fn set_text_rendering_mode(&mut self, mode: TextRenderingMode) -> &mut Self {
        self.operand(mode, b"Tr")
    }

    pub fn set_text_matrix(&mut self, matrix: [f32; 6]) -> &mut Self {
        self.operands(matrix, b"Tm")
    }

    pub fn show(&mut self, text: Str<'_>) -> &mut Self {
        self.operand(text, b"Tj")
    }

    pub fn show_positioned(&mut self) -> ShowPositioned<'_> {
        self.operands_start();
        ShowPositioned {
            out: &mut self.out,
            settings: self.settings,
        }
    }

    pub fn start_color_glyph(&mut self, width: f32) -> &mut Self {
        self.operands([width, 0.0], b"d0")
    }

    pub fn set_stroke_color_space<'a>(
        &mut self,
        space: impl Into<ColorSpaceOperand<'a>>,
    ) -> &mut Self {
        self.operand(space.into(), b"CS")
    }

    pub fn set_fill_color_space<'a>(
        &mut self,
        space: impl Into<ColorSpaceOperand<'a>>,
    ) -> &mut Self {
        self.operand(space.into(), b"cs")
    }

    pub fn set_stroke_color(&mut self, color: impl IntoIterator<Item = f32>) -> &mut Self {
        self.operands(color, b"SCN")
    }

    pub fn set_fill_color(&mut self, color: impl IntoIterator<Item = f32>) -> &mut Self {
        self.operands(color, b"scn")
    }

    pub fn set_stroke_pattern(
        &mut self,
        tint: impl IntoIterator<Item = f32>,
        name: Name<'_>,
    ) -> &mut Self {
        self.pattern(tint, name, b"SCN")
    }

    pub fn set_fill_pattern(
        &mut self,
        tint: impl IntoIterator<Item = f32>,
        name: Name<'_>,
    ) -> &mut Self {
        self.pattern(tint, name, b"scn")
    }

    fn pattern(
        &mut self,
        tint: impl IntoIterator<Item = f32>,
        name: Name<'_>,
        operator: &[u8],
    ) -> &mut Self {
        self.operands_start();
        for component in tint {
            component.write_to(&mut self.out);
            self.operand_separator();
        }
        name.write_to(&mut self.out);
        self.operands_end(operator)
    }

    pub fn shading(&mut self, shading: Name<'_>) -> &mut Self {
        self.operand(shading, b"sh")
    }

    pub fn x_object(&mut self, name: Name<'_>) -> &mut Self {
        self.operand(name, b"Do")
    }

    pub fn begin_marked_content(&mut self, tag: Name<'_>) -> &mut Self {
        self.operand(tag, b"BMC")
    }

    pub fn begin_marked_content_with_properties(&mut self, tag: Name<'_>) -> MarkContent<'_> {
        self.operands_start();
        tag.write_to(&mut self.out);
        self.operand_separator();
        MarkContent {
            out: &mut self.out,
            settings: self.settings,
        }
    }
}

fn finish_operator(out: &mut Buf, settings: Settings, operator: &[u8], has_operands: bool) {
    if !out.is_empty() && (settings.pretty || out.ends_in_regular_token()) {
        out.raw(if has_operands { b" " } else { b"\n" });
    }
    out.raw(operator);
}

pub struct ShowPositioned<'a> {
    out: &'a mut Buf,
    settings: Settings,
}

impl ShowPositioned<'_> {
    pub fn items(&mut self) -> PositionedItems<'_> {
        PositionedItems(Obj::new(self.out, self.settings, 0, End::Value).array())
    }
}

impl Drop for ShowPositioned<'_> {
    fn drop(&mut self) {
        finish_operator(self.out, self.settings, b"TJ", true);
    }
}

pub struct PositionedItems<'a>(Array<'a>);

impl PositionedItems<'_> {
    pub fn adjust(&mut self, adjustment: f32) -> &mut Self {
        self.0.item(adjustment);
        self
    }

    pub fn show(&mut self, text: Str<'_>) -> &mut Self {
        self.0.item(text);
        self
    }
}

pub struct MarkContent<'a> {
    out: &'a mut Buf,
    settings: Settings,
}

impl MarkContent<'_> {
    pub fn properties(&mut self) -> PropertyList<'_> {
        Obj::new(self.out, self.settings, 0, End::Value).start()
    }
}

impl Drop for MarkContent<'_> {
    fn drop(&mut self) {
        finish_operator(self.out, self.settings, b"BDC", true);
    }
}
