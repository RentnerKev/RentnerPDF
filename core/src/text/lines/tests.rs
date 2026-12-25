use super::*;
use crate::cancel::CancelToken;
use crate::display::Fill;
use crate::limits::Limits;
use crate::text::breaking::TOLERANCE;
use crate::text::{DEFAULT_MAX_RUNS, FontOrigin, FontRegistry, RunCache, TextContext, Typesetter};

const BLACK: Fill = Fill {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    opacity: 1.0,
};

/// What a test typesetter borrows besides its fonts.
struct Render {
    limits: Limits,
    cancel: CancelToken,
    runs: RunCache,
}

impl Render {
    fn new() -> Self {
        Self {
            limits: Limits::default(),
            cancel: CancelToken::new(),
            runs: RunCache::new(DEFAULT_MAX_RUNS),
        }
    }

    fn typesetter<'a>(&'a self, fonts: &'a FontRegistry) -> Typesetter<'a> {
        Typesetter::new(TextContext {
            fonts,
            runs: &self.runs,
            limits: &self.limits,
            cancel: &self.cancel,
            progress: &crate::progress::NO_PROGRESS,
            hyphenation: None,
        })
    }
}

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "bundled font fixtures and test inputs are valid"
)]
fn justified_han_gaps_position_glyphs_across_fallback_runs() -> Result<(), crate::Error> {
    let mut fonts = FontRegistry::default();
    for font in [
        include_bytes!("../../../../fixtures/fonts/NotoSansSC-Subset.otf").as_slice(),
        include_bytes!("../../../../fixtures/fonts/NotoSansCJKjp-Subset.otf").as_slice(),
    ] {
        fonts.register(font.to_vec(), FontOrigin::User).unwrap();
    }
    let render = Render::new();
    let mut typesetter = render.typesetter(&fonts);
    let style = ParagraphStyle {
        max_width: 52.0,
        ..ParagraphStyle::default()
    };
    let text = typesetter
        .shape("中邊\u{e0101}文，中文中文", &style, None)
        .unwrap();
    let glyph_runs = |text_align| {
        let layout = text.lines(&ParagraphStyle {
            text_align,
            ..style.clone()
        });
        let line = &layout.lines[0];
        assert_eq!(&text.paragraph.text[line.text()], "中邊\u{e0101}文，");
        text.paragraph.glyph_runs(line, 0.0, 0.0, BLACK)
    };
    let natural = glyph_runs(TextAlign::Start)?;
    let expanded = glyph_runs(TextAlign::Justify)?;
    assert_eq!(
        expanded
            .iter()
            .map(|run| run.text.as_str())
            .collect::<Vec<_>>(),
        ["中", "邊\u{e0101}", "文，"]
    );
    assert_eq!(natural.len(), expanded.len());
    // The two gaps bridge fallback runs. No extra advance belongs to
    // the comma, and the preceding ideograph and comma stay together.
    let natural_width: f32 = natural
        .iter()
        .map(|run| run.glyphs.iter().map(|glyph| glyph.advance).sum::<f32>() * run.size)
        .sum();
    let gap = (style.max_width - natural_width) / 2.0;
    assert!(gap > TOLERANCE);
    for ((base, wide), (offset, added_advance)) in
        natural
            .iter()
            .zip(&expanded)
            .zip([(0.0, gap), (gap, gap), (2.0 * gap, 0.0)])
    {
        assert_eq!(base.glyphs.len(), wide.glyphs.len());
        assert!((wide.x - base.x - offset).abs() < TOLERANCE);
        for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
            let added = if index + 1 == wide.glyphs.len() {
                added_advance
            } else {
                0.0
            };
            assert_eq!(base.id, wide_glyph.id);
            assert_eq!(base.text(), wide_glyph.text());
            assert_eq!(base.x_offset, wide_glyph.x_offset);
            assert_eq!(base.y_offset, wide_glyph.y_offset);
            assert!(((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE);
        }
    }
    Ok(())
}

#[cfg(feature = "line-break-dictionaries")]
#[test]
#[allow(
    clippy::unwrap_used,
    reason = "bundled font fixture and test inputs are valid"
)]
fn thai_justification_adds_advance_only_before_eligible_clusters() -> Result<(), crate::Error> {
    let mut fonts = FontRegistry::default();
    fonts
        .register(
            include_bytes!("../../../../fixtures/fonts/NotoSansThai-Regular.ttf").to_vec(),
            FontOrigin::Default,
        )
        .unwrap();
    let render = Render::new();
    let mut typesetter = render.typesetter(&fonts);
    let mut style = ParagraphStyle {
        language: Some("th".to_owned()),
        ..ParagraphStyle::default()
    };
    let first = "ภาษาไทยไม่มี";
    let natural_width = typesetter.paragraph(first, &style).unwrap().width();
    style.max_width = natural_width + 5.0;
    let shaped = typesetter.shape("ภาษาไทยไม่มีการ", &style, None).unwrap();
    let natural = shaped.lines(&style);
    style.text_align = TextAlign::Justify;
    let expanded = shaped.lines(&style);
    let line = &expanded.lines[0];
    assert_eq!(&shaped.paragraph.text[line.text()], first);
    assert_eq!(line.text(), natural.lines[0].text());
    assert_eq!(line.word_spacing(), 0.0);
    assert!((line.width() - style.max_width).abs() < TOLERANCE);

    let paint = |line: &Line| {
        Ok::<_, crate::Error>(
            shaped
                .paragraph
                .glyph_runs(line, 0.0, 0.0, BLACK)?
                .pop()
                .unwrap(),
        )
    };
    let base = paint(&natural.lines[0])?;
    let wide = paint(line)?;
    assert_eq!(base.x, wide.x);
    assert_eq!(base.glyphs.len(), wide.glyphs.len());
    let positions = ["ภาษา".len(), "ภาษาไทย".len()];
    let extra = (style.max_width - natural.lines[0].width()) / positions.len() as f32;
    for (index, (base, wide_glyph)) in base.glyphs.iter().zip(&wide.glyphs).enumerate() {
        assert_eq!(base.id, wide_glyph.id);
        assert_eq!(base.text(), wide_glyph.text());
        assert_eq!(base.x_offset, wide_glyph.x_offset);
        assert_eq!(base.y_offset, wide_glyph.y_offset);
        let added = if wide.glyphs.get(index + 1).is_some_and(|next| {
            next.text().start == wide_glyph.text().end && positions.contains(&next.text().start)
        }) {
            extra
        } else {
            0.0
        };
        assert!(((wide_glyph.advance - base.advance) * wide.size - added).abs() < TOLERANCE);
    }
    Ok(())
}

#[test]
fn line_widths_stay_exact_late_in_very_long_paragraphs() {
    use crate::text::FontId;
    use crate::text::fonts::Variation;
    use crate::text::model::{Cluster, ClusterFlags};

    // 100,000 words of 100.3 pt reach 10^7 pt, where neighbouring `f32`
    // values are 1 pt apart: a running `f32` sum over the paragraph
    // loses about 0.3 pt per word there.
    const WORDS: usize = 100_000;
    const ADVANCE: f32 = 100.3;
    let clusters = (0..WORDS)
        .map(|index| {
            let flags = ClusterFlags::default().with(ClusterFlags::BREAK_BEFORE, index > 0);
            Cluster::new(index..index + 1, 0..0, 0, ADVANCE, flags)
        })
        .collect();
    let paragraph = ShapedParagraph {
        text: "x".repeat(WORDS),
        runs: SmallOne::One(Run::new(
            FontId::from_index(0),
            Variation::default(),
            crate::ir::FontSynthesis::None,
            1.0,
            None,
            None,
            0,
            *b"Latn",
            0..WORDS,
            0.8,
            0.2,
        )),
        clusters,
        ..ShapedParagraph::default()
    };
    let mut text = ShapedText {
        paragraph,
        ..ShapedText::default()
    };
    let style = ParagraphStyle {
        text_align: TextAlign::Right,
        ..ParagraphStyle::default()
    };
    let max_width = 10.5 * ADVANCE;
    let layout = lay_out(&text, &style, max_width, None);
    assert_eq!(layout.lines.len(), WORDS / 10);
    for line in &layout.lines {
        // Painting places the glyphs by their advances from the line start.
        let drawn = text.paragraph.clusters[line.clusters.clone()]
            .iter()
            .fold(0.0_f32, |x, cluster| x + cluster.advance());
        assert!(
            (line.width - drawn).abs() < TOLERANCE,
            "{:?}: {} instead of {drawn}",
            line.clusters,
            line.width
        );
        assert!((line.x + drawn - max_width).abs() < TOLERANCE);
    }
    let (_, max_content, _) = intrinsic_sizes(&mut text, &style);
    let unbroken = lay_out(&text, &style, f32::INFINITY, None);
    assert_eq!(max_content.to_bits(), unbroken.width.to_bits());
}

#[test]
#[allow(
    clippy::unwrap_used,
    reason = "bundled font fixtures and test inputs are valid"
)]
fn measured_height_matches_layout() {
    let mut fonts = FontRegistry::default();
    fonts
        .register(
            include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
            FontOrigin::Default,
        )
        .unwrap();
    fonts
        .register(
            include_bytes!("../../../../fixtures/fonts/NotoNaskhArabic-Regular.ttf").to_vec(),
            FontOrigin::User,
        )
        .unwrap();
    let render = Render::new();
    let mut typesetter = render.typesetter(&fonts);
    for wrap in [
        TextWrapStyle::Auto,
        TextWrapStyle::Balance,
        TextWrapStyle::Pretty,
    ] {
        let style = ParagraphStyle {
            text_align: TextAlign::Justify,
            text_wrap_style: wrap,
            hyphens: crate::text::Hyphens::Auto,
            language: Some("en".to_owned()),
            ..ParagraphStyle::default()
        };
        for input in [
            "",
            "\n\n",
            "word مرحبا hy\u{AD}phen\n\nمرحبا space tail  \n",
            "office\nof\u{AD}fice",
            "Latin Bär\n\n1\u{00a0}2 \u{2002}\nGamma",
        ] {
            let mut shaped = typesetter.shape(input, &style, None).unwrap();
            for width in [0.0, 25.0, 50.0, 100.0, f32::INFINITY] {
                let layout = shaped.lines_at(&style, width, None);
                let measured = shaped.measure_lines(&style, width);
                assert_eq!(measured.height.to_bits(), layout.height.to_bits());
                assert_eq!(shaped.lines_at(&style, width, Some(measured)), layout);
                let stale = shaped.measure_lines(&style, width + 1.0);
                assert_eq!(shaped.lines_at(&style, width, Some(stale)), layout);
            }
            let (minimum, width, height) = shaped.intrinsic_sizes(&style);
            let measure = Measure::with_discretionary(
                &shaped.paragraph,
                shaped.discretionary.as_deref(),
                false,
            );
            let expected_minimum = break_lines(&measure, 0.0)
                .into_iter()
                .map(|line| measure.broken_line_width(&line))
                .fold(0.0, f32::max);
            assert_eq!(minimum.to_bits(), expected_minimum.to_bits());
            let layout = shaped.lines_at(&style, f32::INFINITY, None);
            assert_eq!(width.to_bits(), layout.width.to_bits());
            assert_eq!(height.to_bits(), layout.height.to_bits());
            if input.starts_with("office") {
                assert!((minimum - shaped.lines_at(&style, 0.0, None).width).abs() < TOLERANCE);
                assert!(minimum < width);
                assert!(shaped.lines_at(&style, 25.0, None).paragraph.is_some());
                assert!(layout.paragraph.is_none());
            }
        }
    }
    for (size, spacing) in [(0.0004, 0.0), (1.0, -0.3), (12.0, f32::MAX)] {
        let style = ParagraphStyle {
            font_size: size,
            letter_spacing: spacing,
            ..ParagraphStyle::default()
        };
        let mut shaped = typesetter
            .shape("w i f wide \u{2002}\n\n w w f", &style, None)
            .unwrap();
        let expected_minimum = {
            let measure = Measure::new(&shaped.paragraph);
            break_lines(&measure, 0.0)
                .into_iter()
                .map(|line| measure.broken_line_width(&line))
                .fold(0.0, f32::max)
        };
        let (minimum, width, height) = shaped.intrinsic_sizes(&style);
        let layout = shaped.lines_at(&style, f32::INFINITY, None);
        assert_eq!(
            minimum.to_bits(),
            expected_minimum.to_bits(),
            "{size} {spacing}"
        );
        assert_eq!(width.to_bits(), layout.width.to_bits(), "{size} {spacing}");
        assert_eq!(
            height.to_bits(),
            layout.height.to_bits(),
            "{size} {spacing}"
        );
    }
}

#[test]
#[allow(clippy::unwrap_used, reason = "the bundled font is valid")]
fn upright_vertical_right_to_left_letters_paint_in_logical_order() -> Result<(), crate::Error> {
    // Meroitic hieroglyphs are upright (UAX #50) and right-to-left;
    // upright text is strong left-to-right for bidi (CSS Writing Modes
    // 4, §5.1). The font has none of them, so each draws .notdef.
    let mut fonts = FontRegistry::default();
    fonts
        .register(
            include_bytes!("../../../../web/src/fonts/NotoSans-Regular.ttf").to_vec(),
            FontOrigin::User,
        )
        .unwrap();
    let render = Render::new();
    let mut typesetter = render.typesetter(&fonts);
    let style = ParagraphStyle {
        direction: crate::text::TextDirection::Ltr,
        ..ParagraphStyle::default()
    };
    let text = "\u{10980}\u{10981} \u{10982}\u{10983}";
    let (shaped, line) = typesetter.shape_vertical_line(text, &style)?;
    // Glyphs along the line, which SVG text turns downwards.
    let mut painted = Vec::new();
    for run in shaped.paragraph.glyph_runs(&line, 0.0, 0.0, BLACK)? {
        let mut pen = run.x;
        for glyph in &run.glyphs {
            painted.push((pen, run.text[glyph.text()].to_owned()));
            pen += glyph.advance * run.size;
        }
    }
    painted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let order: String = painted.into_iter().map(|(_, text)| text).collect();
    assert_eq!(order, text);
    assert!(shaped.paragraph.runs.iter().all(|run| !run.is_rtl()));
    Ok(())
}
