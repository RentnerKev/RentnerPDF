//! Paragraph styles: the resolved CSS properties the text pipeline reads.
//!
//! Layout fills them from the resolved `className` and typed styles.

use crate::error::{Error, ErrorCode};
use crate::ir::{FontSynthesis, OverflowWrap, WordBreak};

/// Font slant, as CSS `font-style`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

/// Horizontal alignment of lines, as CSS `text-align`.
///
/// `Start` and `End` follow the base direction of each line's bidi paragraph.
/// `Justify` stretches word separators or eligible gaps between Han, kana or Thai
/// clusters. The last line and lines that end in a forced break stay
/// start-aligned (CSS `text-align-last: auto`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextAlign {
    #[default]
    Start,
    End,
    Left,
    Right,
    Center,
    Justify,
}

/// Where words may be hyphenated, as CSS `hyphens`.
///
/// A hyphenated line ends with the hyphen glyph of the font that set the
/// line's last letter (U+2010, else U+002D). Text extraction gives the word
/// without the hyphen: the inserted glyph maps to U+00AD SOFT HYPHEN.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Hyphens {
    /// Never: soft hyphens (U+00AD) are no break opportunities either.
    None,
    /// Only at soft hyphens (U+00AD) in the text, the CSS initial value.
    #[default]
    Manual,
    /// At soft hyphens and at the hyphenation points of the paragraph's
    /// [`language`](ParagraphStyle::language). Words of at least five letters
    /// break with at least two letters on each side (three at the end in
    /// English and Portuguese); a word with a soft hyphen breaks only there.
    Auto,
}

/// How lines are chosen, as CSS `text-wrap-style`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextWrapStyle {
    /// Greedy (first-fit): every line takes as much as fits.
    #[default]
    Auto,
    /// Total-fit (Knuth–Plass): the breaks of the whole paragraph are chosen
    /// together for even lines, few hyphens and no very short last line
    /// (Tailwind's `text-pretty`).
    Pretty,
    /// The same number of lines as greedy breaking, as equally long as
    /// possible: the narrowest width that does not add a line (Tailwind's
    /// `text-balance`, for headings).
    Balance,
}

/// How white space collapses, as CSS `white-space-collapse`.
///
/// Every mode turns CR LF and CR into a line feed. Vertical tabs, form
/// feeds, NEL (U+0085), LS (U+2028) and PS (U+2029) stay forced breaks in
/// every mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum WhiteSpaceCollapse {
    /// Spaces and tabs collapse into one space and disappear at the start
    /// and end of a line; a line feed becomes a collapsible space
    /// (`white-space: normal` and `nowrap`).
    Collapse,
    /// Spaces stay and tabs advance to the next multiple of eight characters
    /// since the last forced break; a line feed is a forced break
    /// (`white-space: pre` and `pre-wrap`).
    Preserve,
    /// Spaces and tabs collapse as in [`Collapse`](Self::Collapse), but a
    /// line feed is a forced break (`white-space: pre-line`). RentnerPDF's
    /// initial value, so a line feed in a `Text` starts a new line.
    #[default]
    PreserveBreaks,
    /// Preserves white space like [`Preserve`](Self::Preserve)
    /// (`white-space: break-spaces`). Preserved spaces still hang at a line
    /// end and add no wrap opportunity between them.
    BreakSpaces,
}

/// Whether lines wrap at soft wrap opportunities, as CSS `text-wrap-mode`.
///
/// Forced breaks always end a line. Where two styles meet, the nearest
/// common ancestor of the two characters decides, as in CSS.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextWrapMode {
    #[default]
    Wrap,
    /// No soft wraps, hyphenation points or `overflow-wrap` breaks.
    NoWrap,
}

/// Base direction of the text, as the HTML `dir` attribute.
///
/// `Auto` takes the direction of the first strong character of each bidi
/// paragraph (UAX #9 P2/P3), like `dir="auto"` per line of input: every forced
/// break (`\n`) starts a new bidi paragraph.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextDirection {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

/// Indentation of the first line of a paragraph, as CSS `text-indent`: the
/// sum of both parts. A negative indent moves the line out of the paragraph.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TextIndent {
    pub points: f32,
    /// Percentage of the line width; nothing without a line width.
    pub percent: f32,
}

impl TextIndent {
    pub(crate) fn is_zero(self) -> bool {
        self == Self::default()
    }

    /// The indentation in points of lines `max_width` wide.
    pub(crate) fn resolve(self, max_width: f32) -> f32 {
        if self.percent == 0.0 || !max_width.is_finite() {
            return self.points;
        }
        let indent = self.points + self.percent / 100.0 * max_width;
        if indent.is_finite() { indent } else { 0.0 }
    }
}

/// Distance between baselines, as CSS `line-height`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LineHeight {
    /// A multiple of the font size (CSS `<number>`).
    Factor(f32),
    /// An absolute length in points (CSS `<length>`).
    Points(f32),
}

impl Default for LineHeight {
    /// 1.5, the line height of Tailwind's preflight.
    fn default() -> Self {
        Self::Factor(1.5)
    }
}

impl LineHeight {
    /// The line height in points for `font_size`.
    #[must_use]
    pub fn resolve(self, font_size: f32) -> f32 {
        match self {
            Self::Factor(factor) => factor * font_size,
            Self::Points(points) => points,
        }
    }
}

/// The style of one paragraph.
#[derive(Debug, Clone, PartialEq)]
pub struct ParagraphStyle {
    /// Family names in priority order, as CSS `font-family`. Names are
    /// compared ASCII case-insensitively with the family read from each font.
    /// Generic names such as `sans-serif` and names no registered font
    /// defines select the default family (the first registered font's family).
    pub font_family: Vec<String>,
    /// CSS weight from 1 to 1000; 400 is normal, 700 bold.
    pub font_weight: u16,
    pub font_style: FontStyle,
    /// Whether missing bold and italic faces may be synthesized at paint time.
    pub font_synthesis: FontSynthesis,
    /// Width as a CSS `font-stretch` percentage from 50 to 200; 100 is
    /// normal. Selects condensed or expanded faces and sets the `wdth`
    /// axis of variable fonts.
    pub font_stretch: f32,
    /// Explicit axis positions of variable fonts, as CSS
    /// `font-variation-settings`; they override the axes that weight,
    /// stretch, slant and size set. Axes a font lacks are ignored.
    pub font_variations: Vec<FontVariation>,
    /// Font size in points.
    pub font_size: f32,
    pub line_height: LineHeight,
    pub text_align: TextAlign,
    /// Moves the first line in from the side it starts at. Lines after a
    /// forced break are not indented.
    pub text_indent: TextIndent,
    pub direction: TextDirection,
    /// Line width in points; lines break at opportunities that fit (see
    /// [`text_wrap_style`](Self::text_wrap_style)). `f32::INFINITY` breaks
    /// only at forced breaks.
    pub max_width: f32,
    /// Language as a BCP 47 tag, for example `de-DE`; selects
    /// language-specific glyph forms while shaping and the hyphenation
    /// patterns of [`Hyphens::Auto`].
    pub language: Option<String>,
    /// Extra space after every cluster in points, as CSS `letter-spacing`.
    /// Non-zero spacing turns off optional ligatures, as CSS requires.
    pub letter_spacing: f32,
    pub hyphens: Hyphens,
    /// Where typographic characters within a word may wrap.
    pub word_break: WordBreak,
    /// Whether an otherwise unbreakable segment may wrap to avoid overflow.
    pub overflow_wrap: OverflowWrap,
    /// How spaces, tabs and line feeds collapse.
    pub white_space_collapse: WhiteSpaceCollapse,
    /// Whether lines may wrap at soft wrap opportunities.
    pub text_wrap_mode: TextWrapMode,
    pub text_wrap_style: TextWrapStyle,
    /// Numeric glyph forms (CSS `font-variant-numeric`).
    pub numeric: NumericVariants,
}

impl Default for ParagraphStyle {
    fn default() -> Self {
        Self {
            font_family: Vec::new(),
            font_weight: 400,
            font_style: FontStyle::Normal,
            font_synthesis: FontSynthesis::None,
            font_stretch: 100.0,
            font_variations: Vec::new(),
            // 16 px, the browser default font size.
            font_size: 12.0,
            line_height: LineHeight::default(),
            text_align: TextAlign::Start,
            text_indent: TextIndent::default(),
            direction: TextDirection::Auto,
            max_width: f32::INFINITY,
            language: None,
            letter_spacing: 0.0,
            hyphens: Hyphens::Manual,
            word_break: WordBreak::Normal,
            overflow_wrap: OverflowWrap::Normal,
            white_space_collapse: WhiteSpaceCollapse::PreserveBreaks,
            text_wrap_mode: TextWrapMode::Wrap,
            text_wrap_style: TextWrapStyle::Auto,
            numeric: NumericVariants::default(),
        }
    }
}

/// Numeric glyph forms, as CSS `font-variant-numeric`. Each value turns on
/// an OpenType feature while shaping; fonts without the feature keep their
/// default forms, as in browsers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NumericVariants {
    /// `lining-nums` (`lnum`) or `oldstyle-nums` (`onum`).
    pub figures: NumericFigures,
    /// `proportional-nums` (`pnum`) or `tabular-nums` (`tnum`).
    pub spacing: NumericSpacing,
    /// `diagonal-fractions` (`frac`) or `stacked-fractions` (`afrc`).
    pub fractions: NumericFractions,
    /// `ordinal` (`ordn`).
    pub ordinal: bool,
    /// `slashed-zero` (`zero`).
    pub slashed_zero: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NumericFigures {
    #[default]
    Normal,
    Lining,
    Oldstyle,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NumericSpacing {
    #[default]
    Normal,
    Proportional,
    Tabular,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum NumericFractions {
    #[default]
    Normal,
    Diagonal,
    Stacked,
}

impl NumericVariants {
    /// The OpenType features these forms turn on.
    pub(crate) fn features(self) -> impl Iterator<Item = &'static [u8; 4]> {
        [
            match self.figures {
                NumericFigures::Normal => None,
                NumericFigures::Lining => Some(b"lnum"),
                NumericFigures::Oldstyle => Some(b"onum"),
            },
            match self.spacing {
                NumericSpacing::Normal => None,
                NumericSpacing::Proportional => Some(b"pnum"),
                NumericSpacing::Tabular => Some(b"tnum"),
            },
            match self.fractions {
                NumericFractions::Normal => None,
                NumericFractions::Diagonal => Some(b"frac"),
                NumericFractions::Stacked => Some(b"afrc"),
            },
            self.ordinal.then_some(b"ordn"),
            self.slashed_zero.then_some(b"zero"),
        ]
        .into_iter()
        .flatten()
    }

    /// A distinct byte per combination, for cache keys.
    pub(crate) fn bits(self) -> u8 {
        let figures = match self.figures {
            NumericFigures::Normal => 0,
            NumericFigures::Lining => 1,
            NumericFigures::Oldstyle => 2,
        };
        let spacing = match self.spacing {
            NumericSpacing::Normal => 0,
            NumericSpacing::Proportional => 1,
            NumericSpacing::Tabular => 2,
        };
        let fractions = match self.fractions {
            NumericFractions::Normal => 0,
            NumericFractions::Diagonal => 1,
            NumericFractions::Stacked => 2,
        };
        figures
            | spacing << 2
            | fractions << 4
            | u8::from(self.ordinal) << 6
            | u8::from(self.slashed_zero) << 7
    }
}

/// Font sizes above this are rejected; PDF pages end at 14,400 pt.
pub(crate) const MAX_FONT_SIZE: f32 = 14_400.0;

/// The `font-stretch` range of CSS Fonts 4 (`ultra-condensed` to
/// `ultra-expanded`).
const MIN_FONT_STRETCH: f32 = 50.0;
const MAX_FONT_STRETCH: f32 = 200.0;

/// One axis position of CSS `font-variation-settings`, for example
/// `"wght" 650`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontVariation {
    pub(crate) tag: [u8; 4],
    pub value: f32,
}

impl FontVariation {
    /// An axis position; `None` unless `tag` is four printable ASCII
    /// characters (an OpenType tag such as `wght` or `GRAD`).
    #[must_use]
    pub fn new(tag: &str, value: f32) -> Option<Self> {
        let tag: [u8; 4] = tag.as_bytes().try_into().ok()?;
        tag.iter()
            .all(|byte| (0x20..=0x7E).contains(byte))
            .then_some(Self { tag, value })
    }

    /// The axis tag, for example `wght`.
    #[must_use]
    pub fn tag(&self) -> &str {
        std::str::from_utf8(&self.tag).unwrap_or("????")
    }
}

impl ParagraphStyle {
    /// Whether spaces at the end of a line hang. Preserved spaces in text
    /// that does not wrap (`white-space: pre`) take their width.
    pub(super) fn spaces_hang(&self) -> bool {
        self.text_wrap_mode == TextWrapMode::Wrap
            || matches!(
                self.white_space_collapse,
                WhiteSpaceCollapse::Collapse | WhiteSpaceCollapse::PreserveBreaks
            )
    }

    pub(super) fn wrapping_hyphens(&self) -> Hyphens {
        if self.word_break == WordBreak::BreakAll {
            Hyphens::None
        } else {
            self.hyphens
        }
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        let invalid = |message: String| Err(Error::new(ErrorCode::InvalidDocument, message));
        if !(self.font_size > 0.0 && self.font_size <= MAX_FONT_SIZE) {
            return invalid(format!(
                "font size {} pt is outside 0–{MAX_FONT_SIZE} pt",
                self.font_size
            ));
        }
        if !(1..=1000).contains(&self.font_weight) {
            return invalid(format!(
                "font weight {} is outside 1–1000",
                self.font_weight
            ));
        }
        if !(MIN_FONT_STRETCH..=MAX_FONT_STRETCH).contains(&self.font_stretch) {
            return invalid(format!(
                "font stretch {} % is outside {MIN_FONT_STRETCH}–{MAX_FONT_STRETCH} %",
                self.font_stretch
            ));
        }
        if let Some(variation) = self
            .font_variations
            .iter()
            .find(|variation| !variation.value.is_finite())
        {
            return invalid(format!(
                "font variation {} has the invalid value {}",
                variation.tag(),
                variation.value
            ));
        }
        let line_height = self.line_height.resolve(self.font_size);
        if !(line_height.is_finite() && line_height >= 0.0) {
            return invalid(format!("line height {line_height} pt is invalid"));
        }
        if self.max_width.is_nan() || self.max_width < 0.0 {
            return invalid(format!("line width {} pt is invalid", self.max_width));
        }
        let indent = self.text_indent;
        if !(indent.points.is_finite() && indent.percent.is_finite()) {
            return invalid(format!(
                "text indent {} pt + {} % is invalid",
                indent.points, indent.percent
            ));
        }
        if !self.letter_spacing.is_finite() {
            return invalid(format!(
                "letter spacing {} pt is invalid",
                self.letter_spacing
            ));
        }
        Ok(())
    }
}
