use super::{ShapedGlyph, text_range};
use crate::error::{Error, ErrorCode};
use crate::text::model::Glyph;

#[test]
fn compact_glyph_keeps_long_cluster_ranges_and_checks_ids() -> Result<(), Error> {
    let range = 1..usize::from(u16::MAX) + 2;
    let compact = text_range(&range)?;
    let glyph = Glyph {
        id: u32::from(u16::MAX),
        advance: 1.0,
        x_offset: 0.0,
        y_offset: 0.0,
    };
    let painted = ShapedGlyph::new(glyph, compact)?;
    assert_eq!(painted.id, u16::MAX);
    assert_eq!(painted.text(), range);
    let invalid = Glyph {
        id: glyph.id + 1,
        ..glyph
    };
    assert!(matches!(
        ShapedGlyph::new(invalid, compact),
        Err(error) if error.code() == ErrorCode::UnsupportedFont
    ));
    Ok(())
}
