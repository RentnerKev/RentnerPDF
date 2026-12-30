//! Text leaves: a text node's paragraph, shaped once while the tree is built
//! and broken into lines for every width the layout algorithms ask about.

use std::sync::{Arc, LazyLock, OnceLock};

use super::geometry::{AvailableSpace, Size};

use super::fields::{FieldText, ResolvedText};
use super::inline::{InlineContent, InlineTagNode};
use super::paint_style::fill;
use crate::display::Fill;
use crate::error::Error;
use crate::style::{
    LineHeight, TextDecoration, TextDecorationLine, TextDecorationStyle, TextDecorations,
    TextStyle, TextTransform,
};
use crate::text::{
    Ellipsis, FontChain, FontRegistry, LineHeight as TextLineHeight, LineLayout, MeasuredLines,
    ParagraphStyle, ShapedText, TextWrapStyle, Truncation, Typesetter,
};

/// Underline and strikeout of fonts without `post` or `OS/2` values: the
/// top of the line above the baseline and its thickness, per em.
const FALLBACK_UNDERLINE: (f32, f32) = (-0.1, 0.05);
const FALLBACK_STRIKEOUT: (f32, f32) = (0.3, 0.05);

/// A line under, over or through a text: its top below the baseline
/// (negative above), its thickness and color, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DecorationLine {
    pub(super) line: TextDecorationLine,
    pub(super) style: TextDecorationStyle,
    pub(super) offset: f32,
    pub(super) thickness: f32,
    pub(super) fill: Fill,
    /// Whether only the font decides about its shape and place.
    pub(super) plain: bool,
}

/// What a font says about lines at a text of a size: the top above the
/// baseline and the thickness, in points.
#[derive(Clone, Copy)]
struct LineMetrics {
    underline: (f32, f32),
    strikeout: (f32, f32),
    ascent: f32,
}

impl LineMetrics {
    fn new(fonts: &FontRegistry, chain: &FontChain, size: f32) -> Self {
        let face = chain.primary().and_then(|primary| fonts.face(primary.id));
        let scale = |(top, thickness): (f32, f32)| (top * size, thickness * size);
        Self {
            underline: scale(
                face.and_then(|face| face.underline)
                    .unwrap_or(FALLBACK_UNDERLINE),
            ),
            strikeout: scale(
                face.and_then(|face| face.strikeout)
                    .unwrap_or(FALLBACK_STRIKEOUT),
            ),
            ascent: face.map_or(0.8, |face| face.ascent) * size,
        }
    }

    /// The top and thickness of a line.
    fn line(&self, line: TextDecorationLine) -> (f32, f32) {
        match line {
            TextDecorationLine::Underline => self.underline,
            TextDecorationLine::Overline => (self.ascent, self.underline.1),
            TextDecorationLine::LineThrough => self.strikeout,
        }
    }
}

/// The decoration lines of a text in paint order, placed with the metrics
/// of the paragraph's primary font, as browsers do; `None` without any.
pub(super) fn decoration_lines(
    decorations: &TextDecorations,
    style: &ParagraphStyle,
    fonts: &FontRegistry,
    chain: &FontChain,
) -> Option<Box<[DecorationLine]>> {
    let decorations = decorations.as_slice();
    if decorations.is_empty() || style.font_size.is_nan() || style.font_size <= 0.0 {
        return None;
    }
    let own = LineMetrics::new(fonts, chain, style.font_size);
    let line = |decoration: &TextDecoration| {
        let plain = decoration.is_plain();
        // The element that asks for a line decides about its thickness and
        // the place of an underline, as in browsers. A plain line follows
        // each word.
        let asking = decoration.font.as_ref().map_or(own, |font| {
            LineMetrics::new(fonts, &fonts.font_chain(&font.text_style()), font.size)
        });
        let place = if decoration.line == TextDecorationLine::Underline {
            asking
        } else {
            own
        };
        let (top, font_thickness) = place.line(decoration.line);
        let font_offset = -top;
        let thickness = decoration
            .thickness
            .unwrap_or_else(|| asking.line(decoration.line).1);
        let offset = match decoration.line {
            _ if plain => font_offset,
            // A thick line keeps away from the text.
            TextDecorationLine::Underline => decoration.offset.unwrap_or_else(|| {
                let distance = decoration
                    .thickness
                    .map_or(0.0, |thickness| thickness / 2.0);
                font_offset.max(distance)
            }),
            // Its lower edge stays in place, or its middle.
            TextDecorationLine::Overline => font_offset + font_thickness - thickness,
            TextDecorationLine::LineThrough => font_offset + (font_thickness - thickness) / 2.0,
        };
        DecorationLine {
            line: decoration.line,
            style: decoration.style,
            offset,
            thickness,
            fill: fill(decoration.color),
            plain,
        }
    };
    Some(decorations.iter().map(line).collect())
}

/// Lines may be this much (in points) wider than the box and still count as
/// fitting, as in line breaking, so a width measured from the same advances
/// never wraps through rounding.
const WIDTH_TOLERANCE: f32 = 1e-3;

pub(super) struct PreparedParagraph {
    pub(super) style: ParagraphStyle,
    pub(super) chain: Arc<FontChain>,
    pub(super) transform: TextTransform,
    /// Which lines of the paragraph's text end with an ellipsis.
    pub(super) truncation: Truncation,
    ellipsis: OnceLock<Arc<Ellipsis>>,
    /// The text starts after a list marker in its first line, which reaches
    /// this far below the baseline.
    marker_below: Option<f32>,
}

impl PreparedParagraph {
    /// The ellipsis in this style, shaped on first use.
    fn ellipsis(&self, typesetter: &mut Typesetter<'_>) -> Result<Arc<Ellipsis>, Error> {
        if let Some(ellipsis) = self.ellipsis.get() {
            return Ok(Arc::clone(ellipsis));
        }
        let ellipsis = typesetter.ellipsis(self.truncation, &self.style, &self.chain)?;
        Ok(Arc::clone(self.ellipsis.get_or_init(|| Arc::new(ellipsis))))
    }
}

pub(crate) struct TextLeaf {
    shaped: Option<Arc<ShapedText>>,
    pub(super) paragraph: Arc<PreparedParagraph>,
    pub(super) fill: Fill,
    /// Underline, overline and line-through, if the text has any.
    pub(super) decorations: Option<Box<[DecorationLine]>>,
    min_content: f32,
    max_content: f32,
    max_content_height: f32,
    /// The lines at the final content width, set after sizing.
    pub(super) lines: LineLayout,
    line_width: Option<f32>,
    measured_lines: Option<Box<MeasuredLines>>,
    /// Placeholders of the text and the text it is shaped with.
    pub(super) fields: Option<Box<FieldText>>,
    pub(super) inline: Option<Arc<InlineContent>>,
}

/// A text shaped with a leaf's style and the sizes measured from it; it
/// becomes the leaf's text with [`TextLeaf::apply`].
#[derive(Clone)]
pub(super) struct Shaped {
    text: Arc<ShapedText>,
    min_content: f32,
    max_content: f32,
    max_content_height: f32,
}

/// Shapes `text` in the style of `paragraph`; an inline paragraph also needs
/// the end offset of each of its parts.
pub(super) fn shape_parts(
    typesetter: &mut Typesetter<'_>,
    paragraph: &PreparedParagraph,
    inline: Option<&InlineContent>,
    text: &str,
    ends: Option<&[usize]>,
) -> Result<Shaped, Error> {
    let mut shaped = if let Some(inline) = inline {
        inline.shape(typesetter, paragraph, text, ends)?
    } else if paragraph.style.font_size > 0.0 {
        let transformed = transform(text, paragraph.transform);
        typesetter.shape(
            transformed.as_deref().unwrap_or(text),
            &paragraph.style,
            Some(&paragraph.chain),
        )?
    } else {
        // A zero font size draws nothing, as in CSS.
        ShapedText::default()
    };
    if paragraph.truncation.is_active() {
        shaped.set_ellipsis(paragraph.ellipsis(typesetter)?);
    }
    shaped.marker_below = paragraph.marker_below;
    let (min_content, max_content, max_content_height) = shaped.intrinsic_sizes(&paragraph.style);
    Ok(Shaped {
        min_content,
        max_content,
        max_content_height,
        text: Arc::new(shaped),
    })
}

static EMPTY_TEXT: LazyLock<ShapedText> = LazyLock::new(ShapedText::default);

impl TextLeaf {
    /// A leaf with the style of a text node and no text yet: the tree
    /// builder shapes all texts afterwards, in parallel
    /// ([`TextLeaf::shape`], [`TextLeaf::apply`]).
    pub(super) fn unshaped_with_prepared(
        fonts: &FontRegistry,
        text_style: &TextStyle,
        paragraph: Arc<PreparedParagraph>,
    ) -> Self {
        let decorations = decoration_lines(
            &text_style.decorations,
            &paragraph.style,
            fonts,
            &paragraph.chain,
        );
        Self::empty(paragraph, fill(text_style.color), decorations)
    }

    /// A leaf with `paragraph`'s style and no text, sizes or placeholders.
    pub(super) fn empty(
        paragraph: Arc<PreparedParagraph>,
        fill: Fill,
        decorations: Option<Box<[DecorationLine]>>,
    ) -> Self {
        Self {
            shaped: None,
            paragraph,
            fill,
            decorations,
            min_content: 0.0,
            max_content: 0.0,
            max_content_height: 0.0,
            lines: LineLayout::default(),
            line_width: None,
            measured_lines: None,
            fields: None,
            inline: None,
        }
    }

    /// Shapes `text` with this leaf's style; the leaf stays unchanged, so
    /// many leaves can be shaped at the same time.
    pub(super) fn shape(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &str,
    ) -> Result<Shaped, Error> {
        shape_parts(typesetter, &self.paragraph, None, text, None)
    }

    pub(super) fn shape_resolved(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &ResolvedText,
    ) -> Result<Shaped, Error> {
        self.shape_parts(typesetter, &text.text, text.ends.as_deref())
    }

    /// Shapes `text`; an inline paragraph also needs the end offset of each
    /// of its parts.
    pub(super) fn shape_parts(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &str,
        ends: Option<&[usize]>,
    ) -> Result<Shaped, Error> {
        shape_parts(
            typesetter,
            &self.paragraph,
            self.inline.as_deref(),
            text,
            ends,
        )
    }

    /// Where each note in the text is, as a byte offset in its paragraph;
    /// `None` for a text without characters.
    pub(super) fn note_places(&self) -> Option<&[usize]> {
        self.shaped().notes.as_deref()
    }

    /// What [`shape_parts`] needs of the leaf, for a thread that cannot
    /// borrow it.
    pub(super) fn shared_style(&self) -> (Arc<PreparedParagraph>, Option<Arc<InlineContent>>) {
        (Arc::clone(&self.paragraph), self.inline.clone())
    }

    /// The leaf's style without its text, for [`TextLeaf::with_text`] on a
    /// thread that cannot borrow the leaf.
    pub(super) fn without_text(&self) -> Self {
        let mut leaf = Self::empty(
            Arc::clone(&self.paragraph),
            self.fill,
            self.decorations.clone(),
        );
        leaf.inline.clone_from(&self.inline);
        leaf
    }

    /// Makes a shaped text the leaf's text; lines are broken again by the
    /// next sizing.
    pub(super) fn apply(&mut self, shaped: Shaped) {
        self.min_content = shaped.min_content;
        self.max_content = shaped.max_content;
        self.max_content_height = shaped.max_content_height;
        self.shaped = Some(shaped.text);
        self.lines = LineLayout::default();
        self.line_width = None;
        self.measured_lines = None;
    }

    /// Starts the first line `width` points later, for a list marker that
    /// reaches `below` its baseline.
    pub(super) fn indent(&mut self, width: f32, below: f32) {
        let own = &self.paragraph;
        let mut style = own.style.clone();
        style.text_indent.points += width;
        let below = own.marker_below.map_or(below, |own| own.max(below));
        if let Some(text) = &mut self.shaped {
            let text = Arc::make_mut(text);
            text.marker_below = Some(below);
            let sizes = text.intrinsic_sizes(&style);
            (self.min_content, self.max_content, self.max_content_height) = sizes;
        }
        self.paragraph = Arc::new(PreparedParagraph {
            style,
            chain: Arc::clone(&own.chain),
            transform: own.transform,
            truncation: own.truncation,
            ellipsis: own.ellipsis.clone(),
            marker_below: Some(below),
        });
    }

    /// Shapes `text` in place of the current text, with the same style;
    /// placeholders stay. Lines are broken again by the next sizing.
    pub(super) fn set_resolved(
        &mut self,
        typesetter: &mut Typesetter<'_>,
        text: ResolvedText,
    ) -> Result<(), Error> {
        let shaped = self.shape_resolved(typesetter, &text)?;
        self.apply(shaped);
        if let Some(fields) = &mut self.fields {
            fields.current = text;
        }
        Ok(())
    }

    /// The same paragraph style with another text, broken into lines at
    /// `width`: running sums shaped after pagination.
    pub(super) fn with_text(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &str,
        width: f32,
    ) -> Result<Self, Error> {
        let shaped = self.shape(typesetter, text)?;
        Ok(self.with_shape(shaped, width))
    }

    pub(super) fn with_resolved_text(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &ResolvedText,
        width: f32,
    ) -> Result<Self, Error> {
        let shaped = self.shape_resolved(typesetter, text)?;
        Ok(self.with_shape(shaped, width))
    }

    fn with_shape(&self, shaped: Shaped, width: f32) -> Self {
        let mut leaf = self.without_text();
        leaf.apply(shaped);
        leaf.set_width(width);
        leaf
    }

    pub(super) fn inline_tags(&self) -> &[InlineTagNode] {
        self.inline
            .as_ref()
            .map_or(&[], |inline| inline.tags.as_slice())
    }

    pub(super) fn inline_link_alt(&self, index: u32) -> Option<String> {
        Some(
            self.inline_tags()
                .get(index as usize)?
                .link
                .as_ref()?
                .label
                .clone(),
        )
    }

    /// Characters no font covers, including those of an ellipsis that shows.
    pub(super) fn missing(&self) -> &[char] {
        self.lines
            .paragraph
            .as_deref()
            .map_or_else(|| self.shaped().missing(), |paragraph| &paragraph.missing)
    }

    pub(super) fn shaped(&self) -> &ShapedText {
        self.shaped.as_deref().unwrap_or_else(|| &EMPTY_TEXT)
    }

    /// Identity of the prepared style, including language and transform.
    /// Different leaves sharing this style can reuse the same shaped text.
    pub(super) fn shape_style(&self) -> *const PreparedParagraph {
        Arc::as_ptr(&self.paragraph)
    }

    /// Measures the content box for the requested width and available space.
    pub(super) fn measure(
        &mut self,
        known: Size<Option<f32>>,
        available: Size<AvailableSpace>,
    ) -> Size<f32> {
        let width = self.width_at(known.width, available.width);
        let height = known.height.unwrap_or_else(|| self.height_at(width));
        Size { width, height }
    }

    pub(super) fn width_at(&self, known: Option<f32>, available: AvailableSpace) -> f32 {
        match (known, available) {
            (Some(_), AvailableSpace::Definite(content)) => content,
            (Some(width), _) => width,
            (None, AvailableSpace::MinContent) => self.min_content,
            (None, AvailableSpace::CutContent) => self.cut_content(),
            (None, AvailableSpace::MaxContent) => self.max_content,
            (None, AvailableSpace::Definite(width)) => {
                width.min(self.max_content).max(self.min_content)
            }
        }
    }

    /// The min-content width if lines can end with an ellipsis before it.
    fn cut_content(&self) -> f32 {
        self.paragraph
            .ellipsis
            .get()
            .filter(|ellipsis| ellipsis.shortens_lines())
            .map_or(self.min_content, |ellipsis| {
                self.min_content.min(ellipsis.width())
            })
    }

    /// Whether no line has to wrap at `width`.
    fn fits_on_lines(&self, width: f32) -> bool {
        // The content sizes leave out a relative indent, so the first line
        // can need more than the widest line did.
        width + WIDTH_TOLERANCE >= self.max_content
            && self.paragraph.style.text_indent.percent == 0.0
    }

    /// The work of finding the height at `width`, in the units of
    /// [`LayoutCaches::charge`](super::sizing::LayoutCaches::charge).
    pub(super) fn line_work(&self, width: f32) -> usize {
        let measured = self.measured_lines.as_ref();
        if self.fits_on_lines(width) || measured.is_some_and(|lines| lines.matches_width(width)) {
            return 0;
        }
        let shaped = self.shaped();
        let clusters = shaped.paragraph.clusters.len();
        let passes = match self.paragraph.style.text_wrap_style {
            TextWrapStyle::Auto if shaped.has_alternate_shape() => 2,
            TextWrapStyle::Auto => 1,
            TextWrapStyle::Balance => 8,
            TextWrapStyle::Pretty => 32,
        };
        clusters.saturating_mul(passes).div_ceil(16)
    }

    fn height_at(&mut self, width: f32) -> f32 {
        if self.fits_on_lines(width) {
            self.measured_lines = None;
            return self.max_content_height;
        }
        if let Some(measured) = &self.measured_lines
            && measured.matches_width(width)
        {
            return measured.height;
        }
        let measured = self.shaped().measure_lines(&self.paragraph.style, width);
        let height = measured.height;
        self.measured_lines = Some(Box::new(measured));
        height
    }

    /// The baseline of a line of the paragraph without any text.
    pub(super) fn empty_baseline(&self) -> f32 {
        self.shaped().empty_baseline(&self.paragraph.style)
    }

    /// The first baseline at content width `width`, from the top of the
    /// content.
    pub(super) fn first_baseline(&mut self, width: f32) -> Option<f32> {
        self.set_width(width);
        let line = self.lines.lines.first()?;
        Some(line.top + line.baseline)
    }

    /// Breaks the lines for the final content width.
    pub(super) fn set_width(&mut self, width: f32) {
        let width = width.max(0.0);
        let measured = self.measured_lines.take().map(|measured| *measured);
        if self
            .line_width
            .is_some_and(|previous| previous.to_bits() == width.to_bits())
        {
            return;
        }
        let shaped = self.shaped();
        let clusters = &shaped.paragraph.clusters;
        // Without an internal breakpoint, a single line can only change its
        // alignment, unless an ellipsis cuts it. Even a narrower box still
        // holds the full line.
        if self.lines.lines.len() == 1
            && shaped.ellipsis.is_none()
            && shaped.marker_below.is_none()
            && !shaped.has_alternate_shape()
            && clusters.windows(2).all(|pair| {
                !pair[0].is_hard_break() && !pair[1].break_before() && !pair[1].emergency_before()
            })
        {
            self.lines.realign_single_line(&self.paragraph.style, width);
        } else if measured.is_none()
            && let Some(layout) =
                shaped.single_line_at(&self.paragraph.style, width, self.max_content)
        {
            self.lines = layout;
        } else {
            self.lines = shaped.lines_at(&self.paragraph.style, width, measured);
        }
        self.line_width = Some(width);
    }
}

/// `text-transform` with Unicode's full case mappings (`ß` becomes `SS`);
/// language-specific mappings such as the Turkish dotted `i` are not
/// applied yet. `capitalize` uppercases the first letter or digit of every
/// word, a word starting after white space. `None` keeps the text.
pub(super) fn transform(text: &str, transform: TextTransform) -> Option<String> {
    match transform {
        TextTransform::None => None,
        TextTransform::Uppercase => Some(text.to_uppercase()),
        TextTransform::Lowercase => Some(text.to_lowercase()),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut word_start = true;
            for character in text.chars() {
                if starts_word(&mut word_start, character) {
                    out.extend(character.to_uppercase());
                } else {
                    out.push(character);
                }
            }
            Some(out)
        }
    }
}

pub(super) fn starts_word(word_start: &mut bool, character: char) -> bool {
    if character.is_whitespace() {
        *word_start = true;
    } else if character.is_alphanumeric() {
        return std::mem::replace(word_start, false);
    }
    false
}

/// The text pipeline's style for a text node: its class and typed styles plus
/// the language. `line-height: normal` uses the ascent and descent of the
/// paragraph's primary font, as browsers do.
pub(super) fn prepare_paragraph(
    text: &TextStyle,
    language: Option<&str>,
    fonts: &FontRegistry,
) -> Arc<PreparedParagraph> {
    let mut style = ParagraphStyle {
        language: language.map(str::to_owned),
        ..text.paragraph.clone()
    };
    let chain = fonts.font_chain(&style);
    style.line_height = match text.line_height {
        LineHeight::Points(points) => TextLineHeight::Points(points),
        LineHeight::Normal => chain
            .primary()
            .and_then(|primary| fonts.face(primary.id))
            .map_or(TextLineHeight::default(), |face| {
                TextLineHeight::Points((face.ascent + face.descent) * style.font_size)
            }),
    };
    Arc::new(PreparedParagraph {
        style,
        chain,
        transform: text.text_transform,
        truncation: text.truncation,
        ellipsis: OnceLock::new(),
        marker_below: None,
    })
}
