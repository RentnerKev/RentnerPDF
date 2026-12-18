//! First-party OpenType shaping. Glyph/cluster ownership is kept through
//! substitutions and positions are in unscaled font units.

use std::{str::FromStr, sync::Arc};

use crate::fonts::sfnt::layout::{GlyphDefinitions, Layout};
use crate::fonts::sfnt::{FontRef, GlyphId, Location, UnicodeMap};

use super::property::Property;
use super::run_cache::{RawGlyph, RunKey};
use super::segmentation::grapheme_boundaries;
use super::unicode;
use crate::error::{Error, ErrorCode};

mod accel;
mod broken_definitions;
mod fallback;
mod features;
mod font;
mod matching;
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

use self::accel::GlyphDigest;
pub(crate) use self::accel::ShapingFace;
use self::features::{LookupStep, Plan};
use self::font::{Metrics, Outlines};
use self::matching::Classes;
use self::scripts::{MarkWidth, Scalar};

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

pub(super) use self::features::Plan as ShapePlan;

/// Fast entry point used by `shaping.rs` with cached per-face tables,
/// pre-decoded `hmtx`/`GDEF` and reusable thread-local scratch buffers.
#[allow(clippy::too_many_arguments)]
pub(super) fn shape_fast(
    face: &ShapingFace,
    data: &[u8],
    charmap: &UnicodeMap,
    location: &Location,
    key: &RunKey<'_>,
    plan: &Plan,
    scratch: &mut ShaperScratch,
    output: &mut Vec<RawGlyph>,
) -> Result<(), Error> {
    let direction = Direction::from(key);
    let gdef = face.gdef(data);
    let gsub = face.gsub(data);
    let gpos = face.gpos(data);
    let kern = (!plan.has_kern).then(|| face.kern(data)).flatten();
    let use_fast_metrics =
        direction != Direction::TopToBottom && face.use_fast_horizontal_metrics(location);
    let slow_font = (!use_fast_metrics)
        .then(|| FontRef::from_index(data, 0).ok())
        .flatten();
    shape_core(
        Tables {
            gdef,
            gdef_classes: face.gdef_classes(),
            gsub,
            gpos,
            kern,
            fast_face: use_fast_metrics.then_some(face),
            slow_font: slow_font.as_ref(),
            data: Some(data),
        },
        charmap,
        location,
        key,
        plan,
        scratch,
        output,
    )
}

#[cfg(test)]
pub(super) fn shape(
    font: &FontRef<'_>,
    charmap: &UnicodeMap,
    location: &Location,
    key: &RunKey<'_>,
    plan: &Plan,
    output: &mut Vec<RawGlyph>,
) -> Result<(), Error> {
    let mut scratch = ShaperScratch::default();
    shape_core(
        Tables {
            gdef: broken_definitions::read(font),
            gdef_classes: None,
            gsub: font.gsub().ok(),
            gpos: font.gpos().ok(),
            kern: (!plan.has_kern)
                .then(|| font.table_data(crate::fonts::sfnt::Tag::new(b"kern")))
                .flatten(),
            fast_face: None,
            slow_font: Some(font),
            data: None,
        },
        charmap,
        location,
        key,
        plan,
        &mut scratch,
        output,
    )
}

struct Tables<'a> {
    gdef: Option<GlyphDefinitions<'a>>,
    gdef_classes: Option<&'a [u8]>,
    gsub: Option<Layout<'a>>,
    gpos: Option<Layout<'a>>,
    kern: Option<&'a [u8]>,
    fast_face: Option<&'a ShapingFace>,
    slow_font: Option<&'a FontRef<'a>>,
    /// The font, for what the other tables do not have.
    data: Option<&'a [u8]>,
}

#[inline]
fn is_simple_grapheme_char(ch: char) -> bool {
    let code = ch as u32;
    if code < 0x80 {
        code != 0x0D // '\r' can pair with '\n'
    } else {
        matches!(
            code,
            0x00A0..=0x00AC
                | 0x00AE..=0x02FF
                | 0x2010..=0x2027
                | 0x2030..=0x205E
                | 0x20A0..=0x20BF
        )
    }
}

#[inline]
fn is_fast_ascii(bytes: &[u8]) -> bool {
    bytes.iter().all(|&b| b < 0x80 && b != b'\r')
}

fn shape_core(
    tables: Tables<'_>,
    charmap: &UnicodeMap,
    location: &Location,
    key: &RunKey<'_>,
    plan: &Plan,
    scratch: &mut ShaperScratch,
    output: &mut Vec<RawGlyph>,
) -> Result<(), Error> {
    let direction = Direction::from(key);
    let kind = plan.kind;
    let classes = Classes::new(tables.gdef, tables.gdef_classes);

    let text = key.text;
    let fast_ascii = kind == scripts::ScriptKind::Default && is_fast_ascii(text.as_bytes());
    let nominal = |ch| {
        charmap
            .map(ch)
            .and_then(|glyph| u16::try_from(glyph.to_u32()).ok())
    };

    scratch.items.clear();
    let mut run_digest = GlyphDigest::EMPTY;
    let mut has_ignorable = false;
    let mut run_class_mask: u8 = if tables.gdef_classes.is_some() {
        0
    } else {
        0xFF
    };

    if fast_ascii && !key.rtl {
        let gdef_classes = tables.gdef_classes;
        scratch
            .items
            .extend(text.as_bytes().iter().enumerate().map(|(offset, &byte)| {
                let id = charmap.map_byte_u16(byte);
                run_digest.add(id);
                if let Some(classes) = gdef_classes {
                    let c = classes.get(usize::from(id)).copied().unwrap_or(0);
                    run_class_mask |= 1_u8 << c.min(7);
                }
                Glyph::new(id, Scalar::new(char::from(byte), offset as u32))
            }));
    } else {
        scratch.scalars.clear();
        if fast_ascii {
            scratch.scalars.extend(
                text.as_bytes()
                    .iter()
                    .enumerate()
                    .map(|(offset, &byte)| Scalar::new(char::from(byte), offset as u32)),
            );
        } else if kind == scripts::ScriptKind::Default && text.chars().all(is_simple_grapheme_char)
        {
            scratch.scalars.reserve(text.len());
            for (offset, ch) in text.char_indices() {
                scratch.scalars.push(Scalar::new(ch, offset as u32));
            }
        } else {
            // Segment boundaries are byte offsets, including extended graphemes and
            // emoji sequences. They remain stable if glyphs merge or reorder.
            let mut breaks = grapheme_boundaries(text).skip(1).peekable();
            let mut cluster = 0;
            scratch.scalars.reserve(text.len().min(256));
            for (offset, ch) in text.char_indices() {
                if breaks.peek() == Some(&offset) {
                    breaks.next();
                    if !scripts::continues_cluster(ch) {
                        cluster = offset;
                    }
                }
                // A non-joiner starts a shaping cluster with any following marks.
                if ch == '\u{200C}' || scripts::starts_cluster(kind, ch) {
                    cluster = offset;
                }
                scratch.scalars.push(Scalar::new(ch, cluster as u32));
            }
        }

        if !fast_ascii {
            scripts::prepare(&mut scratch.scalars, kind, key, nominal);
        }

        scratch.items.reserve(scratch.scalars.len());
        let mut idx = 0usize;
        let len = scratch.scalars.len();
        while idx < len {
            let mut item = scratch.scalars[idx];
            idx += 1;
            let mut variant = None;
            if idx < len {
                let next_ch = scratch.scalars[idx].ch;
                if matches!(next_ch, '\u{FE00}'..='\u{FE0F}' | '\u{E0100}'..='\u{E01EF}') {
                    variant = charmap
                        .map_variant(item.ch, next_ch)
                        .and_then(|glyph| u16::try_from(glyph.to_u32()).ok());
                    if variant.is_some() {
                        idx += 1;
                    }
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
            run_digest.add(id);
            if !has_ignorable && scripts::is_ignorable(item.ch) {
                has_ignorable = true;
            }
            if let Some(classes) = tables.gdef_classes {
                let c = classes.get(usize::from(id)).copied().unwrap_or(0);
                run_class_mask |= 1_u8 << c.min(7);
            }
            scratch.items.push(Glyph::new(id, item));
        }
    }

    let size = scratch.items.len();
    let mut work = Work::new(size);
    let universal = substitution::Universal {
        script: &key.script,
        repha: plan.repha,
        dotted_circle: (kind == scripts::ScriptKind::Universal)
            .then(|| nominal(scripts::DOTTED_CIRCLE))
            .flatten(),
    };
    let mut gsub_mutated = false;
    if let Some(layout) = tables.gsub
        && !plan.gsub.is_empty()
    {
        gsub_mutated = substitution::apply(
            layout,
            tables.gdef,
            classes,
            &mut scratch.items,
            &mut run_digest,
            &mut work,
            &plan.gsub,
            kind,
            universal,
        )
        .ok_or_else(shaping_limit)?;
    } else if kind == scripts::ScriptKind::Universal {
        // The shaper reorders syllables also without substitutions.
        let inserted = universal::pause(
            &mut scratch.items,
            &mut work,
            0,
            u8::MAX,
            substitution::Universal {
                repha: false,
                ..universal
            },
        )
        .ok_or_else(shaping_limit)?;
        if inserted {
            universal.add_dotted_circle(&mut run_digest);
        }
    }

    if gsub_mutated {
        if let Some(classes) = tables.gdef_classes {
            run_class_mask = 0;
            for glyph in &scratch.items {
                let c = classes.get(usize::from(glyph.id)).copied().unwrap_or(0);
                run_class_mask |= 1_u8 << c.min(7);
            }
        }
        if has_ignorable {
            has_ignorable = scratch.items.iter().any(|g| g.scalar.ignorable());
        }
    }

    scratch.positions.clear();
    if let Some(fast) = tables.fast_face {
        if kind == scripts::ScriptKind::Hangul {
            scripts::reorder_hangul_tones_with(&mut scratch.items, |id| {
                fast.horizontal_advance(id)
            });
        }
        scratch
            .positions
            .extend(scratch.items.iter().map(|glyph| Position {
                x_advance: fast.horizontal_advance(glyph.id),
                y_advance: 0,
                x_offset: 0,
                y_offset: 0,
                attach: None,
            }));
    } else if let Some(font) = tables.slow_font {
        let metrics = Metrics::new(font, location);
        if kind == scripts::ScriptKind::Hangul {
            scripts::reorder_hangul_tones(&mut scratch.items, &metrics);
        }
        scratch.positions.extend(
            scratch
                .items
                .iter()
                .map(|glyph| metrics.position(glyph.id(), direction)),
        );
    } else {
        scratch
            .positions
            .resize(scratch.items.len(), Position::default());
    }

    let mark_width = MarkWidth::of(kind);
    let has_marks = if tables.gdef_classes.is_some() {
        run_class_mask & 1 << matching::MARK != 0
    } else {
        !(fast_ascii && classes.are_missing())
    };
    // OpenType leaves both open. Like HarfRust, which follows Uniscribe,
    // scripts whose marks are placed by their outlines also take kerning
    // from `kern`, and only in horizontal text.
    let places_marks = kind.places_marks();
    let kern = tables.kern.filter(|_| places_marks);
    // Without attachments, marks go over the glyph before them.
    let unattached = tables.gpos.is_none() && !kern.is_some_and(font::kerns_across);
    let over = unattached && direction != Direction::RightToLeft;
    let zero_marks = |scratch: &mut ShaperScratch| {
        for (glyph, position) in scratch.items.iter().zip(&mut scratch.positions) {
            if classes.of(*glyph) == matching::MARK {
                position.drop_advance(over);
            }
        }
    };
    if has_marks && mark_width == MarkWidth::ZeroBeforePositioning {
        zero_marks(scratch);
    }

    let mut has_attach = false;
    if let Some(layout) = tables.gpos
        && !plan.gpos.is_empty()
    {
        let settings = positioning::Settings {
            defs: tables.gdef,
            classes,
            location,
            direction,
        };
        has_attach = positioning::apply(
            layout,
            settings,
            &scratch.items,
            &mut scratch.positions,
            run_digest,
            run_class_mask,
            has_ignorable,
            &mut work,
            &plan.gpos,
        )
        .ok_or_else(shaping_limit)?;
    }
    if let Some(kern) = kern
        && direction != Direction::TopToBottom
    {
        font::kern_table(
            kern,
            classes,
            &scratch.items,
            &mut scratch.positions,
            direction,
        );
    }

    if has_marks && mark_width == MarkWidth::ZeroAfterPositioning {
        zero_marks(scratch);
    }
    if has_ignorable {
        // Like in HarfRust, which follows HarfBuzz, only the offset along the
        // line goes, and before glyphs attached to them move along.
        for (glyph, position) in scratch.items.iter().zip(&mut scratch.positions) {
            if glyph.scalar.ignorable() {
                position.x_advance = 0;
                position.y_advance = 0;
                if direction == Direction::TopToBottom {
                    position.y_offset = 0;
                } else {
                    position.x_offset = 0;
                }
            }
        }
    }
    if has_attach {
        positioning::resolve_attachments(&mut scratch.positions, direction);
    }
    if unattached && places_marks && !fast_ascii {
        let font = tables
            .slow_font
            .copied()
            .or_else(|| FontRef::from_index(tables.data?, 0).ok());
        if let Some(font) = font {
            let outlines = Outlines::new(&font, location);
            let context = fallback::Context {
                outlines: &outlines,
                classes,
                direction,
                script: key.script,
                over,
            };
            fallback::position_marks(&context, &scratch.items, &mut scratch.positions);
        }
    }
    // The space shows the glyphs, or they go if the font has none.
    let space = has_ignorable.then(|| nominal(' ')).flatten();
    if let Some(space) = space {
        for glyph in &mut scratch.items {
            if glyph.scalar.ignorable() {
                glyph.id = space;
            }
        }
    }

    output.clear();
    if key.rtl && !key.vertical {
        output.extend(
            scratch
                .items
                .iter()
                .zip(&scratch.positions)
                .rev()
                .map(|(&glyph, &pos)| RawGlyph {
                    id: u32::from(glyph.id),
                    cluster: glyph.scalar.cluster,
                    advance: pos.x_advance,
                    x_offset: pos.x_offset,
                    y_offset: pos.y_offset,
                }),
        );
    } else if key.vertical {
        output.extend(
            scratch
                .items
                .iter()
                .zip(&scratch.positions)
                .map(|(&glyph, &pos)| RawGlyph {
                    id: u32::from(glyph.id),
                    cluster: glyph.scalar.cluster,
                    advance: pos.y_advance.saturating_neg(),
                    x_offset: pos.x_offset,
                    y_offset: pos.y_offset,
                }),
        );
    } else {
        output.extend(
            scratch
                .items
                .iter()
                .zip(&scratch.positions)
                .map(|(&glyph, &pos)| RawGlyph {
                    id: u32::from(glyph.id),
                    cluster: glyph.scalar.cluster,
                    advance: pos.x_advance,
                    x_offset: pos.x_offset,
                    y_offset: pos.y_offset,
                }),
        );
    }
    if has_ignorable && space.is_none() {
        let ignorable = |glyph: &Glyph| glyph.scalar.ignorable();
        let gone: Vec<bool> = if key.rtl && !key.vertical {
            scratch.items.iter().rev().map(ignorable).collect()
        } else {
            scratch.items.iter().map(ignorable).collect()
        };
        remove_glyphs(output, &gone);
    }
    Ok(())
}

/// Removes the glyphs that are `gone` from `output`, in its order. Like in
/// HarfRust, their text goes to the glyph before them, or to the next one at
/// the start, unless another glyph keeps it.
fn remove_glyphs(output: &mut Vec<RawGlyph>, gone: &[bool]) {
    let mut kept = 0;
    for at in 0..output.len() {
        let glyph = output[at];
        if !gone.get(at).copied().unwrap_or(false) {
            output[kept] = glyph;
            kept += 1;
            continue;
        }
        let cluster = glyph.cluster;
        if output
            .get(at + 1)
            .is_some_and(|next| next.cluster == cluster)
        {
            continue;
        }
        if let Some(last) = kept.checked_sub(1) {
            let before = output[last].cluster;
            if cluster < before {
                for glyph in output[..kept].iter_mut().rev() {
                    if glyph.cluster != before {
                        break;
                    }
                    glyph.cluster = cluster;
                }
            }
        } else if let Some(next) = output.get(at + 1).map(|next| next.cluster) {
            // The next glyph and those of its cluster.
            let merged = cluster.min(next);
            let mut end = at + 2;
            if merged != next {
                while output
                    .get(end)
                    .is_some_and(|glyph| glyph.cluster == output[end - 1].cluster)
                {
                    end += 1;
                }
            }
            for glyph in &mut output[at + 1..end] {
                glyph.cluster = merged;
            }
        }
    }
    output.truncate(kept);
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
