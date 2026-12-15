use super::integer::IntegerBuffer;
use super::real::RealBuffer;
use super::syntax::End;
use super::types::{ColorSpaceOperand, LineCapStyle, LineJoinStyle, TextRenderingMode};
use super::writers::PropertyList;
use super::{Array, Buf, CidStr, GlyphStr, Name, Obj, Primitive, Settings};

#[derive(Default)]
struct CachedReal {
    bits: u32,
    len: u8,
    is_real: bool,
    bytes: [u8; 24],
}

pub struct Content {
    out: Buf,
    settings: Settings,
    saved_states: usize,
    last_tm_x: CachedReal,
    last_tm_y: CachedReal,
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
            last_tm_x: CachedReal::default(),
            last_tm_y: CachedReal::default(),
        }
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

    /// Formats `/font size Tf` into `buf` (and emits it to `self`), returning the written length
    /// so subsequent runs with the same font and size can emit it with a single slice copy.
    pub fn set_font_cached(&mut self, font: Name<'_>, size: f32, buf: &mut [u8; 48]) -> usize {
        self.operands_start();
        let start = self.out.bytes.len();
        font.write_to(&mut self.out);
        self.operand_separator();
        size.write_to(&mut self.out);
        self.operands_end(b"Tf");
        let slice = &self.out.bytes[start..];
        if slice.len() <= buf.len() {
            buf[..slice.len()].copy_from_slice(slice);
            slice.len()
        } else {
            0
        }
    }

    /// Emits a pre-formatted `/font size Tf` sequence produced by [`Self::set_font_cached`].
    #[inline]
    pub fn write_cached_font(&mut self, bytes: &[u8]) -> &mut Self {
        self.operands_start();
        self.out.raw(bytes);
        self
    }

    pub fn set_text_rendering_mode(&mut self, mode: TextRenderingMode) -> &mut Self {
        self.operand(mode, b"Tr")
    }

    pub fn set_text_matrix(&mut self, matrix: [f32; 6]) -> &mut Self {
        self.operands(matrix, b"Tm")
    }

    /// Writes `1 0 0 -1 x y Tm` without formatting the four constant elements,
    /// caching the formatted `x` and `y` coordinates across adjacent runs
    /// (such as columns in a table row or left-aligned lines).
    #[inline]
    pub fn set_flipped_text_matrix(&mut self, x: f32, y: f32) -> &mut Self {
        if self.settings.pretty {
            self.operands_start();
            self.out.token(b"1 0 0 -1");
            self.operand_separator();
            x.write_to(&mut self.out);
            self.operand_separator();
            y.write_to(&mut self.out);
            return self.operands_end(b"Tm");
        }
        self.out.bytes.reserve(64);
        if self.out.ends_in_regular_token() {
            self.out.bytes.push(b' ');
        }
        self.out.raw(b"1 0 0 -1 ");
        write_cached_real(&mut self.out, &mut self.last_tm_x, x);
        self.out.bytes.push(b' ');
        write_cached_real(&mut self.out, &mut self.last_tm_y, y);
        self.out.raw(b" Tm");
        self
    }

    /// Writes the closed axis-aligned rectangle path (`m l l l h`) while formatting
    /// each of the four coordinates only once.
    pub fn rect_path(&mut self, left: f32, top: f32, right: f32, bottom: f32) -> &mut Self {
        if self.settings.pretty {
            self.move_to(left, top);
            self.line_to(right, top);
            self.line_to(right, bottom);
            self.line_to(left, bottom);
            return self.close_path();
        }
        let mut l_buf = [0_u8; 24];
        let mut t_buf = [0_u8; 24];
        let mut r_buf = [0_u8; 24];
        let mut b_buf = [0_u8; 24];
        if let (Some(l), Some(t), Some(r), Some(b)) = (
            format_fast_f32(left, &mut self.out, &mut l_buf),
            format_fast_f32(top, &mut self.out, &mut t_buf),
            format_fast_f32(right, &mut self.out, &mut r_buf),
            format_fast_f32(bottom, &mut self.out, &mut b_buf),
        ) {
            self.out
                .bytes
                .reserve(2 * (l.len() + t.len() + r.len() + b.len()) + 20);
            self.out.token(l);
            self.out.bytes.push(b' ');
            self.out.raw(t);
            self.out.raw(b" m ");
            self.out.raw(r);
            self.out.bytes.push(b' ');
            self.out.raw(t);
            self.out.raw(b" l ");
            self.out.raw(r);
            self.out.bytes.push(b' ');
            self.out.raw(b);
            self.out.raw(b" l ");
            self.out.raw(l);
            self.out.bytes.push(b' ');
            self.out.raw(b);
            self.out.raw(b" l\nh");
            return self;
        }
        self.move_to(left, top);
        self.line_to(right, top);
        self.line_to(right, bottom);
        self.line_to(left, bottom);
        self.close_path()
    }

    pub fn show_glyphs(&mut self, bytes: &[u8], binary: bool) -> &mut Self {
        self.operand(GlyphStr { bytes, binary }, b"Tj")
    }

    /// Writes a slice of big-endian 16-bit CIDs directly as a `Tj` operator.
    #[inline]
    pub fn show_cids(&mut self, cids: &[u16], binary: bool) -> &mut Self {
        if self.settings.pretty {
            return self.operand(CidStr { cids, binary }, b"Tj");
        }
        // `CidStr` always terminates with `)` or `>`, neither of which is a
        // regular PDF token, so `Tj` needs no separator in compact mode.
        CidStr { cids, binary }.write_to(&mut self.out);
        self.out.raw(b"Tj");
        self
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

#[inline]
fn write_cached_real(out: &mut Buf, cache: &mut CachedReal, value: f32) {
    let bits = value.to_bits();
    if cache.len != 0 && cache.bits == bits {
        if cache.is_real {
            out.record_real(value.abs());
        }
        out.raw(&cache.bytes[..usize::from(cache.len)]);
        return;
    }
    if !value.is_finite() {
        out.record_real(f32::INFINITY);
        out.raw(b"0");
        return;
    }
    if value.fract() == 0.0 && value >= i32::MIN as f32 && value < 2_147_483_648.0 {
        let mut number = IntegerBuffer::default();
        let bytes = number.format_signed(value as i32);
        let len = bytes.len();
        if let Some(dst) = cache.bytes.get_mut(..len) {
            dst.copy_from_slice(bytes);
            cache.bits = bits;
            cache.len = len as u8;
            cache.is_real = false;
        }
        out.raw(bytes);
        return;
    }
    out.record_real(value.abs());
    let mut real = RealBuffer::default();
    if let Some(bytes) = real.format_finite(value) {
        let len = bytes.len();
        if let Some(dst) = cache.bytes.get_mut(..len) {
            dst.copy_from_slice(bytes);
            cache.bits = bits;
            cache.len = len as u8;
            cache.is_real = true;
        }
        out.raw(bytes);
    } else {
        use std::io::Write as _;
        let _ = write!(out.bytes, "{value}");
    }
}

#[inline]
fn format_fast_f32<'a>(value: f32, out: &mut Buf, dst: &'a mut [u8; 24]) -> Option<&'a [u8]> {
    if !value.is_finite() {
        return None;
    }
    if value.fract() == 0.0 && value >= i32::MIN as f32 && value < 2_147_483_648.0 {
        let mut number = IntegerBuffer::default();
        let bytes = number.format_signed(value as i32);
        let len = bytes.len();
        dst.get_mut(..len)?.copy_from_slice(bytes);
        return Some(&dst[..len]);
    }
    let mut real = RealBuffer::default();
    let bytes = real.format_finite(value)?;
    let len = bytes.len();
    dst.get_mut(..len)?.copy_from_slice(bytes);
    out.record_real(value.abs());
    Some(&dst[..len])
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

    pub fn show_glyphs(&mut self, bytes: &[u8], binary: bool) -> &mut Self {
        self.0.item(GlyphStr { bytes, binary });
        self
    }

    pub fn show_cids(&mut self, cids: &[u16], binary: bool) -> &mut Self {
        self.0.item(CidStr { cids, binary });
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
