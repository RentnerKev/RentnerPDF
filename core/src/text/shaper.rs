//! First-party OpenType shaping. Glyph/cluster ownership is kept through
//! substitutions and positions are in unscaled font units.

use std::{str::FromStr, sync::Arc};

use crate::fonts::sfnt::GlyphId;

use super::property::Property;
use super::run_cache::RunKey;
use super::unicode;

mod accel;
mod broken_definitions;
mod fallback;
mod features;
mod font;
mod matching;
mod pipeline;
mod positioning;
mod scripts;
mod substitution;
mod syllables;
mod unicode_data;
mod universal;

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod random_tables;
#[cfg(test)]
mod tests;

pub(crate) use self::accel::ShapingFace;
use self::features::LookupStep;
pub(super) use self::features::Plan as ShapePlan;
use self::font::Metrics;
use self::scripts::Scalar;
#[cfg(test)]
pub(super) use pipeline::shape;
pub(super) use pipeline::shape_fast;

const MAX_LOOKUP_DEPTH: usize = 12;
const MAX_CONTEXT: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Language(Arc<str>);

impl Language {
    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Language {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.is_empty() {
            return Err(());
        }
        let value = value.to_ascii_lowercase().replace('_', "-");
        Ok(Self(value.into()))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Direction {
    LeftToRight,
    RightToLeft,
    TopToBottom,
}

impl From<&RunKey<'_>> for Direction {
    fn from(key: &RunKey<'_>) -> Self {
        if key.vertical {
            Self::TopToBottom
        } else if key.rtl {
            Self::RightToLeft
        } else {
            Self::LeftToRight
        }
    }
}

#[derive(Clone, Copy)]
struct Glyph {
    id: u16,
    scalar: Scalar,
    /// The number of the ligature that the glyph is or belongs to, or 0.
    ligature: u32,
    /// The component of `ligature` that a mark belongs to, counted from 1, or
    /// the place of a glyph in a multiple substitution, counted from 0.
    component: u16,
    /// The number of components of a ligature, and 0 for other glyphs.
    components: u16,
    /// The glyph class that substitutions lead to, or 0 for the one of the
    /// character. `GDEF` comes before both.
    class: u16,
    /// Whether the glyph replaces several glyphs.
    ligated: bool,
    /// Whether the glyph is one of several that replace a glyph.
    multiplied: bool,
}

impl Glyph {
    fn new(id: u16, scalar: Scalar) -> Self {
        Self {
            id,
            scalar,
            ligature: 0,
            component: 0,
            components: 0,
            class: 0,
            ligated: false,
            multiplied: false,
        }
    }

    fn id(self) -> GlyphId {
        GlyphId::new(u32::from(self.id))
    }

    /// Whether the glyph is a mark between or behind the components of a
    /// ligature.
    fn belongs_to_component(self) -> bool {
        self.ligature != 0 && self.component != 0
    }

    /// How many components the glyph of the given class adds to a ligature.
    fn component_count(self, class: u16) -> u16 {
        if class == matching::LIGATURE {
            self.components.max(1)
        } else {
            1
        }
    }

    /// Moves the glyph to the same place in a new `ligature`, whose part
    /// before the glyph ends with the component `total` and has `own`
    /// components.
    fn attach(&mut self, ligature: u32, total: u16, own: u16) {
        let component = if self.component == 0 {
            own
        } else {
            self.component.min(own)
        };
        self.ligature = ligature;
        self.component = total.saturating_sub(own).saturating_add(component);
        self.components = 0;
    }
}

#[derive(Default, Clone, Copy)]
struct Position {
    x_advance: i32,
    y_advance: i32,
    x_offset: i32,
    y_offset: i32,
    attach: Option<(usize, AttachKind)>,
}

impl Position {
    /// Removes the width of a mark, and moves it back by that width if it is
    /// to be `over` the glyph before it.
    fn drop_advance(&mut self, over: bool) {
        if over {
            self.x_offset = self.x_offset.saturating_sub(self.x_advance);
            self.y_offset = self.y_offset.saturating_sub(self.y_advance);
        }
        self.x_advance = 0;
        self.y_advance = 0;
    }
}

#[derive(Clone, Copy)]
enum AttachKind {
    Mark,
    Cursive,
}

struct Work {
    remaining: usize,
}

impl Work {
    fn new(glyphs: usize) -> Self {
        Self {
            remaining: glyphs
                .saturating_mul(512)
                .saturating_add(16_384)
                .min(1 << 24),
        }
    }

    #[inline(always)]
    fn step(&mut self) -> Option<()> {
        self.spend(1)
    }

    #[inline(always)]
    fn spend(&mut self, units: usize) -> Option<()> {
        self.remaining = self.remaining.saturating_sub(units);
        (self.remaining != 0).then_some(())
    }
}

/// Reusable per-thread shaping buffers to avoid allocating `scalars`, `items`
/// and `positions` on every run.
#[derive(Default)]
pub(super) struct ShaperScratch {
    scalars: Vec<Scalar>,
    items: Vec<Glyph>,
    positions: Vec<Position>,
}

impl ShaperScratch {
    pub(super) fn shrink_if_oversized(&mut self, max_bytes: usize) {
        if self.scalars.capacity() > max_bytes {
            self.scalars = Vec::new();
        }
        if self.items.capacity() > max_bytes {
            self.items = Vec::new();
        }
        if self.positions.capacity() > max_bytes {
            self.positions = Vec::new();
        }
    }
}

#[inline(always)]
fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_be_bytes(bytes))
}

#[inline(always)]
fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|value| value as i16)
}

#[inline(always)]
fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

#[inline(always)]
fn offset(data: &[u8], at: usize) -> Option<&[u8]> {
    let offset = usize::from(u16_at(data, at)?);
    if offset == 0 {
        None
    } else {
        data.get(offset..)
    }
}

#[inline(always)]
fn offset32(data: &[u8], at: usize) -> Option<&[u8]> {
    let offset = u32_at(data, at)? as usize;
    if offset == 0 {
        None
    } else {
        data.get(offset..)
    }
}
