#![allow(
    clippy::unwrap_used,
    reason = "the test constructs valid SFNT table fixtures"
)]

use super::*;
use skrifa::MetadataProvider;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlineGlyphFormat};

const SOURCE: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../fixtures/fonts/fontations/glyf_components.ttf"
));

#[test]
fn self_component_uses_base_outline_and_applies_transform() {
    // Glyph 1 contains itself. The component translates by (+20, -10)
    // and scales by 0.75. Its y scale inherits the x scale.
    let mut record = vec![0x81, 0x30, 0, 1];
    record.extend([0, 20, 0xFF, 0xF6, 3, 0]);
    let bytes = font_with_table(SOURCE, *b"VARC", &varc_table(&record));
    let glyph = GlyphId::new(1);
    let ours = FontRef::new(&bytes).unwrap().varc_outlines().unwrap();
    let reference = skrifa::FontRef::new(&bytes).unwrap().outline_glyphs();
    assert_eq!(reference.format(), Some(OutlineGlyphFormat::Varc));

    for size in [None, Some(21.0), Some(1000.0)] {
        let mut actual = Trace::default();
        ours.get(glyph)
            .unwrap()
            .draw(&Location::default(), size, &mut actual)
            .unwrap();
        let mut expected = Trace::default();
        reference
            .get(skrifa::GlyphId::new(1))
            .unwrap()
            .draw(
                DrawSettings::unhinted(
                    size.map_or_else(Size::unscaled, Size::new),
                    LocationRef::default(),
                ),
                &mut expected,
            )
            .unwrap();
        assert!(!expected.0.is_empty());
        assert_eq!(actual.0, expected.0);
    }
}

#[test]
fn truncated_component_fails_without_emitting_a_path() {
    // The translate-x flag is present but its i16 field is incomplete.
    let bytes = font_with_table(SOURCE, *b"VARC", &varc_table(&[0x10, 0, 1, 0]));
    let outlines = FontRef::new(&bytes).unwrap().varc_outlines().unwrap();
    let mut path = Trace::default();
    let result = outlines
        .get(GlyphId::new(1))
        .unwrap()
        .draw(&Location::default(), None, &mut path);
    assert!(matches!(result, Err(VarcError::InvalidData)));
    assert!(path.0.is_empty());
}

fn varc_table(record: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 24];
    data[..2].copy_from_slice(&1u16.to_be_bytes());
    data[4..8].copy_from_slice(&24u32.to_be_bytes());
    data.extend([0, 1, 0, 1, 0, 1]); // Coverage format 1, glyph 1.
    data[20..24].copy_from_slice(&30u32.to_be_bytes());
    data.extend([0, 0, 0, 1, 1, 1, (record.len() + 1) as u8]); // One CFF2 INDEX object.
    data.extend(record);
    let store_offset = data.len() as u32;
    data[8..12].copy_from_slice(&store_offset.to_be_bytes());
    data.extend([0, 1, 0, 0, 0, 8, 0, 0, 0, 0]); // Empty variation store.
    data
}

pub(super) fn font_with_table(source: &[u8], tag: [u8; 4], bytes: &[u8]) -> Vec<u8> {
    let old_count = usize::from(read::<u16>(source, 4).unwrap());
    let old_header = 12 + old_count * 16;
    let mut result = source[..old_header].to_vec();
    result[4..6].copy_from_slice(&((old_count + 1) as u16).to_be_bytes());
    for record in result[12..].as_chunks_mut::<16>().0.iter_mut() {
        let offset = read::<u32>(record, 8).unwrap() + 16;
        record[8..12].copy_from_slice(&offset.to_be_bytes());
    }
    let table_offset = ((source.len() + 19) & !3) as u32;
    result.extend(tag);
    result.extend(0u32.to_be_bytes());
    result.extend(table_offset.to_be_bytes());
    result.extend((bytes.len() as u32).to_be_bytes());
    result[12..]
        .as_chunks_mut::<16>()
        .0
        .sort_by_key(|row| [row[0], row[1], row[2], row[3]]);
    result.extend(&source[old_header..]);
    result.resize(table_offset as usize, 0);
    result.extend(bytes);
    result
}

#[derive(Default)]
pub(super) struct Trace(pub(super) Vec<(u8, Vec<f32>)>);

impl OutlinePen for Trace {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push((0, vec![x, y]));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push((1, vec![x, y]));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.push((2, vec![cx, cy, x, y]));
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.0.push((3, vec![ax, ay, bx, by, x, y]));
    }
    fn close(&mut self) {
        self.0.push((4, Vec::new()));
    }
}

impl skrifa::outline::OutlinePen for Trace {
    fn move_to(&mut self, x: f32, y: f32) {
        OutlinePen::move_to(self, x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        OutlinePen::line_to(self, x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        OutlinePen::quad_to(self, cx, cy, x, y);
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        OutlinePen::curve_to(self, ax, ay, bx, by, x, y);
    }
    fn close(&mut self) {
        OutlinePen::close(self);
    }
}
