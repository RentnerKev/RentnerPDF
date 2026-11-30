//! Document model of the pagination spike: the subset of the planned IR that
//! matters for fragmentation.

/// Stable identifier of a content item, used for completeness checks.
pub type ItemId = u32;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSpec {
    pub width: f32,
    pub height: f32,
    pub margin: f32,
    pub header_height: f32,
    pub footer_height: f32,
}

impl PageSpec {
    pub const A4: Self = Self {
        width: 595.0,
        height: 842.0,
        margin: 56.0,
        header_height: 24.0,
        footer_height: 24.0,
    };

    pub fn content_width(&self) -> f32 {
        self.width - 2.0 * self.margin
    }

    pub fn content_top(&self) -> f32 {
        self.margin + self.header_height
    }

    pub fn content_height(&self) -> f32 {
        self.height - 2.0 * self.margin - self.header_height - self.footer_height
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub font_size: f32,
    pub line_height: f32,
}

impl TextStyle {
    pub const BODY: Self = Self {
        font_size: 10.0,
        line_height: 14.0,
    };
    pub const HEADING: Self = Self {
        font_size: 16.0,
        line_height: 22.0,
    };
    pub const SMALL: Self = Self {
        font_size: 9.0,
        line_height: 12.0,
    };
}

#[derive(Debug, Clone)]
pub enum Content {
    /// Breaks between lines, honoring widows and orphans.
    Paragraph {
        id: ItemId,
        text: String,
        style: TextStyle,
    },
    /// Never split and kept with the following item.
    Heading {
        id: ItemId,
        text: String,
        style: TextStyle,
    },
    /// Atomic box such as an image or SVG.
    Image {
        id: ItemId,
        height: f32,
    },
    /// Children are kept on one page if they fit on an empty page.
    Keep {
        id: ItemId,
        children: Vec<Content>,
    },
    /// Nested vertical flow.
    Block {
        id: ItemId,
        children: Vec<Content>,
    },
    /// One flex line laid out by Taffy; atomic in this spike.
    FlexRow {
        id: ItemId,
        gap: f32,
        children: Vec<FlexChild>,
    },
    Table(Table),
    PageBreak,
}

#[derive(Debug, Clone)]
pub struct FlexChild {
    pub grow: f32,
    pub basis: Option<f32>,
    pub content: FlexContent,
}

#[derive(Debug, Clone)]
pub enum FlexContent {
    Text {
        id: ItemId,
        text: String,
        style: TextStyle,
    },
    Image {
        id: ItemId,
        height: f32,
    },
}

#[derive(Debug, Clone)]
pub struct Table {
    pub id: ItemId,
    /// Relative column widths (`fr` units).
    pub columns: Vec<f32>,
    pub header: Vec<String>,
    pub rows: Vec<Row>,
    /// Adds "brought forward" and "carried forward" rows at page breaks.
    pub running_totals: bool,
    pub style: TextStyle,
    pub padding: f32,
}

#[derive(Debug, Clone)]
pub struct Row {
    pub id: ItemId,
    pub cells: Vec<String>,
    /// Integer minor units; summed for running totals.
    pub amount_cents: i64,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub page: PageSpec,
    pub header_text: String,
    pub body: Vec<Content>,
}
