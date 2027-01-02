//! The boxes of the tree: their kind, their children, their breaks and the
//! rarely used extras.

use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use crate::display::{Fill, LinkTarget};
use crate::forms::FieldBox;
use crate::layout::background::BackgroundImage;
use crate::layout::box_style::{BoxStyle, Display};
use crate::layout::columns::UsedColumns;
use crate::layout::flow::Flow;
use crate::layout::geometry::Layout;
use crate::layout::image::ImageLeaf;
use crate::layout::paint_style::Decoration;
use crate::layout::structure::BoxTag;
use crate::layout::table::TableBox;
use crate::layout::template::{Numbering, Variants};
use crate::navigation::Navigation;
use crate::style::{
    BreakBetween, BreakInside, ColumnRole, ComputedStyle, Gradient, LengthOrAuto, NodeStyle,
    Position,
};

type MarkerAssignment = (usize, Arc<str>);

/// Index of a node in the [`BoxTree`] arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BoxId(pub(super) NonZeroU32);

impl BoxId {
    pub(in crate::layout) fn index(self) -> usize {
        (self.0.get() - 1) as usize
    }

    pub(in crate::layout) fn from_index(index: usize) -> Self {
        let encoded = u32::try_from(index)
            .ok()
            .and_then(|index| NonZeroU32::new(index.checked_add(1)?));
        Self(encoded.unwrap_or(NonZeroU32::MAX))
    }
}

/// A break opportunity's rule between two siblings (CSS `break-before` /
/// `break-after`), reduced to what pages and columns need.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Break {
    #[default]
    Auto,
    Avoid,
    /// The content goes on in the next column.
    Column,
    Page,
    /// A page break after which the content goes on with a left page, one
    /// with an even number in the document.
    Left,
    /// The same with a right page, one with an odd number.
    Right,
}

impl Break {
    /// Only a box in a column can start the next one.
    pub(super) fn from_style(value: Option<BreakBetween>, in_column: bool) -> Self {
        match value {
            Some(BreakBetween::Column) if in_column => Self::Column,
            None | Some(BreakBetween::Auto | BreakBetween::Column) => Self::Auto,
            Some(BreakBetween::Avoid | BreakBetween::AvoidPage) => Self::Avoid,
            Some(BreakBetween::Page | BreakBetween::All) => Self::Page,
            Some(BreakBetween::Left) => Self::Left,
            Some(BreakBetween::Right) => Self::Right,
        }
    }

    /// What this rule and `later`, that of a box further on in the document,
    /// ask for at the same break opportunity: a forced break wins over
    /// `avoid`, which wins over `auto`. A break to a left or right page wins
    /// over a plain one, that over a break to the next column, and the later
    /// of two breaks to a left or right page over the earlier (CSS
    /// Fragmentation 3, §4.1).
    pub(in crate::layout) fn join(self, later: Self) -> Self {
        match (self, later) {
            (_, Self::Left | Self::Right) => later,
            (Self::Left | Self::Right, _) => self,
            (Self::Page, _) | (_, Self::Page) => Self::Page,
            (Self::Column, _) | (_, Self::Column) => Self::Column,
            (Self::Avoid, _) | (_, Self::Avoid) => Self::Avoid,
            (Self::Auto, Self::Auto) => Self::Auto,
        }
    }

    pub(in crate::layout) fn is_forced(self) -> bool {
        matches!(self, Self::Column | Self::Page | Self::Left | Self::Right)
    }

    /// What is left of this rule outside of the box with the columns.
    pub(in crate::layout) fn outside_columns(self) -> Self {
        match self {
            Self::Column => Self::Auto,
            rule => rule,
        }
    }

    /// Whether the content after this break may go on with a page that has
    /// an `odd` number in the document, or needs a blank one before it.
    pub(in crate::layout) fn allows_page(self, odd: bool) -> bool {
        match self {
            Self::Left => !odd,
            Self::Right => odd,
            Self::Auto | Self::Avoid | Self::Column | Self::Page => true,
        }
    }
}

/// Fragmentation properties of one box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::layout) struct Breaks {
    pub(in crate::layout) before: Break,
    pub(in crate::layout) after: Break,
    /// `break-inside: avoid`: keep the box on one page, or in one column, if
    /// it fits there.
    pub(in crate::layout) avoid_inside: bool,
    pub(in crate::layout) widows: u16,
    pub(in crate::layout) orphans: u16,
}

impl Breaks {
    pub(super) fn from_style(style: &NodeStyle, computed: &ComputedStyle) -> Self {
        let in_column = style.columns == ColumnRole::Inside;
        Self {
            before: Break::from_style(computed.break_before, in_column),
            after: Break::from_style(computed.break_after, in_column),
            avoid_inside: match computed.break_inside {
                Some(BreakInside::Avoid | BreakInside::AvoidPage) => true,
                Some(BreakInside::AvoidColumn) => in_column,
                Some(BreakInside::Auto) | None => false,
            },
            widows: style.widows,
            orphans: style.orphans,
        }
    }
}

pub(in crate::layout) enum BoxKind {
    /// A page box or view: its children are laid out by its display type.
    Container,
    /// A text node: index into [`BoxTree::texts`].
    Text(u32),
    /// An image node: an atomic replaced box.
    Image(Box<ImageLeaf>),
    /// A form field without children: text, a list or a box to tick. Boxed,
    /// so that it does not enlarge every node.
    Field(Box<FieldLeaf>),
    /// A table node: its children are its rows in visual order, laid out
    /// by the table algorithm (`layout/table`).
    Table(Box<TableBox>),
}

/// The content of a form field, in points.
#[derive(Clone, Copy)]
pub(in crate::layout) struct FieldLeaf {
    pub(in crate::layout) min_width: f32,
    pub(in crate::layout) width: f32,
    pub(in crate::layout) height: f32,
    /// The place of the first line of text.
    pub(in crate::layout) baseline: Option<f32>,
    /// Whether the text is in the middle of a field that is higher.
    pub(in crate::layout) is_centered: bool,
}

impl FieldLeaf {
    /// The place of the first line of text in a content box of `height`.
    pub(in crate::layout) fn baseline_in(&self, height: f32) -> Option<f32> {
        let above = if self.is_centered {
            (height - self.height) / 2.0
        } else {
            0.0
        };
        self.baseline.map(|baseline| above + baseline)
    }
}

/// Inline storage for small child lists (up to 5 on 64-bit, up to 2 on 32-bit
/// WASM) at the exact size of `Vec<BoxId>`, avoiding heap allocations for
/// single-child table cells and small containers.
#[derive(Clone, Default)]
pub(in crate::layout) enum BoxChildren {
    #[default]
    Empty,
    One(BoxId),
    Two([BoxId; 2]),
    #[cfg(not(target_pointer_width = "32"))]
    Three([BoxId; 3]),
    #[cfg(not(target_pointer_width = "32"))]
    Four([BoxId; 4]),
    #[cfg(not(target_pointer_width = "32"))]
    Five([BoxId; 5]),
    Many(Box<[BoxId]>),
}

impl BoxChildren {
    pub(in crate::layout) fn as_slice(&self) -> &[BoxId] {
        match self {
            Self::Empty => &[],
            Self::One(id) => std::slice::from_ref(id),
            Self::Two(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Three(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Four(ids) => ids,
            #[cfg(not(target_pointer_width = "32"))]
            Self::Five(ids) => ids,
            Self::Many(ids) => ids,
        }
    }
}

impl std::ops::Deref for BoxChildren {
    type Target = [BoxId];

    fn deref(&self) -> &[BoxId] {
        self.as_slice()
    }
}

impl<'a> IntoIterator for &'a BoxChildren {
    type Item = &'a BoxId;
    type IntoIter = std::slice::Iter<'a, BoxId>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl FromIterator<BoxId> for BoxChildren {
    fn from_iter<T: IntoIterator<Item = BoxId>>(iter: T) -> Self {
        let mut iter = iter.into_iter();
        let Some(a) = iter.next() else {
            return Self::Empty;
        };
        let Some(b) = iter.next() else {
            return Self::One(a);
        };
        let Some(c) = iter.next() else {
            return Self::Two([a, b]);
        };
        #[cfg(target_pointer_width = "32")]
        {
            let (lower, _) = iter.size_hint();
            let mut vec = Vec::with_capacity(3 + lower);
            vec.extend([a, b, c]);
            vec.extend(iter);
            Self::Many(vec.into_boxed_slice())
        }
        #[cfg(not(target_pointer_width = "32"))]
        {
            let Some(d) = iter.next() else {
                return Self::Three([a, b, c]);
            };
            let Some(e) = iter.next() else {
                return Self::Four([a, b, c, d]);
            };
            let Some(f) = iter.next() else {
                return Self::Five([a, b, c, d, e]);
            };
            let (lower, _) = iter.size_hint();
            let mut vec = Vec::with_capacity(6 + lower);
            vec.extend([a, b, c, d, e, f]);
            vec.extend(iter);
            Self::Many(vec.into_boxed_slice())
        }
    }
}

pub(in crate::layout) struct BoxNode {
    /// Sizing properties for this node; lengths are resolved to points, `%`
    /// and `calc()` stay relative. Boxes converted from the same inputs
    /// share one style (a data table's cells of one column, for example),
    /// so a box costs a pointer instead of a whole layout style.
    pub(in crate::layout) style: Rc<BoxStyle>,
    pub(in crate::layout) kind: BoxKind,
    /// Children in layout order: document order, sorted by `order` in flex
    /// and grid containers. Absolutely positioned and `display: none`
    /// children are included; sizing skips them in normal flow.
    pub(in crate::layout) children: BoxChildren,
    pub(in crate::layout) parent: Option<BoxId>,
    /// Position among the IR parent's children (the page index for roots),
    /// for IR paths in errors and diagnostics.
    pub(in crate::layout) child_index: u32,
    /// Vertical offset of the in-flow children when painting: the free
    /// space above a table cell's content (`vertical-align`).
    pub(in crate::layout) content_offset: f32,
    pub(in crate::layout) breaks: Breaks,
    /// Background and borders; `None` when the box paints neither, as
    /// most boxes do.
    pub(in crate::layout) decoration: Option<Rc<Decoration>>,
    pub(in crate::layout) font_size: f32,
    /// Unrounded layout, relative to the parent's border box
    /// (relative to the containing block for absolutely positioned boxes).
    pub(in crate::layout) layout: Layout,
    /// How pagination treats the box; set after sizing.
    pub(in crate::layout) flow: Flow,
    /// Whether the box or a descendant sets markers or has text with
    /// placeholders, so the walk after pagination visits it.
    pub(in crate::layout) dynamic: bool,
    /// `false` for `visibility: hidden`: nothing of the box is painted, but
    /// what is in it can be visible.
    pub(in crate::layout) visible: bool,
    /// Whether the box or one in it has an aspect ratio, hidden boxes and
    /// positioned ones inside aside: its width can depend on its height.
    pub(in crate::layout) holds_ratio: bool,
    pub(super) extras: Option<Box<BoxExtras>>,
}

/// Properties used by relatively few nodes. Allocate them on first use.
#[derive(Default)]
pub(super) struct BoxExtras {
    /// Absolutely positioned boxes whose containing block this node is.
    pub(super) hoisted: Vec<BoxId>,
    pub(super) nav: Option<Box<Navigation>>,
    pub(super) field: Option<Arc<FieldBox>>,
    pub(super) markers: Option<Box<[MarkerAssignment]>>,
    /// Tagged documents: the role, alt text, language and header scope of
    /// the box's IR node; `None` for generated boxes and untagged documents.
    pub(super) tag: Option<Box<BoxTag>>,
    pub(super) relative: Option<Box<[LengthOrAuto; 4]>>,
    /// The columns that the content flows in; set by sizing.
    pub(super) columns: Option<Box<UsedColumns>>,
    /// IR path suffix used by generated boxes.
    pub(super) generated: Option<&'static str>,
}

impl BoxNode {
    pub(super) fn extras_mut(&mut self) -> &mut BoxExtras {
        self.extras.get_or_insert_with(Box::default)
    }

    pub(in crate::layout) fn nav(&self) -> Option<&Navigation> {
        self.extras.as_ref()?.nav.as_deref()
    }

    /// Where the box links to, if it is visible.
    pub(in crate::layout) fn link(&self) -> Option<&LinkTarget> {
        self.nav().filter(|_| self.visible)?.link.as_ref()
    }

    /// The form field that the box is, if it is visible.
    pub(in crate::layout) fn field(&self) -> Option<&Arc<FieldBox>> {
        let field = self.extras.as_ref()?.field.as_ref();
        field.filter(|_| self.visible)
    }

    pub(in crate::layout) fn tag(&self) -> Option<&BoxTag> {
        self.extras.as_ref()?.tag.as_deref()
    }

    pub(in crate::layout) fn markers(&self) -> Option<&[MarkerAssignment]> {
        self.extras.as_ref()?.markers.as_deref()
    }

    pub(in crate::layout) fn relative(&self) -> Option<&[LengthOrAuto; 4]> {
        self.extras.as_ref()?.relative.as_deref()
    }

    pub(in crate::layout) fn columns(&self) -> Option<&UsedColumns> {
        self.extras.as_ref()?.columns.as_deref()
    }

    pub(in crate::layout) fn set_columns(&mut self, columns: Option<UsedColumns>) {
        if columns.is_some() || self.extras.is_some() {
            self.extras_mut().columns = columns.map(Box::new);
        }
    }

    pub(in crate::layout) fn generated(&self) -> Option<&'static str> {
        self.extras.as_ref()?.generated
    }

    pub(in crate::layout) fn hoisted(&self) -> &[BoxId] {
        self.extras.as_ref().map_or(&[], |extras| &extras.hoisted)
    }

    pub(in crate::layout) fn clear_hoisted(&mut self) {
        if let Some(extras) = &mut self.extras {
            extras.hoisted.clear();
        }
    }

    pub(in crate::layout) fn extend_hoisted(&mut self, hoisted: &[BoxId]) {
        if !hoisted.is_empty() {
            self.extras_mut().hoisted.extend_from_slice(hoisted);
        }
    }

    pub(in crate::layout) fn is_out_of_flow(&self) -> bool {
        self.style.position == Position::Absolute
    }

    pub(in crate::layout) fn is_hidden(&self) -> bool {
        self.style.display == Display::None
    }

    /// Whether an opacity or a transform applies to the box together with
    /// everything in it.
    pub(in crate::layout) fn is_group(&self) -> bool {
        self.style.opacity < 1.0 || self.style.transform.is_some()
    }

    pub(in crate::layout) fn text_index(&self) -> Option<u32> {
        match self.kind {
            BoxKind::Text(index) => Some(index),
            BoxKind::Container | BoxKind::Image(_) | BoxKind::Field(_) | BoxKind::Table(_) => None,
        }
    }

    /// The asset an image or SVG box shows.
    pub(in crate::layout) fn image_asset(&self) -> Option<u32> {
        match &self.kind {
            BoxKind::Image(image) => Some(image.asset),
            BoxKind::Container | BoxKind::Text(_) | BoxKind::Field(_) | BoxKind::Table(_) => None,
        }
    }

    pub(in crate::layout) fn is_text(&self) -> bool {
        matches!(self.kind, BoxKind::Text(_))
    }

    pub(in crate::layout) fn table(&self) -> Option<&TableBox> {
        match &self.kind {
            BoxKind::Table(table) => Some(table),
            BoxKind::Container | BoxKind::Text(_) | BoxKind::Image(_) | BoxKind::Field(_) => None,
        }
    }
}

/// One page template: the IR page whose content flows over as many pages of
/// this size as it needs.
pub(in crate::layout) struct PageTemplate {
    pub(in crate::layout) root: BoxId,
    /// One past the last content node, before any header or footer nodes.
    pub(in crate::layout) content_end: usize,
    pub(in crate::layout) width: f32,
    pub(in crate::layout) height: f32,
    /// Top and bottom of the page's content box (inside the page padding);
    /// headers and footers take their space from it.
    pub(in crate::layout) content_top: f32,
    pub(in crate::layout) content_bottom: f32,
    pub(in crate::layout) background: Option<Fill>,
    /// Painted over the background color, once per page.
    pub(in crate::layout) gradient: Option<Arc<Gradient>>,
    /// Painted over the gradient, once per page.
    pub(in crate::layout) image: Option<Arc<BackgroundImage>>,
    /// The opacity of each page with everything on it.
    pub(in crate::layout) opacity: f32,
    /// How far content, headers and footers move right on even pages of the
    /// document when the template mirrors its margins (`mirrorMargins`):
    /// the right padding minus the left one; 0 otherwise.
    pub(in crate::layout) mirror_shift: f32,
    /// Headers, footers and letterheads of the template and its variants.
    pub(in crate::layout) variants: Variants,
    pub(in crate::layout) numbering: Numbering,
}
