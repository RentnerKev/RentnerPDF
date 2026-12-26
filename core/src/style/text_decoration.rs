//! The lines under, over and through a text (CSS Text Decoration 4).

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::color::Rgba;
use super::decl::{TextDecorationLine, TextDecorationStyle};

/// One line, with the values of the element that asks for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextDecoration {
    pub(crate) line: TextDecorationLine,
    pub(crate) color: Rgba,
    pub(crate) style: TextDecorationStyle,
    /// In points; `None` takes the thickness from the font of the text.
    pub(crate) thickness: Option<f32>,
    /// From the baseline down to the top of an underline, in points; `None`
    /// puts it where the font of the text does.
    pub(crate) offset: Option<f32>,
    /// Of the element that asks for the line, in points: larger words in it
    /// do not make an underline thicker or move it.
    pub(crate) font_size: f32,
}

impl TextDecoration {
    /// Whether the line has the same place and shape as `other`.
    fn covers(&self, other: &Self) -> bool {
        Self {
            color: other.color,
            font_size: other.font_size,
            ..*self
        } == *other
    }

    /// Whether only the font decides about the shape and place of the line.
    pub(crate) fn is_plain(&self) -> bool {
        self.style == TextDecorationStyle::Solid
            && self.thickness.is_none()
            && self.offset.is_none()
    }

    fn key(&self) -> DecorationKey {
        let length = |value: Option<f32>| value.map(f32::to_bits);
        let Rgba { r, g, b, a } = self.color;
        DecorationKey {
            line: self.line,
            style: self.style,
            color: [r, g, b, a].map(f32::to_bits),
            thickness: length(self.thickness),
            offset: length(self.offset),
            font_size: self.font_size.to_bits(),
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
    fn keys(&self) -> impl Iterator<Item = DecorationKey> {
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
struct DecorationKey {
    line: TextDecorationLine,
    style: TextDecorationStyle,
    color: [u32; 4],
    thickness: Option<u32>,
    offset: Option<u32>,
    font_size: u32,
}
