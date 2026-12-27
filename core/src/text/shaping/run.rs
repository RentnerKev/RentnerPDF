//! Shaping one run with one font, and the clusters it adds to the paragraph.

use std::collections::hash_map::Entry;
use std::hash::BuildHasher;
use std::ops::Range;

use super::{
    FontInstances, MAX_REUSABLE_LANGUAGE_BYTES, PlanKey, RunContext, Scratch, Segment, face,
    is_hanging_space,
};
use crate::error::{Error, ErrorCode};
use crate::fonts::sfnt::Location;
use crate::ir::FontSynthesis;
use crate::text::analysis::COMMON;
use crate::text::fonts::{Face, FontInstance};
use crate::text::hyphenation::SOFT_HYPHEN;
use crate::text::model::{Cluster, ClusterFlags, Glyph, Run, ShapedParagraph};
use crate::text::run_cache::{Lookup, RawGlyph, RunKey, context_after, context_before};
use crate::text::shaper;
use crate::text::shaper::{Direction, ShapePlan};

/// Bounded shape plans. Beyond the limit, misses are shaped directly.
const MAX_PLANS: usize = 256;

const MAX_INSTANCES: usize = 256;
/// Bound variable instance work retained by one typesetter. Charging the
/// full file per instance is conservative when several share a source.
const MAX_INSTANCE_FONT_BYTES: usize = 16 * 1024 * 1024;

/// A forced break becomes a cluster without glyphs in a run of its own, so the
/// clusters keep tiling the text.
pub(super) fn push_hard_break(
    context: &RunContext<'_>,
    paragraph: &mut ShapedParagraph,
    index: usize,
    font: &FontInstance,
) -> Result<(), Error> {
    let face = face(context.fonts, font)?;
    let analysis = context.analysis;
    let run = paragraph.runs.len();
    let cluster = paragraph.clusters.len();
    let glyph = paragraph.glyphs.len();
    let flags = ClusterFlags::HARD_BREAK
        .with(ClusterFlags::HANGING, true)
        .with(
            ClusterFlags::BREAK_BEFORE,
            analysis.break_before[index] && analysis.wraps_before(index),
        );
    paragraph.clusters.push(Cluster::new(
        analysis.offsets[index]..analysis.offsets[index + 1],
        glyph..glyph,
        run,
        0.0,
        flags,
    ));
    paragraph.runs.push(Run::new(
        font.id,
        font.variation.clone(),
        FontSynthesis::None,
        context.size,
        context.inline,
        context.line_height(),
        analysis.levels[index],
        COMMON,
        cluster..cluster + 1,
        face.ascent * context.size,
        face.descent * context.size,
    ));
    Ok(())
}

/// Shapes the characters `chars` with one font and appends the run with its
/// clusters in logical order.
pub(super) fn shape_run(
    context: &RunContext<'_>,
    scratch: &mut Scratch,
    instances: &mut FontInstances,
    paragraph: &mut ShapedParagraph,
    font: &FontInstance,
    chars: Range<usize>,
    segment: &Segment,
) -> Result<(), Error> {
    let (analysis, text) = (context.analysis, context.text);
    let letter_spacing = context.style.letter_spacing;
    let face = face(context.fonts, font)?;
    let bytes = analysis.offsets[chars.start]..analysis.offsets[chars.end];
    let rtl = !context.vertical && segment.level % 2 == 1;
    // Arabic joining uses five characters of context on each side. The key holds
    // the same, so a cached run is exactly what shaping would return.
    let key = RunKey {
        font: font.id,
        variation: &font.variation,
        rtl,
        vertical: context.vertical,
        script: segment.script,
        language: context.language.as_ref(),
        ligatures: context.ligatures,
        numeric: context.style.numeric,
        text: &text[bytes.clone()],
        pre: context_before(&text[segment.input_line.start..bytes.start]),
        post: context_after(&text[bytes.end..segment.input_line.end]),
    };
    let lookup = context.runs.lookup(&key);
    let glyphs: &[RawGlyph] = match &lookup {
        Lookup::Hit(glyphs) => glyphs,
        Lookup::Miss(hash) => {
            shape_font_run(scratch, instances, face, font, &key)?;
            if let Some(hash) = *hash {
                context.runs.insert(hash, &key, &scratch.glyphs);
            }
            &scratch.glyphs
        }
    };

    // The shaper returns right-to-left glyphs in visual order. Walk them in
    // logical order and group them by cluster (a byte offset in the run).
    let count = glyphs.len();
    // Most paragraphs are a single run (table cells, labels): reserving
    // exact capacity on the first run avoids default 4-element over-allocation
    // on short cells and doubling copies.
    if paragraph.glyphs.capacity() == 0 {
        paragraph.glyphs.reserve_exact(count);
    } else {
        paragraph.glyphs.reserve(count);
    }
    if paragraph.clusters.capacity() == 0 {
        paragraph.clusters.reserve_exact(count);
    } else {
        paragraph.clusters.reserve(count);
    }
    let logical = |index: usize| if rtl { count - 1 - index } else { index };
    let per_em = 1.0 / face.units_per_em;
    let run = paragraph.runs.len();
    let first_cluster = paragraph.clusters.len();
    let spaces_hang = context.style.spaces_hang();
    let emergency_wrap = context.emergency_wrap;
    let has_no_wrap = analysis.has_no_wrap();
    let check_expansion_gap =
        !analysis.ascii && matches!(&segment.script, b"Hani" | b"Hira" | b"Kana" | b"Thai");
    let mut char_index = chars.start;
    let mut index = 0;
    if analysis.ascii && !rtl && letter_spacing == 0.0 && !has_no_wrap && !emergency_wrap {
        let text_bytes = text.as_bytes();
        while index < count {
            let cluster_start = glyphs[index].cluster;
            let glyph_start = paragraph.glyphs.len();
            let mut advance = 0.0;
            while index < count && glyphs[index].cluster == cluster_start {
                let raw = glyphs[index];
                let glyph = Glyph {
                    id: raw.id,
                    advance: raw.advance as f32 * per_em,
                    x_offset: raw.x_offset as f32 * per_em,
                    y_offset: raw.y_offset as f32 * per_em,
                };
                advance += glyph.advance;
                paragraph.glyphs.push(glyph);
                index += 1;
            }
            let start = bytes.start + cluster_start as usize;
            let end = if index < count {
                bytes.start + glyphs[index].cluster as usize
            } else {
                bytes.end
            };
            if start >= end || end > bytes.end || start >= analysis.chars.len() {
                return Err(Error::new(
                    ErrorCode::Internal,
                    format!("shaping returned an invalid cluster {start}..{end}"),
                ));
            }
            let hanging = spaces_hang
                && if end - start == 1 {
                    text_bytes[start] == b' '
                } else {
                    text_bytes[start..end].iter().all(|&byte| byte == b' ')
                };
            let flags = ClusterFlags::default()
                .with(ClusterFlags::BREAK_BEFORE, analysis.break_before[start])
                .with(ClusterFlags::HANGING, hanging);
            paragraph.clusters.push(Cluster::new(
                start..end,
                glyph_start..paragraph.glyphs.len(),
                run,
                advance * context.size,
                flags,
            ));
        }
    } else {
        while index < count {
            let cluster_start = glyphs[logical(index)].cluster;
            let glyph_start = paragraph.glyphs.len();
            let mut advance = 0.0;
            while index < count && glyphs[logical(index)].cluster == cluster_start {
                let raw = glyphs[logical(index)];
                let glyph = Glyph {
                    id: raw.id,
                    advance: raw.advance as f32 * per_em,
                    x_offset: raw.x_offset as f32 * per_em,
                    y_offset: raw.y_offset as f32 * per_em,
                };
                advance += glyph.advance;
                paragraph.glyphs.push(glyph);
                index += 1;
            }
            if rtl {
                // Keep a cluster's glyphs in paint order.
                paragraph.glyphs[glyph_start..].reverse();
            }
            // Letter spacing widens every cluster that draws glyphs.
            let mut spacing = 0.0;
            if letter_spacing != 0.0
                && let Some(last) = paragraph.glyphs[glyph_start..].last_mut()
            {
                last.advance += letter_spacing / context.size;
                spacing = letter_spacing;
            }
            let start = bytes.start + cluster_start as usize;
            let end = if index < count {
                bytes.start + glyphs[logical(index)].cluster as usize
            } else {
                bytes.end
            };
            if analysis.ascii {
                char_index = start;
            } else {
                // Clusters are visited in logical order for both directions.
                while char_index < chars.end && analysis.offsets[char_index] < start {
                    char_index += 1;
                }
            }
            if start >= end || end > bytes.end || analysis.offsets.get(char_index) != Some(&start) {
                return Err(Error::new(
                    ErrorCode::Internal,
                    format!("shaping returned an invalid cluster {start}..{end}"),
                ));
            }
            let gap_before = check_expansion_gap
                && paragraph.clusters.last().is_some_and(|previous| {
                    let previous_text = previous.text();
                    previous_text.end == start
                        && !previous.glyphs().is_empty()
                        && analysis.expansion_gap_before(char_index, previous_text.start)
                });
            let hanging = spaces_hang
                && if analysis.ascii {
                    text.as_bytes()[start..end].iter().all(|&byte| byte == b' ')
                } else {
                    text[start..end].chars().all(is_hanging_space)
                };
            let wraps = !has_no_wrap || analysis.wraps_before(char_index);
            let flags = ClusterFlags::default()
                .with(
                    ClusterFlags::BREAK_BEFORE,
                    analysis.break_before[char_index] && wraps,
                )
                .with(ClusterFlags::GAP_BEFORE, gap_before)
                .with(
                    ClusterFlags::EMERGENCY_BEFORE,
                    emergency_wrap
                        && wraps
                        && char_index > 0
                        && !hanging
                        && analysis.grapheme_start[char_index]
                        && analysis.chars[char_index - 1] != '\n',
                )
                .with(ClusterFlags::HANGING, hanging)
                .with(
                    ClusterFlags::WITHIN_GRAPHEME,
                    !analysis.grapheme_start[char_index],
                );
            paragraph.clusters.push(Cluster::new(
                start..end,
                glyph_start..paragraph.glyphs.len(),
                run,
                advance * context.size + spacing,
                flags,
            ));
        }
    }
    // A soft hyphen can come from another font than its word. It must not
    // make the line higher, since most soft hyphens stay invisible.
    let (ascent, descent) = paragraph
        .runs
        .last()
        .filter(|word| word.font != font.id && word.size == context.size)
        .filter(|_| key.text.chars().all(|c| c == SOFT_HYPHEN))
        .map_or(
            (face.ascent * context.size, face.descent * context.size),
            |word| (word.ascent, word.descent),
        );
    paragraph.runs.push(Run::new(
        font.id,
        font.variation.clone(),
        face.synthesis(context.style),
        context.size,
        context.inline,
        context.line_height(),
        segment.level,
        segment.script,
        first_cluster..paragraph.clusters.len(),
        ascent,
        descent,
    ));
    Ok(())
}

fn shape_font_run(
    scratch: &mut Scratch,
    fonts: &mut FontInstances,
    face: &Face,
    font: &FontInstance,
    key: &RunKey<'_>,
) -> Result<(), Error> {
    let (shaping_face, data) = face
        .shaping_face()
        .ok_or_else(|| Error::new(ErrorCode::UnsupportedFont, "invalid shaping font"))?;
    let temporary;
    let location = if font.variation.is_default() {
        temporary = Location::default();
        &temporary
    } else if fonts.instances.len() < MAX_INSTANCES
        && face.data_len() <= MAX_INSTANCE_FONT_BYTES - fonts.font_bytes
    {
        fonts.instances.entry(font.clone()).or_insert_with(|| {
            fonts.font_bytes += face.data_len();
            face.shaping_tables()
                .map_or_else(Location::default, |tables| font.variation.location(&tables))
        })
    } else if let Some(found) = fonts.instances.get(font) {
        found
    } else {
        temporary = face
            .shaping_tables()
            .map_or_else(Location::default, |tables| font.variation.location(&tables));
        &temporary
    };
    let plan_key = PlanKey {
        font,
        direction: Direction::from(key),
        script: key.script,
        language: key.language,
        ligatures: key.ligatures,
        numeric: key.numeric,
    };
    let make_plan = || ShapePlan::from_face(shaping_face, data, location, key);
    let room = scratch.plans.len() < MAX_PLANS
        && key
            .language
            .is_none_or(|language| language.as_str().len() <= MAX_REUSABLE_LANGUAGE_BYTES);
    let hash = scratch.plans.hasher().hash_one(&plan_key);
    let uncached;
    let plan = match scratch.plans.entry(hash) {
        Entry::Occupied(entry) if entry.get().0.borrowed() == plan_key => &entry.into_mut().1,
        Entry::Vacant(entry) if room => &entry.insert((plan_key.to_owned(), make_plan())).1,
        _ => {
            uncached = make_plan();
            &uncached
        }
    };
    shaper::shape_fast(
        shaping_face,
        data,
        face.charmap(),
        location,
        key,
        plan,
        &mut scratch.shaper,
        &mut scratch.glyphs,
    )
}
