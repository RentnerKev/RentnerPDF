#![allow(clippy::unwrap_used, reason = "the licensed test font is valid")]

use std::sync::Arc;

use skrifa::MetadataProvider;
use skrifa::color::{
    Brush as ReferenceBrush, ColorPainter, CompositeMode as ReferenceMode,
    Extend as ReferenceExtend, Transform,
};
use skrifa::instance::{LocationRef, NormalizedCoord};
use skrifa::raw::types::BoundingBox;

use super::paint::{self, Brush, ColorStop, CompositeMode, Extend, Point};
use super::{Colr, ColrBuilder, Font, GlyphId, GlyphOutlines, Palette, rgb};
use crate::fonts::sfnt::F2Dot14;
use crate::geometry::matrix::{Bounds, Matrix};

struct ReferencePainter<'a, 'font>(&'a mut ColrBuilder<'font>);

impl ColorPainter for ReferencePainter<'_, '_> {
    fn push_transform(&mut self, t: Transform) {
        self.0
            .push_transform(Matrix::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy));
    }

    fn pop_transform(&mut self) {
        self.0.pop_transform();
    }

    fn push_clip_glyph(&mut self, glyph: skrifa::GlyphId) {
        self.0.push_clip_glyph(GlyphId::new(glyph.to_u32()));
    }

    fn push_clip_box(&mut self, clip: BoundingBox<f32>) {
        self.0.push_clip_box(Bounds::from_ltrb(
            clip.x_min, clip.y_min, clip.x_max, clip.y_max,
        ));
    }

    fn pop_clip(&mut self) {
        self.0.pop_clip();
    }

    fn fill(&mut self, brush: ReferenceBrush<'_>) {
        let extend = |extend| match extend {
            ReferenceExtend::Pad => Extend::Pad,
            ReferenceExtend::Repeat => Extend::Repeat,
            ReferenceExtend::Reflect => Extend::Reflect,
            ReferenceExtend::Unknown => Extend::Unknown,
        };
        let stops = |stops: &[skrifa::color::ColorStop]| {
            stops
                .iter()
                .map(|stop| ColorStop {
                    offset: stop.offset,
                    alpha: stop.alpha,
                    palette_index: stop.palette_index,
                })
                .collect::<Vec<_>>()
        };
        match brush {
            ReferenceBrush::Solid {
                palette_index,
                alpha,
            } => {
                self.0.fill(Brush::Solid {
                    palette_index,
                    alpha,
                });
            }
            ReferenceBrush::LinearGradient {
                p0,
                p1,
                color_stops,
                extend: spread,
            } => {
                self.0.fill(Brush::LinearGradient {
                    p0: Point::new(p0.x, p0.y),
                    p1: Point::new(p1.x, p1.y),
                    color_stops: &stops(color_stops),
                    extend: extend(spread),
                });
            }
            ReferenceBrush::RadialGradient {
                c0,
                r0,
                c1,
                r1,
                color_stops,
                extend: spread,
            } => {
                self.0.fill(Brush::RadialGradient {
                    c0: Point::new(c0.x, c0.y),
                    r0,
                    c1: Point::new(c1.x, c1.y),
                    r1,
                    color_stops: &stops(color_stops),
                    extend: extend(spread),
                });
            }
            ReferenceBrush::SweepGradient {
                c0,
                start_angle,
                end_angle,
                color_stops,
                extend: spread,
            } => {
                self.0.fill(Brush::SweepGradient {
                    c0: Point::new(c0.x, c0.y),
                    start_angle,
                    end_angle,
                    color_stops: &stops(color_stops),
                    extend: extend(spread),
                });
            }
        }
    }

    fn push_layer(&mut self, mode: ReferenceMode) {
        self.0.push_layer(CompositeMode::from_byte(mode as u8));
    }

    fn pop_layer(&mut self) {
        self.0.pop_layer();
    }
}

#[test]
fn colr_glyphs_and_palette_match_the_reference() {
    let noto = include_bytes!("../../../../../fixtures/fonts/NotoColorEmoji-COLRv1-Subset.ttf");
    check_glyphs(noto, &[]);
    let variable = include_bytes!(
        "../../../../../fixtures/fonts/fontations/test_glyphs-glyf_colr_1_variable.ttf"
    );
    check_glyphs(variable, &[]);
    let coords = std::array::from_fn::<_, 64, _>(|index| if index % 2 == 0 { 4096 } else { -8192 });
    check_glyphs(variable, &coords);
}

fn check_glyphs(bytes: &[u8], coords: &[i16]) {
    let reference = skrifa::FontRef::new(bytes).unwrap();
    let expected_coords: Vec<_> = coords
        .iter()
        .copied()
        .map(NormalizedCoord::from_bits)
        .collect();
    let coords: Vec<_> = coords.iter().copied().map(F2Dot14::from_bits).collect();
    let font = Font::new(Arc::new(bytes.to_vec()).into(), 0).unwrap();
    let tables = font.tables().unwrap();
    let colr = Colr::new(&tables).unwrap();
    let palette = Palette::new(&tables).unwrap();
    let reference_palettes = reference.color_palettes();
    for (index, color) in reference_palettes
        .get(0)
        .unwrap()
        .colors()
        .iter()
        .enumerate()
    {
        assert_eq!(
            palette.rgba(index as u16),
            Some([color.red, color.green, color.blue, color.alpha])
        );
    }

    let expected_glyphs = reference.color_glyphs();
    let make_builder = || {
        ColrBuilder::new(
            GlyphOutlines::new(&font).unwrap(),
            Palette::new(&tables),
            rgb::Color::new(19, 53, 89),
        )
    };
    let mut matched = 0;
    for glyph in 0..=tables.num_glyphs() {
        let id = GlyphId::new(glyph);
        let expected = expected_glyphs.get(skrifa::GlyphId::new(glyph));
        let root = colr.root(id);
        assert_eq!(expected.is_some(), root.is_some(), "glyph {glyph}");
        if let (Some(expected), Some(root)) = (expected, root) {
            let mut reference = make_builder();
            let mut actual = make_builder();
            let result = expected.paint(
                LocationRef::new(&expected_coords),
                &mut ReferencePainter(&mut reference),
            );
            let new_result = paint::paint(colr, root, id, &coords, &mut actual);
            assert_eq!(result.is_ok(), new_result.is_some(), "glyph {glyph}");
            if result.is_ok() {
                assert_eq!(
                    format!("{:?}", actual.finish()),
                    format!("{:?}", reference.finish()),
                    "glyph {glyph}"
                );
                matched += 1;
            }
        }
    }
    assert!(matched > 0);
}
