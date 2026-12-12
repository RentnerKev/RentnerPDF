//! Splitting a glyph run into the pieces that PDF can encode: which glyphs need
//! `/ActualText`, and which can be shown with one text operator.
//!
//! PDF maps glyphs to text with a ToUnicode CMap, one text per glyph. That does not describe
//! two things: a glyph that stands for different text in different places (a space and a
//! zero-width joiner), and shaping that does not map glyphs to text one to one (a ligature,
//! a glyph that is part of a cluster). `ActualText` marked content gives the text of a group
//! of glyphs and overrides the CMap. Acrobat and Chrome use it; for other viewers the CMap
//! entries of the glyphs are all there is.

use std::cell::{RefCell, RefMut};
use std::ops::Range;
use std::rc::Rc;

use super::container::FontContainer;
use super::type3::ColoredGlyph;
use super::{FontIdentifier, Glyph};
use crate::pdf::color::rgb;

/// A piece of a glyph run, with the text that replaces the CMap for it, if any.
pub(crate) enum GlyphSpan<'a, T: Glyph> {
    Unspanned(&'a [T]),
    Spanned(&'a [T], &'a str),
}

impl<T: Glyph> GlyphSpan<'_, T> {
    pub(crate) fn glyphs(&self) -> &[T] {
        match self {
            Self::Unspanned(glyphs) | Self::Spanned(glyphs, _) => glyphs,
        }
    }

    pub(crate) fn actual_text(&self) -> Option<&str> {
        match self {
            Self::Unspanned(_) => None,
            Self::Spanned(_, text) => Some(text),
        }
    }
}

/// Segments a glyph run into spans that need an `ActualText` attribute and spans that do not.
pub(crate) struct GlyphSpanner<'a, T: Glyph> {
    slice: &'a [T],
    context_color: rgb::Color,
    reversed: bool,
    forbid_invalid_codepoints: bool,
    font_container: Rc<RefCell<FontContainer>>,
    text: &'a str,
}

impl<'a, T: Glyph> GlyphSpanner<'a, T> {
    pub(crate) fn new(
        slice: &'a [T],
        text: &'a str,
        reversed: bool,
        forbid_invalid_codepoints: bool,
        context_color: rgb::Color,
        font_container: Rc<RefCell<FontContainer>>,
    ) -> Self {
        Self {
            slice,
            context_color,
            reversed,
            forbid_invalid_codepoints,
            text,
            font_container,
        }
    }
}

/// Registers the glyph with its PDF font and its text. Returns the text range of the glyph
/// and whether the font already maps the glyph to different text.
fn register_glyph(
    glyph: &impl Glyph,
    context_color: rgb::Color,
    previous_range: Option<Range<usize>>,
    forbid_invalid_codepoints: bool,
    mut font_container: RefMut<'_, FontContainer>,
    text: &str,
) -> (Range<usize>, bool) {
    let range = glyph.text_range();
    let (identifier, pdf_glyph) =
        font_container.add_glyph(ColoredGlyph::new(glyph.glyph_id(), context_color));
    let Some(mut pdf_font) = font_container.get_from_identifier_mut(&identifier) else {
        return (range, false);
    };

    let glyph_text = text.get(range.clone()).unwrap_or("");
    let codepoints = pdf_font.get_codepoints(pdf_glyph);
    // The glyph might have been given text that is not the text it has now.
    let incompatible_codepoint = codepoints.is_some_and(|c| c != glyph_text);

    // Text is only set if there is no different text before. Inside a cluster (the previous
    // glyph has the same range) only the first glyph gets the text: otherwise copying text
    // from a viewer without `ActualText` support would give the text several times. A
    // standard that requires a mapping for every glyph (PDF/UA) overrides this and accepts
    // worse copying.
    if !incompatible_codepoint
        && (previous_range.as_ref() != Some(&range) || forbid_invalid_codepoints)
        && codepoints != Some(glyph_text)
    {
        pdf_font.set_codepoints(pdf_glyph, glyph_text.to_string(), glyph.location());
    }

    (range, incompatible_codepoint)
}

impl<'a, T: Glyph> Iterator for GlyphSpanner<'a, T> {
    type Item = GlyphSpan<'a, T>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let mut use_span = None;
        let mut count = 1;
        let mut iter = self.slice.iter();

        // The range of the first glyph, and whether it is incompatible.
        let (first_range, first_incompatible) = register_glyph(
            iter.next()?,
            self.context_color,
            None,
            self.forbid_invalid_codepoints,
            self.font_container.borrow_mut(),
            self.text,
        );
        let mut prev_range = first_range.clone();

        for next in iter {
            let (next_range, next_incompatible) = register_glyph(
                next,
                self.context_color,
                Some(prev_range.clone()),
                self.forbid_invalid_codepoints,
                self.font_container.borrow_mut(),
                self.text,
            );

            match use_span {
                // The first two glyphs decide whether the run is spanned.
                None => {
                    if prev_range == next_range {
                        // The glyphs are in the same cluster, so the run is spanned and
                        // includes both.
                        use_span = Some(true);
                    } else {
                        // Otherwise, it is spanned if the first glyph is incompatible.
                        use_span = Some(first_incompatible);

                        // Glyphs of different clusters, of which one is incompatible, are in
                        // different runs.
                        if first_incompatible || next_incompatible {
                            break;
                        }
                        // Otherwise `use_span` is false and the next glyph joins the run.
                    }
                }
                // A spanned run ends where the cluster ends.
                Some(true) => {
                    if prev_range != next_range {
                        break;
                    }
                }
                // An unspanned run ends before the cluster of two glyphs (both go into the
                // next, spanned run), and before an incompatible glyph.
                Some(false) => {
                    if prev_range == next_range {
                        count -= 1;
                        break;
                    }
                    if next_incompatible {
                        break;
                    }
                }
            }

            prev_range = next_range;
            count += 1;

            // PDF 1.7, 14.8.2.3.3: `/ReversedChars` show strings shall not contain interior
            // space glyphs, so a run ends after a space that is not the first glyph. A space
            // in the cluster of another character is rare, so the text is compared with a
            // space and not searched for one.
            if self.reversed && count > 1 && self.text.get(prev_range.clone()) == Some(" ") {
                break;
            }
        }

        // A run of one glyph is spanned if its text is incompatible.
        if count == 1 {
            use_span = Some(first_incompatible);
        }

        let (head, tail) = self.slice.split_at(count);
        self.slice = tail;

        Some(if use_span.unwrap_or(false) {
            GlyphSpan::Spanned(head, self.text.get(first_range).unwrap_or(""))
        } else {
            GlyphSpan::Unspanned(head)
        })
    }
}

/// Glyphs that are encoded with one text operator.
pub(crate) struct GlyphGroup<'a, T: Glyph> {
    pub(crate) font_identifier: FontIdentifier,
    pub(crate) glyphs: &'a [T],
    // Normalized to a font size of 1.
    pub(crate) y_offset: f32,
    // Normalized to a font size of 1.
    pub(crate) y_advance: f32,
}

/// Segments a span further into groups of glyphs that one text operator can show. A new group
/// starts when
///
/// - the glyph is in another PDF font (a font with colour glyphs can have several Type 3
///   fonts), or
/// - the glyph has a different y offset or a y advance, which a text operator cannot express
///   as an adjustment and which needs a new text matrix.
pub(crate) struct GlyphGrouper<'a, T: Glyph> {
    font_container: Rc<RefCell<FontContainer>>,
    context_color: rgb::Color,
    slice: &'a [T],
}

impl<'a, T: Glyph> GlyphGrouper<'a, T> {
    pub(crate) fn new(
        font_container: Rc<RefCell<FontContainer>>,
        context_color: rgb::Color,
        slice: &'a [T],
    ) -> Self {
        Self {
            font_container,
            context_color,
            slice,
        }
    }
}

struct GlyphProps {
    font_identifier: FontIdentifier,
    y_offset: f32,
    y_advance: f32,
}

fn glyph_props(
    glyph: &impl Glyph,
    context_color: rgb::Color,
    font_container: &FontContainer,
) -> Option<GlyphProps> {
    // The spanner has added all glyphs before.
    let font_identifier =
        font_container.font_identifier(ColoredGlyph::new(glyph.glyph_id(), context_color))?;
    Some(GlyphProps {
        font_identifier,
        y_offset: glyph.y_offset(1.0),
        y_advance: glyph.y_advance(1.0),
    })
}

impl<'a, T: Glyph> Iterator for GlyphGrouper<'a, T> {
    type Item = GlyphGroup<'a, T>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let mut count = 1;
        let mut iter = self.slice.iter();
        let first = glyph_props(
            iter.next()?,
            self.context_color,
            &self.font_container.borrow(),
        )?;

        for next in iter {
            let props = glyph_props(next, self.context_color, &self.font_container.borrow())?;
            if first.font_identifier != props.font_identifier
                || first.y_offset != props.y_offset
                || first.y_advance != 0.0
                || props.y_advance != 0.0
            {
                break;
            }
            count += 1;
        }

        let (head, tail) = self.slice.split_at(count);
        self.slice = tail;
        Some(GlyphGroup {
            font_identifier: first.font_identifier,
            glyphs: head,
            y_offset: first.y_offset,
            y_advance: first.y_advance,
        })
    }
}

/// Whether a run needs the spanner: two glyphs in one cluster, or text that does not agree
/// with the text a glyph has already.
pub(crate) fn use_text_spanner<T: Glyph>(
    glyphs: &[T],
    text: &str,
    context_color: rgb::Color,
    font_container: &mut FontContainer,
) -> bool {
    let Some(last) = glyphs.last() else {
        return false;
    };

    let mut do_text_span = false;
    // The spanner is also needed if glyphs go into different PDF fonts, or have different
    // offsets; the check is conservative.
    //
    // As soon as a span is needed no text is set any more, which would add entries to the
    // CMap that the spanner would not have added. The spanner goes over all glyphs again.
    // The loop still runs to the end to see every pair of neighbours.
    let mut check_single = |glyph: &T, do_text_span: &mut bool| {
        if !*do_text_span {
            check_text_span_prop(glyph, text, context_color, font_container, do_text_span);
        }
    };

    for pair in glyphs.windows(2) {
        let (prev, next) = (&pair[0], &pair[1]);
        // Two glyphs in one cluster need a span.
        do_text_span |= prev.text_range() == next.text_range();
        check_single(prev, &mut do_text_span);
    }
    // `windows` visits pairs, so the last glyph is checked on its own.
    check_single(last, &mut do_text_span);
    do_text_span
}

fn check_text_span_prop<T: Glyph>(
    glyph: &T,
    text: &str,
    context_color: rgb::Color,
    font_container: &mut FontContainer,
    do_text_span: &mut bool,
) {
    let (identifier, pdf_glyph) =
        font_container.add_glyph(ColoredGlyph::new(glyph.glyph_id(), context_color));
    let Some(mut pdf_font) = font_container.get_from_identifier_mut(&identifier) else {
        return;
    };
    let glyph_text = text.get(glyph.text_range()).unwrap_or("");
    let codepoints = pdf_font.get_codepoints(pdf_glyph);

    if codepoints.is_some_and(|t| t != glyph_text) {
        // The glyph has other text already: only a span can give the text of this glyph.
        *do_text_span = true;
    } else if codepoints.is_none() {
        pdf_font.set_codepoints(pdf_glyph, glyph_text.to_string(), glyph.location());
    }
}
