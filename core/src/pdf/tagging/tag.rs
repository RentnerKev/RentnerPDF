//! Tags: the kind of a structure element and its attributes.

use std::marker::PhantomData;
use std::num::{NonZeroU16, NonZeroU32};

use crate::geometry::Rect;
use crate::pdf::surface::Location;
use crate::pdf::writer::types as pdf_types;

/// An identifier of a [`Tag`].
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct TagId(pub(crate) Vec<u8>);

impl<I: IntoIterator<Item = u8>> From<I> for TagId {
    fn from(value: I) -> Self {
        // Ids that the caller chooses are prefixed with a `U`, which tells them apart from the
        // ids that notes get automatically.
        let mut bytes = vec![b'U'];
        bytes.extend(value);
        TagId(bytes)
    }
}

impl TagId {
    /// The identifier as bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// The list numbering type.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum ListNumbering {
    /// No numbering.
    None,
    /// Solid circular bullets.
    Disc,
    /// Open circular bullets.
    Circle,
    /// Solid square bullets.
    Square,
    /// Decimal numbers.
    Decimal,
    /// Lowercase Roman numerals.
    LowerRoman,
    /// Uppercase Roman numerals.
    UpperRoman,
    /// Lowercase letters.
    LowerAlpha,
    /// Uppercase letters.
    UpperAlpha,
}

impl ListNumbering {
    pub(crate) fn to_pdf(self) -> pdf_types::ListNumbering {
        match self {
            Self::None => pdf_types::ListNumbering::None,
            Self::Disc => pdf_types::ListNumbering::Disc,
            Self::Circle => pdf_types::ListNumbering::Circle,
            Self::Square => pdf_types::ListNumbering::Square,
            Self::Decimal => pdf_types::ListNumbering::Decimal,
            Self::LowerRoman => pdf_types::ListNumbering::LowerRoman,
            Self::UpperRoman => pdf_types::ListNumbering::UpperRoman,
            Self::LowerAlpha => pdf_types::ListNumbering::LowerAlpha,
            Self::UpperAlpha => pdf_types::ListNumbering::UpperAlpha,
        }
    }
}

/// The scope of a table header cell.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum TableHeaderScope {
    /// The header cell refers to the row.
    Row,
    /// The header cell refers to the column.
    Column,
    /// The header cell refers to both the row and the column.
    Both,
}

impl TableHeaderScope {
    pub(crate) fn to_pdf(self) -> pdf_types::TableHeaderScope {
        match self {
            Self::Row => pdf_types::TableHeaderScope::Row,
            Self::Column => pdf_types::TableHeaderScope::Column,
            Self::Both => pdf_types::TableHeaderScope::Both,
        }
    }
}

/// The bounding box of a tag that encloses its visible content. If the content spans several
/// pages, the box should be omitted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    /// The index of the page of the bounding box.
    pub page_idx: usize,
    /// The rectangle that encloses the content, in the coordinates of the surface.
    pub rect: Rect,
}

impl BBox {
    /// A bounding box on a page.
    pub fn new(page_idx: usize, rect: Rect) -> Self {
        Self { page_idx, rect }
    }
}

/// The attributes of the kinds of tags that have table or layout attributes.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct Details {
    pub(crate) numbering: Option<ListNumbering>,
    pub(crate) summary: Option<String>,
    pub(crate) scope: Option<TableHeaderScope>,
    pub(crate) headers: Option<Vec<TagId>>,
    pub(crate) row_span: Option<NonZeroU32>,
    pub(crate) col_span: Option<NonZeroU32>,
    pub(crate) bbox: Option<BBox>,
    pub(crate) width: Option<f32>,
    pub(crate) height: Option<f32>,
}

/// A raw tag, which allows reading all attributes and writing the global ones.
#[derive(Clone, Debug, PartialEq)]
pub struct AnyTag {
    /// The location of the tag.
    pub location: Option<Location>,
    pub(crate) id: Option<TagId>,
    pub(crate) lang: Option<String>,
    pub(crate) alt_text: Option<String>,
    pub(crate) expanded: Option<String>,
    pub(crate) actual_text: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) level: Option<NonZeroU16>,
    pub(crate) details: Option<Box<Details>>,
}

impl AnyTag {
    pub(crate) const fn new() -> Self {
        Self {
            location: None,
            id: None,
            lang: None,
            alt_text: None,
            expanded: None,
            actual_text: None,
            title: None,
            level: None,
            details: None,
        }
    }

    fn details_mut(&mut self) -> &mut Details {
        self.details.get_or_insert_with(Box::default)
    }

    /// The tag id.
    pub fn id(&self) -> Option<&TagId> {
        self.id.as_ref()
    }

    /// Sets the tag id.
    pub fn set_id(&mut self, id: Option<TagId>) {
        self.id = id;
    }

    /// The language of the tag.
    pub fn lang(&self) -> Option<&str> {
        self.lang.as_deref()
    }

    /// Sets the language of the tag.
    pub fn set_lang(&mut self, lang: Option<String>) {
        self.lang = lang;
    }

    /// The alternate text that describes the content.
    pub fn alt_text(&self) -> Option<&str> {
        self.alt_text.as_deref()
    }

    /// Sets the alternate text that describes the content.
    pub fn set_alt_text(&mut self, alt_text: Option<String>) {
        self.alt_text = alt_text;
    }

    /// The expanded form of an abbreviation.
    pub fn expanded(&self) -> Option<&str> {
        self.expanded.as_deref()
    }

    /// Sets the expanded form of an abbreviation.
    pub fn set_expanded(&mut self, expanded: Option<String>) {
        self.expanded = expanded;
    }

    /// The text that the content actually stands for.
    pub fn actual_text(&self) -> Option<&str> {
        self.actual_text.as_deref()
    }

    /// Sets the text that the content actually stands for.
    pub fn set_actual_text(&mut self, actual_text: Option<String>) {
        self.actual_text = actual_text;
    }

    /// The title of a heading.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The level of a heading.
    pub fn level(&self) -> Option<NonZeroU16> {
        self.level
    }

    /// The numbering of a list.
    pub fn numbering(&self) -> Option<ListNumbering> {
        self.details.as_ref().and_then(|d| d.numbering)
    }

    /// The summary of a table.
    pub fn summary(&self) -> Option<&str> {
        self.details.as_ref().and_then(|d| d.summary.as_deref())
    }

    /// The scope of a table header cell.
    pub fn scope(&self) -> Option<TableHeaderScope> {
        self.details.as_ref().and_then(|d| d.scope)
    }

    /// The ids of the header cells of a table cell.
    pub fn headers(&self) -> Option<&[TagId]> {
        self.details.as_ref().and_then(|d| d.headers.as_deref())
    }

    /// The number of rows a table cell spans.
    pub fn row_span(&self) -> Option<NonZeroU32> {
        self.details.as_ref().and_then(|d| d.row_span)
    }

    /// The number of columns a table cell spans.
    pub fn col_span(&self) -> Option<NonZeroU32> {
        self.details.as_ref().and_then(|d| d.col_span)
    }

    /// The bounding box of the content.
    pub fn bbox(&self) -> Option<BBox> {
        self.details.as_ref().and_then(|d| d.bbox)
    }

    /// The width of the element.
    pub fn width(&self) -> Option<f32> {
        self.details.as_ref().and_then(|d| d.width)
    }

    /// The height of the element.
    pub fn height(&self) -> Option<f32> {
        self.details.as_ref().and_then(|d| d.height)
    }
}

/// A tag of a specific kind `T`, which gives access to the attributes of that kind.
///
/// ```
/// use std::num::NonZeroU32;
/// use rentnerpdf::pdf::tagging::{Tag, TagGroup, TagId, TagTree, TableHeaderScope};
///
/// let tag = Tag::TH(TableHeaderScope::Row)
///     .with_id(Some(TagId::from(*b"this id")))
///     .with_col_span(NonZeroU32::new(3))
///     .with_headers(Some([TagId::from(*b"parent id")]))
///     .with_width(Some(250.0));
/// let mut tree = TagTree::new();
/// tree.push(TagGroup::new(tag));
/// ```
#[derive(Clone, Debug, PartialEq)]
pub struct Tag<T> {
    inner: AnyTag,
    ty: PhantomData<T>,
}

impl<T> Tag<T> {
    pub(crate) const fn new() -> Self {
        Self {
            inner: AnyTag::new(),
            ty: PhantomData,
        }
    }

    /// The raw tag, which allows reading all attributes.
    pub fn as_any(&self) -> &AnyTag {
        &self.inner
    }

    /// The raw tag, which allows reading all attributes and writing the global ones.
    pub fn as_any_mut(&mut self) -> &mut AnyTag {
        &mut self.inner
    }
}

/// Reads and writes of the attributes every tag has.
macro_rules! global_attributes {
    ($([$($generic:tt)*] $ty:ty;)+) => {$(
        impl $($generic)* $ty {
            /// The tag id.
            pub fn id(&self) -> Option<&TagId> {
                self.as_any().id()
            }

            /// Sets the tag id.
            pub fn set_id(&mut self, id: Option<TagId>) {
                self.as_any_mut().set_id(id);
            }

            /// Sets the tag id.
            pub fn with_id(mut self, id: Option<TagId>) -> Self {
                self.set_id(id);
                self
            }

            /// The language of the tag.
            pub fn lang(&self) -> Option<&str> {
                self.as_any().lang()
            }

            /// Sets the language of the tag.
            pub fn set_lang(&mut self, lang: Option<String>) {
                self.as_any_mut().set_lang(lang);
            }

            /// Sets the language of the tag.
            pub fn with_lang(mut self, lang: Option<String>) -> Self {
                self.set_lang(lang);
                self
            }

            /// The alternate text that describes the content, for example of a star symbol.
            pub fn alt_text(&self) -> Option<&str> {
                self.as_any().alt_text()
            }

            /// Sets the alternate text that describes the content.
            pub fn set_alt_text(&mut self, alt_text: Option<String>) {
                self.as_any_mut().set_alt_text(alt_text);
            }

            /// Sets the alternate text that describes the content.
            pub fn with_alt_text(mut self, alt_text: Option<String>) -> Self {
                self.set_alt_text(alt_text);
                self
            }

            /// The expanded form of an abbreviation.
            pub fn expanded(&self) -> Option<&str> {
                self.as_any().expanded()
            }

            /// Sets the expanded form of an abbreviation.
            pub fn set_expanded(&mut self, expanded: Option<String>) {
                self.as_any_mut().set_expanded(expanded);
            }

            /// Sets the expanded form of an abbreviation.
            pub fn with_expanded(mut self, expanded: Option<String>) -> Self {
                self.set_expanded(expanded);
                self
            }

            /// The text that the content actually stands for, for example of curves that draw
            /// a word.
            pub fn actual_text(&self) -> Option<&str> {
                self.as_any().actual_text()
            }

            /// Sets the text that the content actually stands for.
            pub fn set_actual_text(&mut self, actual_text: Option<String>) {
                self.as_any_mut().set_actual_text(actual_text);
            }

            /// Sets the text that the content actually stands for.
            pub fn with_actual_text(mut self, actual_text: Option<String>) -> Self {
                self.set_actual_text(actual_text);
                self
            }

            /// The location of the tag, which validation errors report.
            pub fn location(&self) -> Option<Location> {
                self.as_any().location
            }

            /// Sets the location of the tag.
            pub fn set_location(&mut self, location: Option<Location>) {
                self.as_any_mut().location = location;
            }

            /// Sets the location of the tag.
            pub fn with_location(mut self, location: Option<Location>) -> Self {
                self.set_location(location);
                self
            }
        }
    )+};
}

global_attributes! {
    [<T>] Tag<T>;
    [] TagKind;
}

/// Defines the tag kinds: the marker types in [`kind`], the variants of [`TagKind`] and the
/// constants that make a tag of each kind without required attributes.
macro_rules! tag_kinds {
    ($($name:ident $(= $constant:ident)?, $doc:literal;)+) => {
        /// The marker types of the kinds of tags.
        pub mod kind {
            $(
                #[doc = $doc]
                #[derive(Clone, Debug, PartialEq)]
                pub struct $name;
            )+
        }

        /// A tag for group nodes.
        #[derive(Clone, Debug, PartialEq)]
        pub enum TagKind {
            $(
                #[doc = $doc]
                $name(Tag<kind::$name>),
            )+
        }

        impl TagKind {
            /// The raw tag, which allows reading all attributes.
            pub fn as_any(&self) -> &AnyTag {
                match self {
                    $(Self::$name(tag) => tag.as_any(),)+
                }
            }

            /// The raw tag, which allows reading all attributes and writing the global ones.
            pub fn as_any_mut(&mut self) -> &mut AnyTag {
                match self {
                    $(Self::$name(tag) => tag.as_any_mut(),)+
                }
            }
        }

        $(
            impl From<Tag<kind::$name>> for TagKind {
                fn from(value: Tag<kind::$name>) -> Self {
                    Self::$name(value)
                }
            }
        )+

        tag_kinds!(@constants $($name $(= $constant)?, $doc;)+);
    };
    (@constants) => {};
    (@constants $name:ident = $constant:ident, $doc:literal; $($rest:tt)*) => {
        tag_kinds!(@constants $($rest)*);
    };
    (@constants $name:ident, $doc:literal; $($rest:tt)*) => {
        impl Tag<kind::$name> {
            #[doc = $doc]
            #[allow(non_upper_case_globals)]
            pub const $name: Tag<kind::$name> = Tag::new();
        }
        tag_kinds!(@constants $($rest)*);
    };
}

// The kinds with `= custom` are constructed by a function that takes their required attribute.
tag_kinds! {
    Part, "A part of a document that may contain several articles or sections.";
    Article, "An article with largely self-contained content.";
    Section, "A section of a larger document.";
    Div, "A generic block-level grouping element.";
    BlockQuote, "A paragraph-level quote.";
    Caption, "An image or figure caption; it follows the content it describes.";
    TOC, "A table of contents, which consists of TOCIs or nested TOCs.";
    TOCI, "An item of the table of contents.";
    Index, "The index of the key terms of the document.";
    P, "A paragraph.";
    Hn = custom, "A heading of level `n`, with a title that PDF/UA requires.";
    L = custom, "A list; it consists of an optional caption and list items.";
    LI, "A list item; it consists of an optional label and a body.";
    Lbl, "The label of a list item or other element, such as a bullet or a number.";
    LBody, "The body of a list item.";
    Table, "A table, which consists of rows, optionally in head, body and foot groups.";
    TR, "A table row.";
    TH = custom, "A table header cell.";
    TD, "A table data cell.";
    THead, "The header rows of a table.";
    TBody, "The body rows of a table.";
    TFoot, "The footer rows of a table.";
    Span, "An inline span of text with the same properties.";
    InlineQuote, "An inline quote.";
    Note, "A footnote or endnote.";
    Reference, "A reference to a note or to other content of the document.";
    BibEntry, "An entry of a bibliography.";
    Code, "Computer code.";
    Link, "A link; it contains the content of the link and its annotation.";
    Annot, "A reference to an annotation that is not a link or a widget.";
    Figure = custom, "A graphic, which PDF/UA requires alternate text for.";
    Formula = custom, "A mathematical formula, which PDF/UA requires alternate text for.";
    Form, "An interactive form field.";
    NonStruct, "A grouping element without structural significance.";
    Datetime, "A date or time.";
    Terms, "A list of terms.";
    Title, "A title.";
    Strong, "Content with strong importance, usually bold text.";
    Em, "Emphasized content, usually italic text.";
}

impl Tag<kind::Hn> {
    /// A heading of level `level` with an optional title; PDF/UA requires the title.
    #[allow(non_snake_case)]
    pub fn Hn(level: NonZeroU16, title: Option<String>) -> Self {
        let mut tag = Self::new();
        tag.inner.level = Some(level);
        tag.inner.title = title;
        tag
    }

    /// The level of the heading.
    pub fn level(&self) -> NonZeroU16 {
        self.inner.level.unwrap_or(NonZeroU16::MIN)
    }

    /// Sets the level of the heading.
    pub fn set_level(&mut self, level: NonZeroU16) {
        self.inner.level = Some(level);
    }

    /// Sets the level of the heading.
    pub fn with_level(mut self, level: NonZeroU16) -> Self {
        self.set_level(level);
        self
    }

    /// The title of the heading.
    pub fn title(&self) -> Option<&str> {
        self.inner.title()
    }

    /// Sets the title of the heading.
    pub fn set_title(&mut self, title: Option<String>) {
        self.inner.title = title;
    }

    /// Sets the title of the heading.
    pub fn with_title(mut self, title: Option<String>) -> Self {
        self.set_title(title);
        self
    }
}

impl Tag<kind::L> {
    /// A list with the given numbering. PDF/UA requires it; it is written for every list.
    #[allow(non_snake_case)]
    pub fn L(numbering: ListNumbering) -> Self {
        let mut tag = Self::new();
        tag.set_numbering(numbering);
        tag
    }

    /// The numbering of the list.
    pub fn numbering(&self) -> ListNumbering {
        self.inner.numbering().unwrap_or(ListNumbering::None)
    }

    /// Sets the numbering of the list.
    pub fn set_numbering(&mut self, numbering: ListNumbering) {
        self.inner.details_mut().numbering = Some(numbering);
    }

    /// Sets the numbering of the list.
    pub fn with_numbering(mut self, numbering: ListNumbering) -> Self {
        self.set_numbering(numbering);
        self
    }
}

/// The accessors of the table cell attributes.
macro_rules! cell_attributes {
    ($($kind:ident),+) => {$(
        impl Tag<kind::$kind> {
            /// The ids of the header cells of this cell. A header cell can have ids of
            /// header cells too, so that headers form a hierarchy.
            pub fn headers(&self) -> Option<&[TagId]> {
                self.inner.headers()
            }

            /// Sets the ids of the header cells of this cell.
            pub fn set_headers(&mut self, headers: Option<impl IntoIterator<Item = TagId>>) {
                self.inner.details_mut().headers = headers.map(|ids| ids.into_iter().collect());
            }

            /// Sets the ids of the header cells of this cell.
            pub fn with_headers(mut self, headers: Option<impl IntoIterator<Item = TagId>>) -> Self {
                self.set_headers(headers);
                self
            }

            /// The number of rows the cell spans.
            pub fn row_span(&self) -> Option<NonZeroU32> {
                self.inner.row_span()
            }

            /// Sets the number of rows the cell spans.
            pub fn set_row_span(&mut self, row_span: Option<NonZeroU32>) {
                self.inner.details_mut().row_span = row_span;
            }

            /// Sets the number of rows the cell spans.
            pub fn with_row_span(mut self, row_span: Option<NonZeroU32>) -> Self {
                self.set_row_span(row_span);
                self
            }

            /// The number of columns the cell spans.
            pub fn col_span(&self) -> Option<NonZeroU32> {
                self.inner.col_span()
            }

            /// Sets the number of columns the cell spans.
            pub fn set_col_span(&mut self, col_span: Option<NonZeroU32>) {
                self.inner.details_mut().col_span = col_span;
            }

            /// Sets the number of columns the cell spans.
            pub fn with_col_span(mut self, col_span: Option<NonZeroU32>) -> Self {
                self.set_col_span(col_span);
                self
            }
        }
    )+};
}

cell_attributes!(TH, TD);

impl Tag<kind::TH> {
    /// A header cell with the given scope.
    #[allow(non_snake_case)]
    pub fn TH(scope: TableHeaderScope) -> Self {
        let mut tag = Self::new();
        tag.set_scope(scope);
        tag
    }

    /// The scope of the header cell.
    pub fn scope(&self) -> TableHeaderScope {
        self.inner.scope().unwrap_or(TableHeaderScope::Column)
    }

    /// Sets the scope of the header cell.
    pub fn set_scope(&mut self, scope: TableHeaderScope) {
        self.inner.details_mut().scope = Some(scope);
    }

    /// Sets the scope of the header cell.
    pub fn with_scope(mut self, scope: TableHeaderScope) -> Self {
        self.set_scope(scope);
        self
    }
}

impl Tag<kind::Table> {
    /// The summary of the table.
    pub fn summary(&self) -> Option<&str> {
        self.inner.summary()
    }

    /// Sets the summary of the table.
    pub fn set_summary(&mut self, summary: Option<String>) {
        self.inner.details_mut().summary = summary;
    }

    /// Sets the summary of the table.
    pub fn with_summary(mut self, summary: Option<String>) -> Self {
        self.set_summary(summary);
        self
    }
}

impl Tag<kind::Figure> {
    /// A figure with alternate text, which PDF/UA requires.
    #[allow(non_snake_case)]
    pub fn Figure(alt_text: Option<String>) -> Self {
        let mut tag = Self::new();
        tag.inner.alt_text = alt_text;
        tag
    }
}

impl Tag<kind::Formula> {
    /// A formula with alternate text, which PDF/UA requires.
    #[allow(non_snake_case)]
    pub fn Formula(alt_text: Option<String>) -> Self {
        let mut tag = Self::new();
        tag.inner.alt_text = alt_text;
        tag
    }
}

/// The accessors of the layout attributes for the size and the bounding box.
macro_rules! size_attributes {
    ($($kind:ident),+) => {$(
        impl Tag<kind::$kind> {
            /// The width of the element.
            pub fn width(&self) -> Option<f32> {
                self.inner.width()
            }

            /// Sets the width of the element.
            pub fn set_width(&mut self, width: Option<f32>) {
                self.inner.details_mut().width = width;
            }

            /// Sets the width of the element.
            pub fn with_width(mut self, width: Option<f32>) -> Self {
                self.set_width(width);
                self
            }

            /// The height of the element.
            pub fn height(&self) -> Option<f32> {
                self.inner.height()
            }

            /// Sets the height of the element.
            pub fn set_height(&mut self, height: Option<f32>) {
                self.inner.details_mut().height = height;
            }

            /// Sets the height of the element.
            pub fn with_height(mut self, height: Option<f32>) -> Self {
                self.set_height(height);
                self
            }
        }
    )+};
}

size_attributes!(Table, TH, TD, Figure, Formula);

/// The accessors of the bounding box.
macro_rules! bbox_attribute {
    ($($kind:ident),+) => {$(
        impl Tag<kind::$kind> {
            /// The bounding box of the content of the element.
            pub fn bbox(&self) -> Option<BBox> {
                self.inner.bbox()
            }

            /// Sets the bounding box of the content of the element.
            pub fn set_bbox(&mut self, bbox: Option<BBox>) {
                self.inner.details_mut().bbox = bbox;
            }

            /// Sets the bounding box of the content of the element.
            pub fn with_bbox(mut self, bbox: Option<BBox>) -> Self {
                self.set_bbox(bbox);
                self
            }
        }
    )+};
}

bbox_attribute!(Table, Figure, Formula);

impl TagKind {
    /// The title of a heading.
    pub fn title(&self) -> Option<&str> {
        self.as_any().title()
    }

    /// The level of a heading.
    pub fn level(&self) -> Option<NonZeroU16> {
        self.as_any().level()
    }

    /// The numbering of a list.
    pub fn numbering(&self) -> Option<ListNumbering> {
        self.as_any().numbering()
    }

    /// The summary of a table.
    pub fn summary(&self) -> Option<&str> {
        self.as_any().summary()
    }

    /// The scope of a table header cell.
    pub fn scope(&self) -> Option<TableHeaderScope> {
        self.as_any().scope()
    }

    /// The ids of the header cells of a table cell.
    pub fn headers(&self) -> Option<&[TagId]> {
        self.as_any().headers()
    }

    /// The number of rows a table cell spans.
    pub fn row_span(&self) -> Option<NonZeroU32> {
        self.as_any().row_span()
    }

    /// The number of columns a table cell spans.
    pub fn col_span(&self) -> Option<NonZeroU32> {
        self.as_any().col_span()
    }

    /// The bounding box of the content.
    pub fn bbox(&self) -> Option<BBox> {
        self.as_any().bbox()
    }

    /// The width of the element.
    pub fn width(&self) -> Option<f32> {
        self.as_any().width()
    }

    /// The height of the element.
    pub fn height(&self) -> Option<f32> {
        self.as_any().height()
    }
}
