//! First-party OpenType shaping. Glyph/cluster ownership is kept through
//! substitutions and positions are in unscaled font units.

use std::{str::FromStr, sync::Arc};

use crate::fonts::sfnt::{FontRef, GlyphId, Location, UnicodeMap};

use super::property::Property;
use super::run_cache::{RawGlyph, RunKey};
use super::segmentation::grapheme_boundaries;
use super::unicode;
use crate::error::{Error, ErrorCode};

mod features;
mod font;
mod matching;
mod positioning;
mod scripts;
mod substitution;
mod unicode_data;

#[cfg(test)]
mod tests;

use self::features::{LookupStep, Plan};
use self::font::Metrics;
use self::scripts::{Form, Scalar};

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
    serial: u32,
    ligature: u32,
    component: u16,
    components: u16,
    ligated: bool,
}

impl Glyph {
    fn id(self) -> GlyphId {
        GlyphId::new(u32::from(self.id))
    }

    fn mark(self) -> bool {
        !self.ligated && unicode::category(self.scalar.ch).is_mark()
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

    fn step(&mut self) -> Option<()> {
        self.spend(1)
    }

    fn spend(&mut self, units: usize) -> Option<()> {
        self.remaining = self.remaining.saturating_sub(units);
        (self.remaining != 0).then_some(())
    }
}

pub(super) use self::features::Plan as ShapePlan;

pub(super) fn shape(
    font: &FontRef<'_>,
    charmap: &UnicodeMap,
    location: &Location,
    key: &RunKey<'_>,
    plan: &Plan,
    output: &mut Vec<RawGlyph>,
) -> Result<(), Error> {
    let direction = Direction::from(key);
    let gdef = font.gdef().ok();
    // Segment boundaries are byte offsets, including extended graphemes and
    // emoji sequences. They remain stable if glyphs merge or reorder.
    let mut breaks = grapheme_boundaries(key.text).skip(1).peekable();
    let mut cluster = 0;
    let kind = scripts::ScriptKind::of(key.script);
    let mut scalars = Vec::new();
    for (offset, ch) in key.text.char_indices() {
        if breaks.peek() == Some(&offset) {
            breaks.next();
            cluster = offset;
        }
        // A non-joiner starts a shaping cluster with any following marks.
        if ch == '\u{200C}' || scripts::starts_cluster(kind, ch) {
            cluster = offset;
        }
        let scalar = Scalar {
            ch,
            cluster: cluster as u32,
            form: Form::None,
            syllable: 0,
        };
        scalars.push(scalar);
    }
    let nominal = |ch| {
        charmap
            .map(ch)
            .and_then(|glyph| u16::try_from(glyph.to_u32()).ok())
    };
    scripts::prepare(&mut scalars, key, nominal);

    let mut items = Vec::with_capacity(scalars.len());
    let mut iter = scalars.into_iter().peekable();
    while let Some(mut item) = iter.next() {
        let mut variant = None;
        if let Some(selector) = iter.peek()
            && matches!(selector.ch, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}')
        {
            variant = charmap
                .map_variant(item.ch, selector.ch)
                .and_then(|glyph| u16::try_from(glyph.to_u32()).ok());
            if variant.is_some() {
                iter.next();
            }
        }
        if variant.is_none()
            && key.rtl
            && let Some(mirrored) = unicode::mirroring_glyph(item.ch)
            && nominal(mirrored).is_some()
        {
            item.ch = mirrored;
        }

        let id = variant
            .or_else(|| nominal(item.ch))
            .or_else(|| space_replacement(item.ch).and_then(nominal))
            .unwrap_or(0);
        let serial = items.len() as u32 + 1;
        items.push(Glyph {
            id,
            scalar: item,
            serial,
            ligature: 0,
            component: 0,
            components: 1,
            ligated: false,
        });
    }

    let size = items.len();
    let mut work = Work::new(size);
    if let Ok(layout) = font.gsub() {
        substitution::apply(layout, gdef, &mut items, &mut work, &plan.gsub, key)
            .ok_or_else(shaping_limit)?;
    }
    let metrics = Metrics::new(font, location);
    if kind == scripts::ScriptKind::Hangul {
        scripts::reorder_hangul_tones(&mut items, &metrics);
    }
    let mut positions: Vec<_> = items
        .iter()
        .map(|&glyph| metrics.position(glyph.id(), direction))
        .collect();
    if let Ok(layout) = font.gpos() {
        let settings = positioning::Settings {
            defs: gdef,
            location,
            direction,
        };
        positioning::apply(
            layout,
            settings,
            &items,
            &mut positions,
            &mut work,
            &plan.gpos,
        )
        .ok_or_else(shaping_limit)?;
    }
    if !plan.has_kern && direction != Direction::TopToBottom {
        font::kern(font, &items, &mut positions, direction);
    }

    for (glyph, result) in items.iter_mut().zip(&mut positions) {
        if glyph.mark()
            && matches!(
                key.script,
                [b'A', b'r', b'a', b'b'] | [b'S', b'y', b'r', b'c']
            )
        {
            result.x_advance = 0;
            result.y_advance = 0;
        }
        if !glyph.ligated && unicode::is_default_ignorable(glyph.scalar.ch) {
            glyph.id = nominal(' ').unwrap_or(0);
            *result = Position::default();
        }
    }
    positioning::resolve_attachments(&mut positions, direction);

    output.clear();
    let mut push = |(glyph, pos): (Glyph, Position)| {
        output.push(RawGlyph {
            id: u32::from(glyph.id),
            cluster: glyph.scalar.cluster,
            advance: if key.vertical {
                pos.y_advance.saturating_neg()
            } else {
                pos.x_advance
            },
            x_offset: pos.x_offset,
            y_offset: pos.y_offset,
        });
    };
    let glyphs = items.into_iter().zip(positions);
    if key.rtl && !key.vertical {
        glyphs.rev().for_each(&mut push);
    } else {
        glyphs.for_each(&mut push);
    }
    Ok(())
}

fn shaping_limit() -> Error {
    Error::new(
        ErrorCode::LimitExceeded,
        "OpenType shaping work limit exceeded",
    )
}

fn space_replacement(ch: char) -> Option<char> {
    match ch {
        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => Some(' '),
        '\u{2011}' => Some('\u{2010}'),
        _ => None,
    }
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?.try_into().ok()?;
    Some(u16::from_be_bytes(bytes))
}

fn i16_at(data: &[u8], at: usize) -> Option<i16> {
    u16_at(data, at).map(|value| value as i16)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?.try_into().ok()?;
    Some(u32::from_be_bytes(bytes))
}

fn offset(data: &[u8], at: usize) -> Option<&[u8]> {
    let offset = usize::from(u16_at(data, at)?);
    if offset == 0 {
        None
    } else {
        data.get(offset..)
    }
}

fn offset32(data: &[u8], at: usize) -> Option<&[u8]> {
    let offset = u32_at(data, at)? as usize;
    if offset == 0 {
        None
    } else {
        data.get(offset..)
    }
}
