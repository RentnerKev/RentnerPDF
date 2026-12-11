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

use harfrust::Font;
use harfrust::font::NormalizedCoord;
use rentnerpdf_pdf::sfnt::{FontRef, Tag};

use super::super::style::{FontStyle, ParagraphStyle};
use super::Face;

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
    pub(crate) fn instance(&self, face: &Face) -> Font {
        let font = &face.shaper;
        if self.is_default() {
            return font.clone();
        }
        let Ok(tables) = FontRef::from_index(&face.data, 0) else {
            return font.clone();
        };
        let location = tables.location(self.table_coordinates());
        font.instance_builder()
            .normalized_coords(
                location
                    .coords()
                    .iter()
                    .map(|coord| NormalizedCoord::from_bits(coord.to_bits())),
            )
            .build()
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
mod tests {
    use super::{Axis, AxisValue, Capabilities, ITALIC, SLANT, Variation};
    use crate::text::style::{FontStyle, ParagraphStyle};

    fn axis(tag: [u8; 4], min: f32, default: f32, max: f32) -> Axis {
        Axis {
            tag,
            min,
            default,
            max,
        }
    }

    #[test]
    fn upright_text_resets_a_slanted_default_instance() {
        let style = ParagraphStyle::default();
        for (axis, slant) in [
            (axis(SLANT, -12.0, -12.0, 0.0), FontStyle::Normal),
            (axis(ITALIC, 0.0, 1.0, 1.0), FontStyle::Normal),
            // Italic text on a face matching chose as upright.
            (axis(SLANT, -12.0, -12.0, 0.0), FontStyle::Oblique),
        ] {
            let style = ParagraphStyle {
                font_style: slant,
                ..style.clone()
            };
            let variation = Variation::for_style(&[axis], &style, FontStyle::Normal);
            assert_eq!(
                variation.values(),
                [AxisValue {
                    tag: axis.tag,
                    value: 0.0
                }],
                "{axis:?}"
            );
        }
        // An upright default instance stays the font itself.
        let upright = axis(SLANT, -12.0, 0.0, 0.0);
        assert!(Variation::for_style(&[upright], &style, FontStyle::Normal).is_default());
    }

    #[test]
    fn only_axes_that_reach_zero_make_a_face_upright() {
        let normal =
            |axes: &[Axis]| Capabilities::new(400.0, 100.0, FontStyle::Oblique, axes).normal;
        assert!(normal(&[axis(SLANT, -20.0, -5.0, 0.0)]));
        assert!(normal(&[axis(ITALIC, 0.0, 1.0, 1.0)]));
        assert!(!normal(&[axis(SLANT, -20.0, -5.0, -5.0)]));
        assert!(!normal(&[axis(ITALIC, 1.0, 1.0, 1.0)]));
        assert!(!normal(&[]));
    }

    #[test]
    #[allow(clippy::expect_used, reason = "the licensed variable fonts register")]
    fn shaping_locations_match_harfrust_at_varied_instances() {
        use super::super::{FontOrigin, FontRegistry};
        use std::sync::Arc;

        let fixtures = [
            include_bytes!("../../../../../../fixtures/fonts/OpenSans-Variable-Subset.ttf")
                .as_slice(),
            include_bytes!("../../../../../../fixtures/fonts/fontations/Amstelvar-avar2.A.ttf")
                .as_slice(),
        ];
        let mut registry = FontRegistry::default();
        for bytes in fixtures {
            let id = registry
                .register(bytes.to_vec(), FontOrigin::User)
                .expect("licensed font fixture");
            let face = registry.face(id).expect("registered variable face");
            let expected_axes = face
                .shaper
                .axes()
                .iter()
                .map(|axis| {
                    super::Axis {
                        tag: axis.tag().to_be_bytes(),
                        min: axis.min_value(),
                        default: axis.default_value(),
                        max: axis.max_value(),
                    }
                })
                .collect::<Vec<_>>();
            assert!(!expected_axes.is_empty());
            assert_eq!(face.axes, expected_axes);
            for fraction in [0.0, 0.1, 0.3, 0.5, 0.9, 1.0] {
                let variation = Variation(Some(Arc::from_iter(face.axes.iter().map(|axis| {
                    AxisValue {
                        tag: axis.tag,
                        value: axis.min + fraction * (axis.max - axis.min),
                    }
                }))));
                let expected = face
                    .shaper
                    .instance_builder()
                    .variations(
                        variation
                            .values()
                            .iter()
                            .map(|value| (harfrust::Tag::new(&value.tag), value.value)),
                    )
                    .build();
                let actual = variation.instance(face);
                assert_eq!(
                    actual.normalized_coords(),
                    expected.normalized_coords(),
                    "axis fraction {fraction}"
                );
            }
        }
    }
}
