//! The lines under, over and through a text (CSS Text Decoration 4).

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::color::Rgba;
use super::decl::{TextDecorationLine, TextDecorationStyle};
use crate::text::{FontStyle, FontVariation, ParagraphStyle};

/// One line, with the values of the element that asks for it.
#[derive(Debug, Clone)]
pub(crate) struct TextDecoration {
    pub(crate) line: TextDecorationLine,
    pub(crate) color: Rgba,
    pub(crate) style: TextDecorationStyle,
    /// In points; `None` takes the thickness from the font of the text.
    pub(crate) thickness: Option<f32>,
    /// From the baseline down to the top of an underline, in points; `None`
    /// puts it where the font of the text does.
    pub(crate) offset: Option<f32>,
    /// Of the element that asks for the line: words in it that are larger or
    /// in another font do not make the line thicker or move an underline.
    /// `None` if the line follows each word or no font decides about it.
    pub(crate) font: Option<DecorationFont>,
}

/// What selects a font and its size.
#[derive(Debug, Clone)]
pub(crate) struct DecorationFont {
    /// In points.
    pub(crate) size: f32,
    pub(super) families: Option<Arc<[Box<str>]>>,
    pub(super) weight: u16,
    pub(super) style: FontStyle,
    pub(super) stretch: f32,
    pub(super) variations: Option<Arc<[FontVariation]>>,
}

impl DecorationFont {
    /// The style of a text in this font.
    pub(crate) fn text_style(&self) -> ParagraphStyle {
        let families = self.families.as_deref().unwrap_or_default();
        ParagraphStyle {
            font_family: families.iter().map(|family| family.to_string()).collect(),
            font_weight: self.weight,
            font_style: self.style,
            font_stretch: self.stretch,
            font_variations: self.variations.as_deref().unwrap_or_default().to_vec(),
            font_size: self.size,
            ..ParagraphStyle::default()
        }
    }

    fn key(&self) -> FontKey<'_> {
        let axes = self.variations.as_deref().unwrap_or_default();
        FontKey {
            size: self.size.to_bits(),
            families: self.families.as_deref().unwrap_or_default(),
            weight: self.weight,
            style: self.style,
            stretch: self.stretch.to_bits(),
            variations: axes
                .iter()
                .map(|axis| (axis.tag, axis.value.to_bits()))
                .collect(),
        }
    }
}

impl TextDecoration {
    /// Whether the line has the same place and shape as `other`.
    fn covers(&self, other: &Self) -> bool {
        let color = other.key().color;
        DecorationKey {
            color,
            ..self.key()
        } == other.key()
    }

    /// Whether only the font decides about the shape and place of the line.
    pub(crate) fn is_plain(&self) -> bool {
        self.style == TextDecorationStyle::Solid
            && self.thickness.is_none()
            && self.offset.is_none()
    }

    /// Whether the font of the element that asks for the line decides about
    /// its thickness or the place of an underline.
    pub(super) fn takes_font(&self) -> bool {
        let is_placed = self.line != TextDecorationLine::Underline || self.offset.is_some();
        !self.is_plain() && !(self.thickness.is_some() && is_placed)
    }

    fn key(&self) -> DecorationKey<'_> {
        let length = |value: Option<f32>| value.map(f32::to_bits);
        let Rgba { r, g, b, a } = self.color;
        DecorationKey {
            line: self.line,
            style: self.style,
            color: [r, g, b, a].map(f32::to_bits),
            thickness: length(self.thickness),
            offset: length(self.offset),
            font: self.font.as_ref().map(DecorationFont::key),
        }
    }
}

/// The lines a text draws, in paint order: its own and those its ancestors
/// propagate to it (CSS Text Decoration 3, §2.1). A descendant cannot remove
/// them (`no-underline` only stops its own); absolutely positioned boxes do
/// not receive them.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextDecorations(Option<Arc<[TextDecoration]>>);

impl TextDecorations {
    pub(crate) fn as_slice(&self) -> &[TextDecoration] {
        self.0.as_deref().unwrap_or_default()
    }

    /// These lines and `line`, which takes the place of one it covers.
    pub(super) fn with(&self, line: TextDecoration) -> Self {
        let Some(lines) = self.0.as_deref() else {
            return Self(Some(Arc::new([line])));
        };
        let mut lines = lines.to_vec();
        match lines.iter_mut().find(|other| line.covers(other)) {
            Some(covered) => *covered = line,
            None => {
                let at = lines.partition_point(|other| other.line <= line.line);
                lines.insert(at, line);
            }
        }
        Self(Some(lines.into()))
    }

    /// What tells different lines apart.
    fn keys(&self) -> impl Iterator<Item = DecorationKey<'_>> {
        self.as_slice().iter().map(TextDecoration::key)
    }
}

impl PartialEq for TextDecorations {
    fn eq(&self, other: &Self) -> bool {
        self.keys().eq(other.keys())
    }
}

impl Eq for TextDecorations {}

impl Hash for TextDecorations {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_usize(self.as_slice().len());
        self.keys().for_each(|key| key.hash(state));
    }
}

#[derive(PartialEq, Eq, Hash)]
struct DecorationKey<'a> {
    line: TextDecorationLine,
    style: TextDecorationStyle,
    color: [u32; 4],
    thickness: Option<u32>,
    offset: Option<u32>,
    font: Option<FontKey<'a>>,
}

#[derive(PartialEq, Eq, Hash)]
struct FontKey<'a> {
    size: u32,
    families: &'a [Box<str>],
    weight: u16,
    style: FontStyle,
    stretch: u32,
    variations: Vec<([u8; 4], u32)>,
}
