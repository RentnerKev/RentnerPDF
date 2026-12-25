//! Variable fonts: the axes of a registered face and the instance a
//! paragraph style selects from it (CSS Fonts 4, §5.2 and §6.2).
//!
//! `font-weight` sets `wght`, `font-stretch` sets `wdth`, `font-style`
//! sets `ital` (italic) or `slnt` (oblique, −14°) and upright text sets
//! both to 0, the font size sets
//! `opsz` (`font-optical-sizing: auto`, in CSS pixels) and
//! `font-variation-settings` overrides any axis last. Values are clamped
//! to each axis's range; axes at their default value are dropped, so the
//! default instance of a variable font is the font itself.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::fonts::sfnt::{FontRef, Location, Tag};

use super::super::style::{FontStyle, ParagraphStyle};

/// The CSS oblique angle without an explicit angle: 14 degrees, which is
/// `slnt = -14` (positive `slnt` leans left).
const DEFAULT_OBLIQUE_SLANT: f32 = -14.0;

/// CSS pixels per point: `opsz` is set in CSS pixels.
const PIXELS_PER_POINT: f32 = 4.0 / 3.0;

pub(crate) const WEIGHT: [u8; 4] = *b"wght";
pub(crate) const WIDTH: [u8; 4] = *b"wdth";
pub(crate) const ITALIC: [u8; 4] = *b"ital";
pub(crate) const SLANT: [u8; 4] = *b"slnt";
pub(crate) const OPTICAL_SIZE: [u8; 4] = *b"opsz";

/// A variation axis of a face, in user space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Axis {
    pub(crate) tag: [u8; 4],
    pub(crate) min: f32,
    pub(crate) default: f32,
    pub(crate) max: f32,
}

impl Axis {
    fn clamp(&self, value: f32) -> f32 {
        if value.is_nan() {
            return self.default;
        }
        // `+ 0.0` turns a negative zero into zero, so equal positions hash
        // equally.
        value.clamp(self.min, self.max) + 0.0
    }
}

/// The axes of a face; empty for a static font.
pub(super) fn axes(font: &FontRef<'_>) -> Vec<Axis> {
    font.variation_axes()
        .map(|axis| Axis {
            tag: *axis.tag().get(),
            min: axis.min_value(),
            default: axis.default_value(),
            max: axis.max_value(),
        })
        .filter(|axis| axis.min <= axis.default && axis.default <= axis.max)
        .collect()
}

/// One axis position in user space.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AxisValue {
    pub(crate) tag: [u8; 4],
    pub(crate) value: f32,
}

impl PartialEq for AxisValue {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag && self.value.to_bits() == other.value.to_bits()
    }
}

impl Eq for AxisValue {}

impl Hash for AxisValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.tag.hash(state);
        self.value.to_bits().hash(state);
    }
}

/// The axis positions of a face instance, sorted by tag, without axes at
/// their default; empty for a static font and a default instance.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct Variation(Option<Arc<[AxisValue]>>);

impl Variation {
    /// The default instance (and every static font).
    #[cfg(test)]
    pub(crate) const DEFAULT: Self = Self(None);

    pub(crate) fn is_default(&self) -> bool {
        self.0.is_none()
    }

    pub(crate) fn values(&self) -> &[AxisValue] {
        self.0.as_deref().unwrap_or(&[])
    }

    /// The instance of a face with `axes` for `style`, where `slant` is the
    /// slant font matching chose for the face.
    pub(crate) fn for_style(axes: &[Axis], style: &ParagraphStyle, slant: FontStyle) -> Self {
        if axes.is_empty() {
            return Self::default();
        }
        let mut values: Vec<AxisValue> = Vec::new();
        let mut set = |tag: [u8; 4], value: f32| {
            let Some(axis) = axes.iter().find(|axis| axis.tag == tag) else {
                return false;
            };
            let value = axis.clamp(value);
            match values.iter_mut().find(|known| known.tag == tag) {
                Some(known) => known.value = value,
                None => values.push(AxisValue { tag, value }),
            }
            true
        };
        set(WEIGHT, f32::from(style.font_weight));
        set(WIDTH, style.font_stretch);
        match (style.font_style, slant) {
            // A default instance can be italic or slanted itself.
            (FontStyle::Normal, _) | (_, FontStyle::Normal) => {
                set(ITALIC, 0.0);
                set(SLANT, 0.0);
            }
            (FontStyle::Italic, _) => {
                if !set(ITALIC, 1.0) {
                    set(SLANT, DEFAULT_OBLIQUE_SLANT);
                }
            }
            (FontStyle::Oblique, _) => {
                if !set(SLANT, DEFAULT_OBLIQUE_SLANT) {
                    set(ITALIC, 1.0);
                }
            }
        }
        set(OPTICAL_SIZE, style.font_size * PIXELS_PER_POINT);
        for setting in &style.font_variations {
            set(setting.tag, setting.value);
        }
        values.retain(|value| {
            axes.iter()
                .find(|axis| axis.tag == value.tag)
                .is_some_and(|axis| axis.default.to_bits() != value.value.to_bits())
        });
        if values.is_empty() {
            return Self::default();
        }
        values.sort_by_key(|value| value.tag);
        Self(Some(Arc::from(values)))
    }

    /// The shared SFNT reader normalizes the variation for shaping and embedding.
    pub(in crate::text) fn location(&self, tables: &FontRef<'_>) -> Location {
        if self.is_default() {
            Location::default()
        } else {
            tables.location(self.table_coordinates())
        }
    }

    pub(super) fn table_coordinates(&self) -> impl Iterator<Item = (Tag, f32)> + '_ {
        self.values()
            .iter()
            .map(|value| (Tag::new(&value.tag), value.value))
    }
}

/// The weights, widths and slants a face can render, for font matching.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Capabilities {
    /// CSS weights from `min` to `max`: one value for a static face.
    pub(crate) weight: (f32, f32),
    /// `font-stretch` percentages.
    pub(crate) stretch: (f32, f32),
    pub(crate) normal: bool,
    pub(crate) italic: bool,
    pub(crate) oblique: bool,
}

impl Capabilities {
    pub(crate) fn new(weight: f32, stretch: f32, style: FontStyle, axes: &[Axis]) -> Self {
        let range = |tag: [u8; 4], value: f32| {
            axes.iter()
                .find(|axis| axis.tag == tag)
                .map_or((value, value), |axis| (axis.min, axis.max))
        };
        let italic_axis = axes.iter().find(|axis| axis.tag == ITALIC);
        let slant_axis = axes.iter().find(|axis| axis.tag == SLANT);
        let upright =
            |axis: Option<&Axis>| axis.is_some_and(|axis| axis.min <= 0.0 && 0.0 <= axis.max);
        Self {
            weight: range(WEIGHT, weight),
            stretch: range(WIDTH, stretch),
            normal: style == FontStyle::Normal || upright(italic_axis) || upright(slant_axis),
            italic: style == FontStyle::Italic || italic_axis.is_some_and(|axis| axis.max >= 1.0),
            oblique: style == FontStyle::Oblique || slant_axis.is_some_and(|axis| axis.min < 0.0),
        }
    }

    pub(crate) fn has_slant(&self, slant: FontStyle) -> bool {
        match slant {
            FontStyle::Normal => self.normal,
            FontStyle::Italic => self.italic,
            FontStyle::Oblique => self.oblique,
        }
    }
}

#[cfg(test)]
mod tests;
