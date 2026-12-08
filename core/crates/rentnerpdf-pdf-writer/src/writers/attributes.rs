use super::*;

dictionary_writers! {
    ListAttributes [b"O" => b"List"],
    TableAttributes [b"O" => b"Table"],
    LayoutAttributes [b"O" => b"Layout"],
}

pub struct AttributeArray<'a>(pub(super) Array<'a>);

impl AttributeArray<'_> {
    pub fn push(&mut self) -> Attributes<'_> {
        Attributes(self.0.push())
    }
}

pub struct Attributes<'a>(Obj<'a>);

impl<'a> Attributes<'a> {
    pub fn list(self) -> ListAttributes<'a> {
        self.0.start()
    }

    pub fn table(self) -> TableAttributes<'a> {
        self.0.start()
    }

    pub fn layout(self) -> LayoutAttributes<'a> {
        self.0.start()
    }
}

impl ListAttributes<'_> {
    fields! { list_numbering(ListNumbering) => b"ListNumbering" }
}

impl TableAttributes<'_> {
    fields! {
        row_span(i32) => b"RowSpan", col_span(i32) => b"ColSpan",
        scope(TableHeaderScope) => b"Scope", summary(TextStr<'_>) => b"Summary",
    }

    pub fn headers(&mut self) -> Array<'_> {
        self.insert(Name(b"Headers")).array()
    }
}

impl LayoutAttributes<'_> {
    fields! {
        placement(Placement) => b"Placement", writing_mode(WritingMode) => b"WritingMode",
        background_color([f32; 3]) => b"BackgroundColor", border_color(Sides<[f32; 3]>) => b"BorderColor",
        border_style(Sides<LayoutBorderStyle>) => b"BorderStyle", border_thickness(Sides<f32>) => b"BorderThickness",
        padding(Sides<f32>) => b"Padding", color([f32; 3]) => b"Color",
        space_before(f32) => b"SpaceBefore", space_after(f32) => b"SpaceAfter",
        start_indent(f32) => b"StartIndent", end_indent(f32) => b"EndIndent", text_indent(f32) => b"TextIndent",
        text_align(TextAlign) => b"TextAlign", width(f32) => b"Width", height(f32) => b"Height",
        bbox(Rect) => b"BBox", block_align(BlockAlign) => b"BlockAlign", inline_align(InlineAlign) => b"InlineAlign",
        table_border_style(Sides<LayoutBorderStyle>) => b"TBorderStyle", table_padding(Sides<f32>) => b"TPadding",
        column_count(i32) => b"ColumnCount", line_height(LineHeight) => b"LineHeight", baseline_shift(f32) => b"BaselineShift",
        text_decoration_type(TextDecorationType) => b"TextDecorationType",
        text_decoration_color([f32; 3]) => b"TextDecorationColor",
        text_decoration_thickness(f32) => b"TextDecorationThickness",
        glyph_orientation_vertical(GlyphOrientationVertical) => b"GlyphOrientationVertical",
    }

    pub fn column_gap(&mut self) -> TrackSizes<'_> {
        TrackSizes(self.insert(Name(b"ColumnGap")))
    }

    pub fn column_widths(&mut self) -> TrackSizes<'_> {
        TrackSizes(self.insert(Name(b"ColumnWidths")))
    }
}

pub struct TrackSizes<'a>(Obj<'a>);

impl<'a> TrackSizes<'a> {
    pub fn uniform(self, size: f32) {
        self.0.primitive(size);
    }

    pub fn individual(self) -> Array<'a> {
        self.0.array()
    }
}
