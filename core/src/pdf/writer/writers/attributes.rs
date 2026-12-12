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
    fields! { width(f32) => b"Width", height(f32) => b"Height", bbox(Rect) => b"BBox" }
}
