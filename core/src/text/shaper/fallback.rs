//! Places marks by the outlines of the glyphs, for fonts without `GPOS`.
//! OpenType leaves this to the shaper. Like HarfRust, which follows
//! HarfBuzz, a mark goes above, below or beside the glyph it follows, by
//! its combining class.

use crate::fonts::sfnt::InkBox;

use super::font::Outlines;
use super::matching::{Classes, LIGATURE};
use super::scripts::modified_class;
use super::unicode::{self, Category};
use super::{Direction, Glyph, Position};

const ATTACHED_BELOW_LEFT: u8 = 200;
const ATTACHED_BELOW: u8 = 202;
const ATTACHED_ABOVE: u8 = 214;
const ATTACHED_ABOVE_RIGHT: u8 = 216;
const BELOW_LEFT: u8 = 218;
const BELOW: u8 = 220;
const BELOW_RIGHT: u8 = 222;
const ABOVE_LEFT: u8 = 228;
const ABOVE: u8 = 230;
const ABOVE_RIGHT: u8 = 232;
const DOUBLE_BELOW: u8 = 233;
const DOUBLE_ABOVE: u8 = 234;

/// The general category of a glyph: a ligature of letters that starts
/// with a mark is a letter, and so are the glyphs that replace it.
fn category(glyph: Glyph) -> Category {
    let category = unicode::category(glyph.scalar.ch);
    // Only such ligatures and their replacements have a class of their own.
    if category == Category::NonspacingMark && glyph.class != 0 {
        Category::OtherLetter
    } else {
        category
    }
}

/// Whether a glyph belongs to the glyph before it without being a mark.
fn is_ignored(glyph: Glyph) -> bool {
    let ch = glyph.scalar.ch;
    matches!(ch, '\u{034F}' | '\u{180B}'..='\u{180D}' | '\u{180F}' | '\u{E0020}'..='\u{E007F}')
        || (!glyph.ligated && unicode::is_default_ignorable(ch))
}

/// The class that places a mark, and 0 for other glyphs.
fn placement(glyph: Glyph) -> u8 {
    let category = category(glyph);
    if !category.is_mark() {
        return 0;
    }
    let class = modified_class(glyph.scalar.ch);
    if category != Category::NonspacingMark || class >= 200 {
        return class;
    }
    let ch = u32::from(glyph.scalar.ch);
    // Thai and Lao vowels and signs without a class of their own.
    if ch & !0xFF == 0x0E00 {
        match (class, ch) {
            (0, 0x0E31 | 0x0E34..=0x0E37 | 0x0E47 | 0x0E4C..=0x0E4E) => return ABOVE_RIGHT,
            (0, 0x0EB1 | 0x0EB4..=0x0EB7 | 0x0EBB | 0x0ECC | 0x0ECD) => return ABOVE,
            (0, 0x0EBC) => return BELOW,
            (_, 0x0E3A) => return BELOW_RIGHT,
            _ => {}
        }
    }
    match class {
        // Hebrew points.
        15..=25 => BELOW,
        13 => ATTACHED_ABOVE,
        10 => ABOVE_RIGHT,
        11 | 14 => ABOVE_LEFT,
        26 => ABOVE,
        // Arabic and Syriac vowels.
        27..=29 | 31 | 32 | 34..=36 => ABOVE,
        30 | 33 => BELOW,
        // Thai, Lao and Tibetan vowels.
        3 => BELOW_RIGHT,
        107 => ABOVE_RIGHT,
        118 | 129 | 131 => BELOW,
        122 | 132 => ABOVE,
        _ => class,
    }
}

/// The direction of the script, for the components of ligatures in vertical
/// text.
fn horizontal(script: [u8; 4]) -> Direction {
    match &script {
        b"Arab" | b"Hebr" | b"Syrc" | b"Thaa" | b"Cprt" | b"Khar" | b"Phnx" | b"Nkoo" | b"Lydi"
        | b"Avst" | b"Armi" | b"Phli" | b"Prti" | b"Sarb" | b"Orkh" | b"Samr" | b"Mand"
        | b"Merc" | b"Mero" | b"Mani" | b"Mend" | b"Nbat" | b"Narb" | b"Palm" | b"Phlp"
        | b"Hatr" | b"Adlm" | b"Rohg" | b"Sogo" | b"Sogd" | b"Elym" | b"Chrs" | b"Yezi"
        | b"Ougr" | b"Gara" | b"Sidt" => Direction::RightToLeft,
        _ => Direction::LeftToRight,
    }
}

pub(super) struct Context<'a, 'o> {
    pub(super) outlines: &'a Outlines<'o>,
    pub(super) classes: Classes<'a>,
    pub(super) direction: Direction,
    pub(super) script: [u8; 4],
    /// Whether marks that lose their width go over the glyph before them.
    pub(super) over: bool,
}

/// Places the marks of every cluster around its base.
pub(super) fn position_marks(
    context: &Context<'_, '_>,
    glyphs: &[Glyph],
    positions: &mut [Position],
) {
    let starts_cluster = |glyph: Glyph| !category(glyph).is_mark() && !is_ignored(glyph);
    let mut start = 0;
    for end in 1..=glyphs.len() {
        if end == glyphs.len() || starts_cluster(glyphs[end]) {
            if end - start > 1 {
                position_cluster(context, glyphs, positions, start, end);
            }
            start = end;
        }
    }
}

fn position_cluster(
    context: &Context<'_, '_>,
    glyphs: &[Glyph],
    positions: &mut [Position],
    start: usize,
    end: usize,
) {
    let mut i = start;
    while i < end {
        if !category(glyphs[i]).is_mark() {
            let marks = glyphs[i + 1..end]
                .iter()
                .take_while(|&&glyph| is_ignored(glyph) || category(glyph).is_mark())
                .count();
            let next = i + 1 + marks;
            position_around_base(context, glyphs, positions, i, next);
            i = next - 1;
        }
        i += 1;
    }
}

fn position_around_base(
    context: &Context<'_, '_>,
    glyphs: &[Glyph],
    positions: &mut [Position],
    base: usize,
    end: usize,
) {
    let glyph = glyphs[base];
    let at = positions[base];
    let forward = context.direction != Direction::RightToLeft;
    let Some(mut base_box) = context.outlines.ink(glyph.id) else {
        for (mark, position) in glyphs[base + 1..end]
            .iter()
            .zip(&mut positions[base + 1..end])
        {
            if category(*mark) == Category::NonspacingMark {
                position.drop_advance(context.over);
            }
        }
        return;
    };
    base_box.y_bearing = base_box.y_bearing.saturating_add(at.y_offset);
    base_box.x_bearing = at.x_offset;
    // The advance works better than the ink, also for glyphs without ink.
    base_box.width = context.outlines.width(glyph.id);

    let components =
        if context.classes.of(glyph) == LIGATURE && glyph.ligated && glyph.components > 0 {
            i32::from(glyph.components)
        } else {
            1
        };
    let (mut x_offset, mut y_offset) = if forward {
        (at.x_advance.saturating_neg(), at.y_advance.saturating_neg())
    } else {
        (0, 0)
    };
    let mut last_component = -1;
    let mut last_class = 255;
    let mut component_box = base_box;
    let mut cluster_box = base_box;
    for (mark, position) in glyphs[base + 1..end]
        .iter()
        .zip(&mut positions[base + 1..end])
    {
        let class = placement(*mark);
        if class == 0 {
            if forward {
                x_offset = x_offset.saturating_sub(position.x_advance);
                y_offset = y_offset.saturating_sub(position.y_advance);
            } else {
                x_offset = x_offset.saturating_add(position.x_advance);
                y_offset = y_offset.saturating_add(position.y_advance);
            }
            continue;
        }
        if components > 1 {
            let mut component = i32::from(mark.component) - 1;
            // Marks that do not belong to a component go on the last.
            if glyph.ligature == 0 || glyph.ligature != mark.ligature || component >= components {
                component = components - 1;
            }
            if last_component != component {
                last_component = component;
                last_class = 255;
                component_box = base_box;
                let direction = if context.direction == Direction::TopToBottom {
                    horizontal(context.script)
                } else {
                    context.direction
                };
                let place = if direction == Direction::LeftToRight {
                    component
                } else {
                    components - 1 - component
                };
                let shift =
                    i64::from(place) * i64::from(component_box.width) / i64::from(components);
                component_box.x_bearing = (i64::from(component_box.x_bearing) + shift)
                    .clamp(i32::MIN.into(), i32::MAX.into())
                    as i32;
                component_box.width /= components;
            }
        }
        if last_class != class {
            last_class = class;
            cluster_box = component_box;
        }
        position_mark(context, mark.id, position, &mut cluster_box, class);
        position.x_advance = 0;
        position.y_advance = 0;
        position.x_offset = position.x_offset.saturating_add(x_offset);
        position.y_offset = position.y_offset.saturating_add(y_offset);
    }
}

fn position_mark(
    context: &Context<'_, '_>,
    glyph: u16,
    position: &mut Position,
    base: &mut InkBox,
    class: u8,
) {
    let Some(mark) = context.outlines.ink(glyph) else {
        return;
    };
    let gap = context.outlines.units_per_em / 16;
    // Marks to the left and the right of the base keep their place.
    position.x_offset = match class {
        DOUBLE_BELOW | DOUBLE_ABOVE if context.direction != Direction::TopToBottom => base
            .x_bearing
            .saturating_add(if context.direction == Direction::LeftToRight {
                base.width
            } else {
                0
            })
            .saturating_sub(mark.width / 2)
            .saturating_sub(mark.x_bearing),
        ATTACHED_BELOW_LEFT | BELOW_LEFT | ABOVE_LEFT => {
            base.x_bearing.saturating_sub(mark.x_bearing)
        }
        ATTACHED_ABOVE_RIGHT | BELOW_RIGHT | ABOVE_RIGHT => base
            .x_bearing
            .saturating_add(base.width)
            .saturating_sub(mark.width)
            .saturating_sub(mark.x_bearing),
        _ => base
            .x_bearing
            .saturating_add(base.width.saturating_sub(mark.width) / 2)
            .saturating_sub(mark.x_bearing),
    };
    position.y_offset = 0;
    let attached = matches!(
        class,
        ATTACHED_BELOW_LEFT | ATTACHED_BELOW | ATTACHED_ABOVE | ATTACHED_ABOVE_RIGHT
    );
    match class {
        DOUBLE_BELOW | BELOW_LEFT | BELOW | BELOW_RIGHT | ATTACHED_BELOW_LEFT | ATTACHED_BELOW => {
            if !attached {
                base.height = base.height.saturating_sub(gap);
            }
            position.y_offset = base
                .y_bearing
                .saturating_add(base.height)
                .saturating_sub(mark.y_bearing);
            // Marks below never move up.
            if (gap > 0) == (position.y_offset > 0) {
                base.height = base.height.saturating_sub(position.y_offset);
                position.y_offset = 0;
            }
            base.height = base.height.saturating_add(mark.height);
        }
        DOUBLE_ABOVE | ABOVE_LEFT | ABOVE | ABOVE_RIGHT | ATTACHED_ABOVE | ATTACHED_ABOVE_RIGHT => {
            if !attached {
                base.y_bearing = base.y_bearing.saturating_add(gap);
                base.height = base.height.saturating_sub(gap);
            }
            position.y_offset = base
                .y_bearing
                .saturating_sub(mark.y_bearing.saturating_add(mark.height));
            // Marks above move down by half at most.
            if (gap > 0) != (position.y_offset > 0) {
                let correction = -(position.y_offset / 2);
                base.y_bearing = base.y_bearing.saturating_add(correction);
                base.height = base.height.saturating_sub(correction);
                position.y_offset = position.y_offset.saturating_add(correction);
            }
            base.y_bearing = base.y_bearing.saturating_sub(mark.height);
            base.height = base.height.saturating_add(mark.height);
        }
        _ => {}
    }
}
