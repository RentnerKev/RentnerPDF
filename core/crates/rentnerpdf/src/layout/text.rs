//! Text leaves: a text node's paragraph, shaped once while the tree is built
//! and broken into lines for every width the layout algorithms ask about.

use std::sync::Arc;

use taffy::AvailableSpace;

use super::fields::FieldText;
use super::paint_style::fill;
use crate::display::Fill;
use crate::error::Error;
use crate::style::{LineHeight, TextDecorations, TextStyle, TextTransform};
use crate::text::{
    FontChain, FontRegistry, LineHeight as TextLineHeight, LineLayout, MeasuredLines,
    ParagraphStyle, ShapedText, Typesetter,
};

/// Underline and strikeout of fonts without `post` or `OS/2` values: the
/// top of the line above the baseline and its thickness, per em.
const FALLBACK_UNDERLINE: (f32, f32) = (-0.1, 0.05);
const FALLBACK_STRIKEOUT: (f32, f32) = (0.3, 0.05);

/// A text decoration line: its top below the baseline (negative above),
/// its thickness and color, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DecorationLine {
    pub(super) offset: f32,
    pub(super) thickness: f32,
    pub(super) fill: Fill,
}

/// The decoration lines of a text in paint order (underline, overline,
/// line-through), placed with the metrics of the paragraph's primary
/// font, as browsers do; `None` without decorations.
fn decoration_lines(
    decorations: &TextDecorations,
    style: &ParagraphStyle,
    fonts: &FontRegistry,
    chain: &FontChain,
) -> Option<Box<[DecorationLine]>> {
    if decorations.is_empty() || style.font_size.is_nan() || style.font_size <= 0.0 {
        return None;
    }
    let face = chain.primary().and_then(|primary| fonts.face(primary.id));
    let size = style.font_size;
    let underline = face
        .and_then(|face| face.underline)
        .unwrap_or(FALLBACK_UNDERLINE);
    let strikeout = face
        .and_then(|face| face.strikeout)
        .unwrap_or(FALLBACK_STRIKEOUT);
    let ascent = face.map_or(0.8, |face| face.ascent);
    let line = |color: Option<crate::style::Rgba>, top: f32, thickness: f32| {
        color.map(|color| DecorationLine {
            offset: -top * size,
            thickness: thickness * size,
            fill: fill(color),
        })
    };
    let lines: Box<[DecorationLine]> = [
        line(decorations.underline, underline.0, underline.1),
        line(decorations.overline, ascent, underline.1),
        line(decorations.line_through, strikeout.0, strikeout.1),
    ]
    .into_iter()
    .flatten()
    .collect();
    Some(lines)
}

/// Lines may be this much (in points) wider than the box and still count as
/// fitting, as in line breaking, so a width measured from the same advances
/// never wraps through rounding.
const WIDTH_TOLERANCE: f32 = 1e-3;

pub(super) struct PreparedParagraph {
    style: Arc<ParagraphStyle>,
    chain: Arc<FontChain>,
}

pub(crate) struct TextLeaf {
    shaped: ShapedText,
    paragraph: Arc<PreparedParagraph>,
    transform: TextTransform,
    pub(super) fill: Fill,
    /// Underline, overline and line-through, if the text has any.
    pub(super) decorations: Option<Box<[DecorationLine]>>,
    min_content: f32,
    max_content: f32,
    max_content_height: f32,
    /// The lines at the final content width, set after sizing.
    pub(super) lines: LineLayout,
    line_width: Option<f32>,
    measured_lines: Option<MeasuredLines>,
    /// Placeholders of the text and the text it is shaped with.
    pub(super) fields: Option<Box<FieldText>>,
}

/// A text shaped with a leaf's style and the sizes measured from it; it
/// becomes the leaf's text with [`TextLeaf::apply`].
pub(super) struct Shaped {
    shaped: ShapedText,
    min_content: f32,
    max_content: f32,
    max_content_height: f32,
}

impl TextLeaf {
    /// A leaf with the style of a text node and no text yet: the tree
    /// builder shapes all texts afterwards, in parallel
    /// ([`TextLeaf::shape`], [`TextLeaf::apply`]).
    pub(super) fn unshaped(
        fonts: &FontRegistry,
        text_style: &TextStyle,
        language: Option<&str>,
    ) -> Self {
        Self::unshaped_with_prepared(
            fonts,
            text_style,
            prepare_paragraph(text_style, language, fonts),
        )
    }

    pub(super) fn unshaped_with_paragraph(
        fonts: &FontRegistry,
        text_style: &TextStyle,
        style: Arc<ParagraphStyle>,
    ) -> Self {
        let chain = fonts.font_chain(&style);
        Self::unshaped_with_prepared(
            fonts,
            text_style,
            Arc::new(PreparedParagraph { style, chain }),
        )
    }

    pub(super) fn unshaped_with_prepared(
        fonts: &FontRegistry,
        text_style: &TextStyle,
        paragraph: Arc<PreparedParagraph>,
    ) -> Self {
        Self {
            shaped: ShapedText::default(),
            decorations: decoration_lines(
                &text_style.decorations,
                &paragraph.style,
                fonts,
                &paragraph.chain,
            ),
            paragraph,
            transform: text_style.text_transform,
            fill: fill(text_style.color),
            min_content: 0.0,
            max_content: 0.0,
            max_content_height: 0.0,
            lines: LineLayout::default(),
            line_width: None,
            measured_lines: None,
            fields: None,
        }
    }

    /// Shapes `text` with this leaf's style; the leaf stays unchanged, so
    /// many leaves can be shaped at the same time.
    pub(super) fn shape(
        &self,
        typesetter: &mut Typesetter<'_>,
        text: &str,
    ) -> Result<Shaped, Error> {
        let transformed = transform(text, self.transform);
        // A zero font size draws nothing, as in CSS.
        let shaped = if self.paragraph.style.font_size > 0.0 {
            typesetter.shape(
                transformed.as_deref().unwrap_or(text),
                &self.paragraph.style,
                Some(&self.paragraph.chain),
            )?
        } else {
            ShapedText::default()
        };
        let (min_content, max_content, max_content_height) =
            shaped.intrinsic_sizes(&self.paragraph.style);
        Ok(Shaped {
            min_content,
            max_content,
            max_content_height,
            shaped,
        })
    }

    /// Makes a shaped text the leaf's text; lines are broken again by the
    /// next sizing.
    pub(super) fn apply(&mut self, shaped: Shaped) {
        self.shaped = shaped.shaped;
        self.min_content = shaped.min_content;
        self.max_content = shaped.max_content;
        self.max_content_height = shaped.max_content_height;
        self.lines = LineLayout::default();
        self.line_width = None;
        self.measured_lines = None;
    }

    /// Shapes `text` in place of the current text, with the same style;
    /// placeholders stay. Lines are broken again by the next sizing.
    pub(super) fn set_text(
        &mut self,
        typesetter: &mut Typesetter<'_>,
        text: &str,
    ) -> Result<(), Error> {
        let shaped = self.shape(typesetter, text)?;
        self.apply(shaped);
        if let Some(fields) = &mut self.fields {
            text.clone_into(&mut fields.current);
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
        let mut leaf = Self {
            shaped: ShapedText::default(),
            paragraph: Arc::clone(&self.paragraph),
            transform: self.transform,
            fill: self.fill,
            decorations: self.decorations.clone(),
            min_content: 0.0,
            max_content: 0.0,
            max_content_height: 0.0,
            lines: LineLayout::default(),
            line_width: None,
            measured_lines: None,
            fields: None,
        };
        leaf.apply(shaped);
        leaf.set_width(width);
        Ok(leaf)
    }

    pub(super) fn shaped(&self) -> &ShapedText {
        &self.shaped
    }

    /// Taffy's measure function: the content size for the known dimensions
    /// and the available space. Taffy passes known dimensions of the border
    /// box but the available space of the content box, so with a known width
    /// the content width is the available one.
    pub(super) fn measure(
        &mut self,
        known: taffy::Size<Option<f32>>,
        available: taffy::Size<AvailableSpace>,
    ) -> taffy::Size<f32> {
        let width = match (known.width, available.width) {
            (Some(_), AvailableSpace::Definite(content)) => content,
            (Some(width), _) => width,
            (None, AvailableSpace::MinContent) => self.min_content,
            (None, AvailableSpace::MaxContent) => self.max_content,
            (None, AvailableSpace::Definite(width)) => {
                width.min(self.max_content).max(self.min_content)
            }
        };
        let height = known.height.unwrap_or_else(|| self.height_at(width));
        taffy::Size { width, height }
    }

    fn height_at(&mut self, width: f32) -> f32 {
        if width + WIDTH_TOLERANCE >= self.max_content {
            self.measured_lines = None;
            return self.max_content_height;
        }
        if let Some(measured) = &self.measured_lines
            && measured.matches_width(width)
        {
            return measured.height;
        }
        let measured = self.shaped.measure_lines(&self.paragraph.style, width);
        let height = measured.height;
        self.measured_lines = Some(measured);
        height
    }

    /// Breaks the lines for the final content width.
    pub(super) fn set_width(&mut self, width: f32) {
        let width = width.max(0.0);
        let measured = self.measured_lines.take();
        if self
            .line_width
            .is_some_and(|previous| previous.to_bits() == width.to_bits())
        {
            return;
        }
        let clusters = &self.shaped.paragraph.clusters;
        // Without an internal breakpoint, a single line can only change its
        // alignment. Even a narrower box still holds the full line.
        if self.lines.lines.len() == 1
            && !self.shaped.has_discretionary_breaks()
            && clusters
                .windows(2)
                .all(|pair| !pair[0].hard_break && !pair[1].break_before)
        {
            self.lines.realign_single_line(&self.paragraph.style, width);
        } else {
            self.lines = self.shaped.lines_at(&self.paragraph.style, width, measured);
        }
        self.line_width = Some(width);
    }
}

/// `text-transform` with Unicode's full case mappings (`ß` becomes `SS`);
/// language-specific mappings such as the Turkish dotted `i` are not
/// applied yet. `capitalize` uppercases the first letter or digit of every
/// word, a word starting after white space. `None` keeps the text.
fn transform(text: &str, transform: TextTransform) -> Option<String> {
    match transform {
        TextTransform::None => None,
        TextTransform::Uppercase => Some(text.to_uppercase()),
        TextTransform::Lowercase => Some(text.to_lowercase()),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut word_start = true;
            for character in text.chars() {
                if character.is_whitespace() {
                    word_start = true;
                    out.push(character);
                } else if word_start && character.is_alphanumeric() {
                    word_start = false;
                    out.extend(character.to_uppercase());
                } else {
                    if character.is_alphanumeric() {
                        word_start = false;
                    }
                    out.push(character);
                }
            }
            Some(out)
        }
    }
}

/// The text pipeline's style for a text node: its class and typed styles plus
/// the language. `line-height: normal` uses the ascent and descent of the
/// paragraph's primary font, as browsers do.
pub(super) fn paragraph_style(
    text: &TextStyle,
    language: Option<&str>,
    fonts: &FontRegistry,
) -> ParagraphStyle {
    resolve_paragraph_style(text, language, fonts).0
}

pub(super) fn prepare_paragraph(
    text: &TextStyle,
    language: Option<&str>,
    fonts: &FontRegistry,
) -> Arc<PreparedParagraph> {
    let (style, chain) = resolve_paragraph_style(text, language, fonts);
    Arc::new(PreparedParagraph {
        style: Arc::new(style),
        chain,
    })
}

fn resolve_paragraph_style(
    text: &TextStyle,
    language: Option<&str>,
    fonts: &FontRegistry,
) -> (ParagraphStyle, Arc<FontChain>) {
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
    (style, chain)
}
