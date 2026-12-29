//! Render-local style storage shared by the style traversal and box builder.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{BuildHasher, Hash, Hasher, RandomState};
use std::num::NonZeroU32;
use std::sync::{Arc, LazyLock};

use super::inherited::{ColumnRole, Inherited, InheritedLineHeight};
use super::{ListMarker, Rgba, StyledInline, TableStyle, TextStyle};
use crate::error::{Error, ErrorCode};
use crate::ir::{OverflowWrap, WordBreak};
use crate::style::computed::ComputedStyle;
use crate::style::decl::Direction;
use crate::style::text_decoration::TextDecorations;
use crate::text::{FontVariation, NumericVariants, TextWrapMode, Truncation, WhiteSpaceCollapse};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ComputedId(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct TextStyleId(NonZeroU32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct InlineStyleId(NonZeroU32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TableStyleId(NonZeroU32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListMarkerId(NonZeroU32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ColorId(u32);

impl ComputedId {
    /// The style of a node without classes and typed properties.
    pub(crate) const UNSTYLED: Self = Self(0);
}

pub(super) const UNSTYLED: ComputedId = ComputedId::UNSTYLED;
static DEFAULT_STYLE: LazyLock<Arc<ComputedStyle>> = LazyLock::new(Arc::default);

/// The compact style record for a node in the flattened layout traversal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NodeStyle {
    pub(crate) computed: ComputedId,
    /// The node's font size in points; em lengths resolve against it.
    pub(crate) font_size: f32,
    /// The node's color for currentColor borders and backgrounds.
    pub(crate) color: ColorId,
    pub(crate) widows: u16,
    pub(crate) orphans: u16,
    pub(crate) direction: Direction,
    pub(crate) columns: ColumnRole,
    /// `false` for `visibility: hidden`: the box keeps its space.
    pub(crate) visible: bool,
    pub(crate) text: Option<TextStyleId>,
    pub(crate) inline: Option<InlineStyleId>,
    pub(crate) table: Option<TableStyleId>,
    /// The marker of a list item.
    pub(crate) marker: Option<ListMarkerId>,
}

pub(crate) struct StylePools {
    computed: Vec<Arc<ComputedStyle>>,
    text: Vec<TextStyle>,
    inline: Vec<Box<[StyledInline]>>,
    tables: Vec<TableStyle>,
    markers: Vec<ListMarker>,
    colors: Vec<Rgba>,
}

impl StylePools {
    pub(crate) fn computed(&self, id: ComputedId) -> &ComputedStyle {
        &self.computed[id.0 as usize]
    }

    pub(crate) fn text(&self, id: TextStyleId) -> &TextStyle {
        &self.text[id.0.get() as usize - 1]
    }

    pub(crate) fn inline(&self, id: InlineStyleId) -> &[StyledInline] {
        &self.inline[id.0.get() as usize - 1]
    }

    pub(crate) fn table(&self, id: TableStyleId) -> &TableStyle {
        &self.tables[id.0.get() as usize - 1]
    }

    pub(crate) fn marker(&self, id: ListMarkerId) -> &ListMarker {
        &self.markers[id.0.get() as usize - 1]
    }

    pub(crate) fn color(&self, id: ColorId) -> Rgba {
        self.colors[id.0 as usize]
    }

    #[cfg(test)]
    pub(crate) fn computed_mut(&mut self, id: ComputedId) -> &mut ComputedStyle {
        Arc::make_mut(&mut self.computed[id.0 as usize])
    }
}

/// A style's cheap scalar key. Families and variations are checked by value
/// within the matching bucket, without cloning their allocations on hits.
#[derive(PartialEq, Eq)]
struct TextKey {
    font_sources: u64,
    font_size: u32,
    font_stretch: u32,
    letter_spacing: u32,
    text_indent: [u32; 2],
    line_height: Option<u32>,
    font_weight: u16,
    font_style: u8,
    font_synthesis: u8,
    direction: Option<Direction>,
    text_align: Option<u8>,
    transform: u8,
    white_space_collapse: WhiteSpaceCollapse,
    text_wrap_mode: TextWrapMode,
    word_break: WordBreak,
    overflow_wrap: OverflowWrap,
    hyphens: u8,
    wrap: u8,
    numeric: NumericVariants,
    color: [u32; 4],
    decorations: TextDecorations,
    truncation: Truncation,
}

/// Every text node hashes its key: the values go to the hasher in one piece
/// instead of one by one, and what few texts have only where they have it.
impl Hash for TextKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Self {
            font_sources,
            font_size,
            font_stretch,
            letter_spacing,
            text_indent,
            line_height,
            font_weight,
            font_style,
            font_synthesis,
            direction,
            text_align,
            transform,
            white_space_collapse,
            text_wrap_mode,
            word_break,
            overflow_wrap,
            hyphens,
            wrap,
            numeric,
            color,
            decorations,
            truncation,
        } = self;
        let pair = |low: u32, high: u32| u64::from(low) | u64::from(high) << 32;
        let [weight_low, weight_high] = font_weight.to_le_bytes();
        let words = [
            *font_sources,
            pair(*font_size, *font_stretch),
            pair(*letter_spacing, line_height.unwrap_or(u32::MAX)),
            pair(text_indent[0], text_indent[1]),
            pair(color[0], color[1]),
            pair(color[2], color[3]),
            u64::from_le_bytes([
                weight_low,
                weight_high,
                *font_style,
                *font_synthesis,
                direction.map_or(u8::MAX, |direction| direction as u8),
                text_align.unwrap_or(u8::MAX),
                *transform,
                *hyphens,
            ]),
            u64::from_le_bytes([
                *wrap,
                *white_space_collapse as u8,
                *text_wrap_mode as u8,
                *word_break as u8,
                *overflow_wrap as u8,
                0,
                0,
                0,
            ]),
        ];
        u64::hash_slice(&words, state);
        if *numeric != NumericVariants::default() {
            numeric.hash(state);
        }
        if !decorations.as_slice().is_empty() {
            decorations.hash(state);
        }
        if *truncation != Truncation::default() {
            truncation.hash(state);
        }
    }
}

impl TextKey {
    fn new(style: &Inherited, hashes: &RandomState) -> Self {
        let font_sources = if style.font_family.is_none() && style.font_variations.is_none() {
            0
        } else {
            let mut sources = hashes.build_hasher();
            style.font_family.as_deref().hash(&mut sources);
            for axis in style.font_variations.as_deref().unwrap_or(&[]) {
                axis.tag.hash(&mut sources);
                axis.value.to_bits().hash(&mut sources);
            }
            sources.finish()
        };
        Self {
            font_sources,
            font_size: style.font_size.to_bits(),
            font_stretch: style.font_stretch.to_bits(),
            letter_spacing: style.letter_spacing().to_bits(),
            text_indent: [
                style.text_indent.points.to_bits(),
                style.text_indent.percent.to_bits(),
            ],
            line_height: match style.line_height {
                InheritedLineHeight::Normal => None,
                InheritedLineHeight::Multiplier(scale) => Some((scale * style.font_size).to_bits()),
                InheritedLineHeight::Points(points) => Some(points.to_bits()),
            },
            font_weight: style.font_weight,
            font_style: style.font_style as u8,
            font_synthesis: style.font_synthesis as u8,
            direction: if style.dir.auto {
                None
            } else {
                style.dir.direction
            },
            text_align: style.text_align.map(|align| align as u8),
            transform: style.text_transform as u8,
            white_space_collapse: style.white_space_collapse,
            text_wrap_mode: style.text_wrap_mode,
            word_break: style.word_break,
            overflow_wrap: style.overflow_wrap,
            hyphens: style.hyphens as u8,
            wrap: style.text_wrap_style as u8,
            numeric: style.numeric,
            color: color_key(style.color),
            decorations: style.decorations.clone(),
            truncation: style.truncation,
        }
    }
}

struct TextEntry {
    id: TextStyleId,
    families: Option<Arc<[Box<str>]>>,
    variations: Option<Arc<[FontVariation]>>,
}

fn color_key(color: Rgba) -> [u32; 4] {
    [
        color.r.to_bits(),
        color.g.to_bits(),
        color.b.to_bits(),
        color.a.to_bits(),
    ]
}

pub(super) struct StyleBuilder {
    pub(super) pools: StylePools,
    texts: HashMap<TextKey, Vec<TextEntry>>,
    colors: HashMap<[u32; 4], ColorId>,
    /// The color of the node before: most nodes have the same one.
    last_color: Option<([u32; 4], ColorId)>,
}

impl StyleBuilder {
    pub(super) fn new() -> Self {
        Self {
            pools: StylePools {
                computed: vec![Arc::clone(&DEFAULT_STYLE)],
                text: Vec::new(),
                inline: Vec::new(),
                tables: Vec::new(),
                markers: Vec::new(),
                colors: Vec::new(),
            },
            texts: HashMap::new(),
            colors: HashMap::new(),
            last_color: None,
        }
    }

    pub(super) fn add_computed(
        &mut self,
        computed: Arc<ComputedStyle>,
    ) -> Result<ComputedId, Error> {
        let id = ComputedId(index(self.pools.computed.len())?);
        self.pools.computed.push(computed);
        Ok(id)
    }

    pub(super) fn add_table(&mut self, table: TableStyle) -> Result<TableStyleId, Error> {
        let id = TableStyleId(next_nonzero_index(self.pools.tables.len())?);
        self.pools.tables.push(table);
        Ok(id)
    }

    pub(super) fn add_marker(&mut self, marker: ListMarker) -> Result<ListMarkerId, Error> {
        let id = ListMarkerId(next_nonzero_index(self.pools.markers.len())?);
        self.pools.markers.push(marker);
        Ok(id)
    }

    pub(super) fn add_inline(
        &mut self,
        spans: Box<[StyledInline]>,
    ) -> Result<InlineStyleId, Error> {
        let id = InlineStyleId(next_nonzero_index(self.pools.inline.len())?);
        self.pools.inline.push(spans);
        Ok(id)
    }

    pub(super) fn node(
        &mut self,
        inherited: &Inherited,
        computed: ComputedId,
        text: bool,
    ) -> Result<NodeStyle, Error> {
        Ok(NodeStyle {
            computed,
            font_size: inherited.font_size,
            color: self.color(inherited.color)?,
            widows: inherited.widows,
            orphans: inherited.orphans,
            direction: inherited.layout_direction(),
            columns: inherited.columns,
            visible: inherited.visible,
            text: text.then(|| self.text(inherited)).transpose()?,
            inline: None,
            table: None,
            marker: None,
        })
    }

    fn color(&mut self, color: Rgba) -> Result<ColorId, Error> {
        let key = color_key(color);
        if let Some((last, id)) = self.last_color
            && last == key
        {
            return Ok(id);
        }
        let id = match self.colors.entry(key) {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let id = ColorId(index(self.pools.colors.len())?);
                self.pools.colors.push(color);
                *entry.insert(id)
            }
        };
        self.last_color = Some((key, id));
        Ok(id)
    }

    pub(super) fn text(&mut self, inherited: &Inherited) -> Result<TextStyleId, Error> {
        if let Some(id) = inherited.cached_text_style.get() {
            return Ok(id);
        }
        let key = TextKey::new(inherited, self.texts.hasher());
        let entries = self.texts.entry(key).or_default();
        if let Some(entry) = entries.iter().find(|entry| {
            entry.families.as_deref() == inherited.font_family.as_deref()
                && entry.variations.as_deref() == inherited.font_variations.as_deref()
        }) {
            inherited.cached_text_style.set(Some(entry.id));
            return Ok(entry.id);
        }
        let id = TextStyleId(next_nonzero_index(self.pools.text.len())?);
        self.pools.text.push(inherited.text_style());
        entries.push(TextEntry {
            id,
            families: inherited.font_family.clone(),
            variations: inherited.font_variations.clone(),
        });
        inherited.cached_text_style.set(Some(id));
        Ok(id)
    }
}

fn style_limit() -> Error {
    Error::new(ErrorCode::LimitExceeded, "too many layout styles")
}

fn index(len: usize) -> Result<u32, Error> {
    u32::try_from(len).map_err(|_| style_limit())
}

fn next_nonzero_index(len: usize) -> Result<NonZeroU32, Error> {
    index(len)?
        .checked_add(1)
        .and_then(NonZeroU32::new)
        .ok_or_else(style_limit)
}
